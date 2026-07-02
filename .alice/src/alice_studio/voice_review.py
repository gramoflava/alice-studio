#!/usr/bin/env python3
"""Deterministic review and approval helpers for extracted voice packs."""

from __future__ import annotations

import argparse
from collections import Counter
import re
import statistics
import sys
from pathlib import Path
from typing import Optional, Sequence

from .extract_voice import (
    bounded_sample,
    normalize_voice_name,
    source_files,
    validate_pack,
)
from .pipeline import (
    ROOT,
    PipelineError,
    artifact_exists,
    atomic_write,
    voice_pack_status,
)


def resolve_inside_root(value: str) -> Path:
    path = (ROOT / value).resolve() if not Path(value).is_absolute() else Path(value).resolve()
    try:
        path.relative_to(ROOT)
    except ValueError as error:
        raise PipelineError("voice review source must stay inside this project") from error
    return path


def source_signature(text: str) -> str:
    words = re.findall(r"[A-Za-z]+(?:['’][A-Za-z]+)?", text)
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    line_lengths = [
        len(re.findall(r"[A-Za-z]+(?:['’][A-Za-z]+)?", line)) for line in lines
    ]
    dialogue_lines = sum(1 for line in lines if "'" in line or '"' in line)
    lowered = [word.lower() for word in words]
    direct = sum(lowered.count(word) for word in ("you", "your"))
    bigrams = Counter(zip(lowered, lowered[1:]))
    repeated_bigrams = sum(count - 1 for count in bigrams.values() if count > 1)
    endings = []
    for line in lines:
        line_words = re.findall(r"[A-Za-z]+", line.lower())
        if line_words:
            endings.append(line_words[-1])
    tails = [word[-2:] for word in endings if len(word) >= 2]
    rhyme_tail_matches = sum(a == b for a, b in zip(tails, tails[1:]))
    rhyme_tail_matches += sum(a == b for a, b in zip(tails, tails[2:]))
    word_total = max(1, len(words))
    line_total = max(1, len(lines))
    median_line = statistics.median(line_lengths) if line_lengths else 0
    return "\n".join(
        (
            f"- Sample words: {len(words)}",
            f"- Non-empty lines: {len(lines)}",
            f"- Median words per non-empty line: {median_line:g}",
            f"- Dialogue-like lines: {dialogue_lines / line_total:.1%}",
            f"- Direct-address words per 1,000: {direct / word_total * 1000:.1f}",
            f"- Repeated-bigram surplus per 1,000: {repeated_bigrams / word_total * 1000:.1f}",
            f"- Approximate adjacent/alternating rhyme-tail matches: {rhyme_tail_matches}",
        )
    )


def build_review_packet(source_value: str, voice_value: str) -> str:
    source = resolve_inside_root(source_value)
    name = normalize_voice_name(voice_value)
    from .pipeline import voice_source_path
    pack = voice_source_path(name)
    if not artifact_exists(pack):
        raise PipelineError(f"missing voice pack: {pack}")
    sample = bounded_sample(source_files(source), budget=4000)
    pack_text = pack.read_text(encoding="utf-8")
    return f"""# Voice Review Packet

Source: {source.relative_to(ROOT)}
Voice pack: {name}
Status: {voice_pack_status(pack)}

## Deterministic source signature

{source_signature(sample)}

## Candidate pack

{pack_text.strip()}

## Format-preserved bounded source sample

{sample.strip()}
"""


def approve_voice(voice_value: str) -> Path:
    name = normalize_voice_name(voice_value)
    from .pipeline import voice_source_path
    pack = voice_source_path(name)
    if not artifact_exists(pack):
        raise PipelineError(f"missing voice pack: {pack}")
    if voice_pack_status(pack) == "approved":
        return pack
    text = pack.read_text(encoding="utf-8")
    validate_pack(text, name)
    updated, count = re.subn(
        r"^status:\s*candidate\s*$",
        "status: approved",
        text,
        count=1,
        flags=re.I | re.M,
    )
    if count != 1:
        raise PipelineError(f"candidate status marker is malformed: {pack}")
    atomic_write(pack, updated)
    return pack


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="operation", required=True)
    review = subparsers.add_parser("review")
    review.add_argument("source")
    review.add_argument("voice")
    approve = subparsers.add_parser("approve")
    approve.add_argument("voice")
    return parser


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        if args.operation == "review":
            print(build_review_packet(args.source, args.voice))
        else:
            path = approve_voice(args.voice)
            print(f"approved: {path.relative_to(ROOT)}")
    except PipelineError as error:
        print(f"BLOCKED: {error}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
