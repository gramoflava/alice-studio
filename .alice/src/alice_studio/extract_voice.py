#!/usr/bin/env python3
"""Bounded, single-completion voice-pack extraction for Alice Story Studio."""

from __future__ import annotations

import argparse
from collections import Counter
import re
import shutil
import sys
from pathlib import Path
from typing import List, Optional, Sequence

from .pipeline import (
    ROOT,
    WORKING,
    PipelineError,
    atomic_write,
    run_agent,
    tagged_artifact,
)


TEXT_SUFFIXES = {".md", ".txt"}
EXCLUDED_SOURCE_NAMES = {"story bible.md", "readme.md", "agents.md"}
REQUIRED_SECTIONS = (
    "## Voice fingerprint",
    "## Shared contract",
    "## Hatter — first-pass criteria",
    "## Hare — co-author criteria",
    "## Research triggers",
    "## Avoid",
)


def normalize_voice_name(value: str) -> str:
    slug = re.sub(r"[^a-z0-9]+", "-", value.lower()).strip("-")
    if slug.startswith("voice-"):
        slug = slug[6:]
    if not slug:
        raise PipelineError("voice name has no usable letters or digits")
    return "voice-" + slug


def source_files(source: Path) -> List[Path]:
    if (
        source.is_file()
        and source.suffix.lower() in TEXT_SUFFIXES
        and source.name.lower() not in EXCLUDED_SOURCE_NAMES
    ):
        return [source]
    if not source.is_dir():
        raise PipelineError(f"source does not exist or is not text: {source}")
    files = sorted(
        path
        for path in source.rglob("*")
        if path.is_file()
        and path.suffix.lower() in TEXT_SUFFIXES
        and path.name.lower() not in EXCLUDED_SOURCE_NAMES
        and not any(part.startswith(".") for part in path.relative_to(source).parts)
    )
    if not files:
        raise PipelineError("source contains no Markdown or text files")
    return files


def evenly_select(items: List[Path], limit: int) -> List[Path]:
    if len(items) <= limit:
        return items
    indexes = {
        round(position * (len(items) - 1) / (limit - 1))
        for position in range(limit)
    }
    return [items[index] for index in sorted(indexes)]


def formatted_excerpt(text: str, allowance: int) -> str:
    """Bound words while retaining the source's original whitespace and lineation."""
    matches = list(re.finditer(r"\S+", text))
    if len(matches) <= allowance:
        return text.strip()
    if len(matches) < int(allowance * 1.5):
        return text[matches[0].start() : matches[allowance - 1].end()].strip()

    first_count = max(1, allowance // 3)
    middle_count = max(1, allowance // 3)
    last_count = allowance - first_count - middle_count
    middle_start = max(first_count, len(matches) // 2 - middle_count // 2)
    last_start = len(matches) - last_count

    def take(start: int, count: int) -> str:
        return text[
            matches[start].start() : matches[start + count - 1].end()
        ].strip()

    return "\n\n[…]\n\n".join(
        (
            take(0, first_count),
            take(middle_start, middle_count),
            take(last_start, last_count),
        )
    )


def bounded_sample(files: List[Path], budget: int = 8000) -> str:
    selected = evenly_select(files, 6)
    source_budget = max(1, budget - len(selected) * 5)
    per_file = max(1, source_budget // len(selected))
    sections = []
    used = 0
    for number, path in enumerate(selected, 1):
        text = path.read_text(encoding="utf-8", errors="replace")
        words = text.split()
        allowance = min(per_file, source_budget - used)
        sample = formatted_excerpt(text, allowance)
        used += min(len(words), allowance)
        sections.append(f"### Sample {number}\n\n" + sample)
        if used >= source_budget:
            break
    return "\n\n".join(sections)


def distinctive_source_terms(sample: str) -> set[str]:
    tokens = re.findall(r"\b[A-Za-z][A-Za-z-]{2,}\b", sample)
    counts = Counter(tokens)
    common = {
        "A", "An", "And", "As", "At", "But", "By", "Every", "For", "From",
        "He", "Her", "His", "I", "If", "In", "Into", "It", "Its", "No",
        "Not", "Of", "On", "Or", "She", "So", "That", "The", "Their",
        "Then", "There", "They", "This", "Time", "To", "Was", "We", "What",
        "When", "Where", "Which", "Who", "With", "You", "Chapter", "Sample",
        "First-pass",
    }
    common = {word.lower() for word in common}
    terms = set()
    for token, count in counts.items():
        normalized = token.lower()
        if normalized in common:
            continue
        if "-" in token and len(token) >= 11:
            terms.add(normalized)
            continue
        if not token[0].isupper() or count < 2:
            continue
        for match in re.finditer(rf"\b{re.escape(token)}\b", sample):
            previous = sample[: match.start()].rstrip()[-1:] or "."
            if previous not in ".!?:":
                terms.add(normalized)
                break
    return terms


FORBIDDEN_DIRECTIVES = (
    r"\bstaccato\b",
    r"\bfragmented,? breathless\b",
    r"\bspeak in fragments\b",
    r"\bevery technical detail\b",
    r"\bevery physical impact\b",
    r"\bemotions? (?:are|as) measurable",
    r"\bconstant(?:,|ly)? (?:sensory|technical)",
    r"\bpermanent (?:sensory|state of)",
    r"\brather than naming (?:the )?(?:fear|emotion|feeling)",
)


def validate_pack(content: str, name: str, sample: str = "") -> None:
    words = len(content.split())
    if not 400 <= words <= 800:
        raise PipelineError(f"voice pack must contain 400–800 words; got {words}")
    match = re.search(r"^name:\s*([^\s]+)\s*$", content, re.MULTILINE)
    if not match or match.group(1) != name:
        raise PipelineError("voice pack frontmatter name does not match its folder")
    status = re.search(r"^status:\s*([^\s]+)\s*$", content, re.MULTILINE)
    if not status or status.group(1).lower() != "candidate":
        raise PipelineError("newly extracted voice pack must have status: candidate")
    for section in REQUIRED_SECTIONS:
        if section not in content:
            raise PipelineError(f"voice pack omitted required section: {section}")
    directives = content.split("## Avoid", 1)[0]
    violations = [
        pattern
        for pattern in FORBIDDEN_DIRECTIVES
        if re.search(pattern, directives, re.IGNORECASE)
    ]
    if violations:
        raise PipelineError(
            "voice pack conflicts with core craft: " + ", ".join(violations)
        )
    if sample:
        output_terms = {token.lower() for token in re.findall(r"\b[A-Za-z][A-Za-z-]{2,}\b", content)}
        leaked = sorted(distinctive_source_terms(sample) & output_terms)
        if leaked:
            raise PipelineError(
                "voice pack leaked distinctive source terms: " + ", ".join(leaked[:12])
            )


def extract_voice(source_value: str, requested_name: str) -> Path:
    source = (
        (ROOT / source_value).resolve()
        if not Path(source_value).is_absolute()
        else Path(source_value).resolve()
    )
    try:
        source.relative_to(ROOT)
    except ValueError as error:
        raise PipelineError("voice source must stay inside this project") from error

    name = normalize_voice_name(requested_name)
    destination = ROOT / f"Voice - {name.removeprefix('voice-').replace('-', ' ').title()}.md"
    if destination.exists():
        raise PipelineError(f"refusing to replace existing voice pack: {destination}")

    sample = bounded_sample(source_files(source))
    contract = (ROOT / ".opencode" / "skills" / "extract-voice" / "SKILL.md").read_text(
        encoding="utf-8"
    )
    craft = (ROOT / "Craft Rules.md").read_text(
        encoding="utf-8"
    )
    prompt = f"""Apply the embedded extraction contract to the bounded samples.
Create the pack named exactly {name}. Return only the complete Markdown file
between <VOICE_ARTIFACT> and </VOICE_ARTIFACT>.

<extraction-contract>
{contract}
</extraction-contract>

<authoritative-core-craft>
{craft}
</authoritative-core-craft>

<bounded-source-samples>
{sample}
</bounded-source-samples>"""
    run_dir = WORKING / "Voice Extraction" / name
    output = run_agent("voice-extractor", prompt, run_dir / "run.log")
    content = tagged_artifact(output, "VOICE_ARTIFACT")
    try:
        validate_pack(content, name, sample)
    except PipelineError as first_error:
        repair_prompt = f"""Repair the candidate voice pack once. Preserve its
useful abstract craft fingerprint, but satisfy the extraction contract and the
authoritative core craft. Remove all source worldbuilding, named or distinctive
terms, imitation phrases, examples, and plot-dependent research. Convert uniform
staccato, fragments, constant technical telemetry, constant sensory saturation,
and automatic physicalization of every emotion into selective contrast or Avoid
rules. Research triggers must be general categories of externally checkable
facts. Return only the complete repaired Markdown between <VOICE_ARTIFACT> and
</VOICE_ARTIFACT>.

<validation-failure>
{first_error}
</validation-failure>
<extraction-contract>
{contract}
</extraction-contract>
<authoritative-core-craft>
{craft}
</authoritative-core-craft>
<candidate-pack>
{content}
</candidate-pack>"""
        repaired = run_agent("voice-editor", repair_prompt, run_dir / "repair.log")
        content = tagged_artifact(repaired, "VOICE_ARTIFACT")
        validate_pack(content, name, sample)
    atomic_write(destination, content)
    shutil.rmtree(str(run_dir))
    parent = run_dir.parent
    if parent.exists() and not any(parent.iterdir()):
        parent.rmdir()
    return destination


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", help="Markdown file or folder inside this project")
    parser.add_argument("name", help="new voice name; voice- prefix is optional")
    return parser


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        path = extract_voice(args.source, args.name)
    except PipelineError as error:
        print(f"BLOCKED: {error}", file=sys.stderr)
        return 2
    print(f"created: {path.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
