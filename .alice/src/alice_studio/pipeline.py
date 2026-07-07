#!/usr/bin/env python3
"""Deterministic, resumable controller for Alice Story Studio.

The controller owns sequencing and bookkeeping. Models only create bounded
artifacts. Filesystem truth always wins over a stale State.md marker.
"""

from __future__ import annotations

import argparse
from collections import Counter
import datetime as dt
from dataclasses import dataclass
import difflib
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from enum import IntEnum
from pathlib import Path
from typing import Dict, List, Optional, Sequence, Tuple

from .studio import ROOT, StudioError, load_studio

STORIES = ROOT / "Stories"
BIBLES = ROOT / "Bibles"
WORKING = ROOT / ".alice" / "work"
ARCHIVE = ROOT / ".alice" / "archive"
LEGACY_WORKING = ROOT / "working"
ROLE_NAMES = (
    "alice", "hatter", "hare", "caterpillar", "voice-extractor",
    "bible-builder", "voice-editor", "hatter-polisher",
    "bill-the-lizard", "white-queen", "duchess", "white-knight",
)

INTERNAL_AGENT_PROMPTS = {
    "voice-extractor": (
        "You are a voice analyst. Use only bounded samples and the extraction contract. "
        "Infer reusable craft patterns, not subject matter. Never imitate or reproduce "
        "source phrases, proper nouns, characters, settings, or plot facts. Return exactly "
        "one voice pack in the requested artifact markers and nothing else. Never call a "
        "tool or narrate your analysis."
    ),
    "voice-editor": (
        "You are a strict voice-pack editor. Preserve only reusable high-level craft. "
        "Remove source worldbuilding, imitation language, examples, repetitive model "
        "mannerisms, and directives that conflict with the embedded core craft. Return one "
        "complete repaired artifact in the requested markers. Never call a tool or narrate "
        "the audit."
    ),
    "bible-builder": (
        "You are a reconstruction planner. Consolidate embedded focal-chapter extractions "
        "into one compact Story Bible and one detailed chapter plan. Preserve extracted facts, "
        "motivations, consequences, state changes, and event order. Do not invent events or "
        "import source prose. Return exactly the requested marked artifact and nothing else. "
        "Never call a tool."
    ),
    "hatter-polisher": (
        "You are Hatter in a targeted copyediting pass. Rewrite only the numbered paragraphs "
        "supplied by the controller. Preserve their facts, actions, images, causality, viewpoint, "
        "tense, scale, and useful specificity. Correct only the measured style defects named by "
        "the controller. Return every requested replacement in its exact marker and nothing else. "
        "Never call a tool."
    ),
    "bill-the-lizard": (
        "You are Bill the Lizard, a precise revision editor for an already-finished chapter. Apply ONLY the "
        "author's requested change. The controller has numbered every paragraph. Return an edit "
        "for each paragraph that must change and nothing for paragraphs that stay the same. "
        "Preserve all other prose, facts, continuity, voice, tense, and viewpoint exactly. Never "
        "rewrite the whole chapter, never add plot, never add a word-count or status footer. Use "
        "exactly these markers, one per changed paragraph: "
        '<EDIT paragraph="N" op="replace">new paragraph text</EDIT> to change paragraph N, or '
        '<EDIT paragraph="N" op="delete"></EDIT> to remove it. Emit no prose outside the markers. '
        "Never call a tool."
    ),
    "white-queen": (
        "You are the White Queen, the story architect. Design concrete, premise-specific chapter plans: active "
        "beats with causes and consequences, escalating pressure, and exact ending states. "
        "Never write manuscript prose, never leave placeholders, never invent constraints the "
        "premise forbids. Return exactly the requested marked artifact and nothing else. Never "
        "call a tool."
    ),
    "duchess": (
        "You are the Duchess, a demanding but practical manuscript critic inside a bounded pipeline. Judge "
        "the supplied chapter candidate only against its embedded brief, voice pack, and craft "
        "layer: missing or weakened planned events, wrong ending state, summary where scenes "
        "belong, abstract filler, voice drift, pacing collapse. Report at most five concrete "
        "fixable problems, each anchored to one numbered paragraph, ordered by severity. If the "
        "chapter delivers its plan competently, say publish — do not manufacture complaints. "
        "Return exactly the requested marked artifact and nothing else. Never call a tool."
    ),
    "white-knight": (
        "You are the White Knight, a targeted line surgeon for a chapter still in production. Fix ONLY the "
        "critic's named problems in the named paragraphs. Preserve every planned event, fact, "
        "image, viewpoint, tense, and the chapter's length: replacements must carry at least as "
        "much story as the paragraphs they replace. Never delete a paragraph unless it is pure "
        "duplication, never add new plot, never add a footer. Use exactly these markers, one "
        'per changed paragraph: <EDIT paragraph="N" op="replace">new paragraph text</EDIT> or '
        '<EDIT paragraph="N" op="delete"></EDIT>. Emit no prose outside the markers. Never call '
        "a tool."
    ),
}


def _role_value(field: str) -> Dict[str, object]:
    studio = load_studio()
    return {name: getattr(studio.role(name), field) for name in ROLE_NAMES}


# Compatibility exports for diagnostics and test fixtures. Their values come
# from Studio.toml, resolved lazily (PEP 562) so importing this module — and
# everything that imports it, like respond/status on a fresh clone — never
# requires a readable Studio.toml.
_ROLE_EXPORTS = {
    "TIMEOUTS": "timeout_seconds",
    "MODEL_FAMILY": "family",
    "MODEL_ID": "model_id",
    "MAX_OUTPUT": "max_output",
    "TEMPERATURE": "temperature",
}


def __getattr__(name: str) -> Dict[str, object]:
    field = _ROLE_EXPORTS.get(name)
    if field is None:
        raise AttributeError(f"module {__name__!r} has no attribute {name!r}")
    return _role_value(field)
_active_model_family: Optional[str] = None
_run_started: Optional[float] = None
_run_calls = 0
_last_outcome: Optional[dict] = None


class PipelineError(RuntimeError):
    pass


@dataclass
class ReviewRequired(PipelineError):
    transaction: Path
    gate: str
    code: str
    message: str
    actions: List[str]
    measurements: Dict[str, object]

    def __str__(self) -> str:
        return self.message


def write_outcome(
    transaction: Path,
    outcome: str,
    *,
    stage: str,
    code: str = "",
    message: str = "",
    actions: Optional[List[str]] = None,
    measurements: Optional[Dict[str, object]] = None,
) -> dict:
    """Persist the one machine-readable result Alice is allowed to report."""
    payload = {
        "schema": "alice.outcome/v1",
        "outcome": outcome,
        "run_id": dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%S%fZ"),
        "stage": stage,
        "code": code,
        "message": message,
        "actions": actions or [],
        "measurements": measurements or {},
        "transaction": str(transaction.relative_to(ROOT)),
        "artifacts": [
            str(path.relative_to(ROOT))
            for path in sorted(transaction.glob("*.md"))
            if path.is_file()
        ],
    }
    atomic_write(transaction / "Outcome.json", json.dumps(payload, indent=2) + "\n")
    return payload


def review_required(
    transaction: Path,
    gate: str,
    code: str,
    message: str,
    actions: List[str],
    measurements: Dict[str, object],
) -> None:
    write_outcome(
        transaction, "review_required", stage=gate, code=code, message=message,
        actions=actions, measurements=measurements,
    )
    raise ReviewRequired(transaction, gate, code, message, actions, measurements)


class Stage(IntEnum):
    PLANNED = 0
    BRIEFED = 1
    DRAFTED = 2
    COAUTHORED = 3
    VERIFIED = 4
    COMMITTED = 5


STAGE_NAMES = {
    Stage.PLANNED: "planned",
    Stage.BRIEFED: "briefed",
    Stage.DRAFTED: "drafted",
    Stage.COAUTHORED: "coauthored",
    Stage.VERIFIED: "verified",
    Stage.COMMITTED: "committed",
}


def artifact_exists(path: Path) -> bool:
    return path.is_file() and path.stat().st_size > 0


def derive_stage(transaction: Path, published: bool) -> Stage:
    """Derive progress from artifacts; never trust State.md as authority."""
    if published:
        return Stage.COMMITTED
    if artifact_exists(transaction / "Continuity Report.md"):
        return Stage.VERIFIED
    if artifact_exists(transaction / "Hare Candidate.md"):
        return Stage.COAUTHORED
    if artifact_exists(transaction / "Hatter Draft.md"):
        return Stage.DRAFTED
    if artifact_exists(transaction / "Brief.md"):
        return Stage.BRIEFED
    return Stage.PLANNED


def next_action(transaction: Path, published: bool) -> str:
    return {
        Stage.PLANNED: "brief",
        Stage.BRIEFED: "hatter",
        Stage.DRAFTED: "hare",
        Stage.COAUTHORED: "caterpillar",
        Stage.VERIFIED: "finalize",
        Stage.COMMITTED: "done",
    }[derive_stage(transaction, published)]


CHAPTER_RE = re.compile(
    r"^###\s+Chapter\s+(\d+)\s*(?::|—|-)\s*(.+?)\s*$", re.MULTILINE
)


def parse_chapters(bible: str) -> List[Tuple[int, str]]:
    chapters: List[Tuple[int, str]] = []
    seen = set()
    for match in CHAPTER_RE.finditer(bible):
        number = int(match.group(1))
        if number in seen:
            continue
        seen.add(number)
        chapters.append((number, match.group(2).strip()))
    return sorted(chapters)


def parse_number(bible: str, label: str, default: int) -> int:
    pattern = re.compile(
        rf"{re.escape(label)}\**\s*:\**\s*([\d,]+)", re.IGNORECASE
    )
    match = pattern.search(bible)
    return int(match.group(1).replace(",", "")) if match else default


def chapter_section(bible: str, number: int) -> str:
    match = re.search(
        rf"^###\s+Chapter\s+{number:02d}\b.*?(?=^###\s+Chapter\s+\d+|^##\s+|\Z)",
        bible,
        re.M | re.S,
    )
    if not match:
        raise PipelineError(f"chapter {number:02d} section not found in Story Bible")
    return match.group(0).strip()


def bible_section(bible: str, heading: str, word_limit: int = 900) -> str:
    match = re.search(
        rf"^##\s+{re.escape(heading)}\s*$\n(.*?)(?=^##\s+|\Z)",
        bible,
        re.M | re.S,
    )
    if not match:
        return "Not specified."
    text = match.group(1).strip()
    words = text.split()
    if len(words) > word_limit:
        text = " ".join(words[:word_limit]) + "\n[truncated by deterministic brief builder]"
    return text


def chapter_minimum(bible: str, number: int, default: int) -> int:
    match = re.search(
        rf"^###\s+Chapter\s+{number:02d}\b.*?(?=^###\s+Chapter\s+\d+|^##\s+|\Z)",
        bible,
        re.MULTILINE | re.DOTALL,
    )
    return parse_number(match.group(0), "Minimum", default) if match else default


def count_words(path: Path) -> int:
    return len(path.read_text(encoding="utf-8").split())


def voice_source_path(name: str) -> Path:
    """Locate a root-level editable voice file by its declared skill name."""
    for path in ROOT.glob("Voice - *.md"):
        text = path.read_text(encoding="utf-8", errors="replace")
        match = re.search(r"^name:\s*([a-z0-9-]+)\s*$", text, re.I | re.M)
        if match and match.group(1).lower() == name.lower():
            return path
    return ROOT / "Voice - missing.md"


def voice_pack_text(brief_text: str) -> Tuple[str, str]:
    """Return the one voice pack named by a Brief and its complete contents."""
    match = re.search(
        r"Voice\s+Pack\*{0,2}\s*:\*{0,2}\s*[`*_]*([a-z0-9][a-z0-9-]*)",
        brief_text,
        re.IGNORECASE,
    )
    if not match:
        raise PipelineError("Brief.md does not name a Voice Pack")
    name = match.group(1).lower()
    path = voice_source_path(name)
    if not artifact_exists(path):
        raise PipelineError(f"missing selected voice pack: {path}")
    if voice_pack_status(path) != "approved":
        raise PipelineError(
            f"selected voice pack {name!r} is still a candidate; run "
            f"/review-voice <source> {name} and /approve-voice {name} first"
        )
    return name, path.read_text(encoding="utf-8")


def voice_pack_status(path: Path) -> str:
    """Legacy packs are approved; newly extracted packs declare candidate status."""
    text = path.read_text(encoding="utf-8", errors="replace")
    match = re.search(r"^status:\s*(candidate|approved)\s*$", text, re.I | re.M)
    return match.group(1).lower() if match else "approved"


def available_voice_packs() -> List[str]:
    packs = []
    for path in ROOT.glob("Voice - *.md"):
        text = path.read_text(encoding="utf-8", errors="replace")
        match = re.search(r"^name:\s*(voice-[a-z0-9-]+)\s*$", text, re.I | re.M)
        if match and voice_pack_status(path) == "approved":
            packs.append(match.group(1).lower())
    return sorted(packs)


def ensure_voice_selected(bible: str) -> str:
    match = re.search(
        r"Voice\s+Pack\*{0,2}\s*:\*{0,2}\s*[`*_]*([a-z0-9][a-z0-9-]*)",
        bible,
        re.IGNORECASE,
    )
    available = available_voice_packs()
    if not match:
        raise PipelineError(
            "Story Bible has no Voice pack. Choose one of: " + ", ".join(available)
        )
    name = match.group(1).lower()
    selected_path = voice_source_path(name)
    if artifact_exists(selected_path) and voice_pack_status(selected_path) != "approved":
        raise PipelineError(
            f"Story Bible selects candidate voice pack {name!r}; run "
            f"/review-voice <source> {name} and /approve-voice {name} first"
        )
    if name not in available:
        raise PipelineError(
            f"Story Bible selects missing voice pack {name!r}. Available: "
            + ", ".join(available)
        )
    return name


def atomic_write(path: Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(
        "w", encoding="utf-8", dir=str(path.parent), delete=False
    ) as handle:
        handle.write(content)
        temp_path = Path(handle.name)
    os.replace(str(temp_path), str(path))


ANSI_RE = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")

# Letters from scripts that should never appear in this English-fiction pipeline.
# A stray run here is corruption (e.g. a token-decode glitch injecting Bengali),
# not legitimate typography: accents, em dashes, and curly quotes are excluded.
FOREIGN_SCRIPT_RE = re.compile(
    "["
    "Ѐ-ӿ"  # Cyrillic
    "֐-׿"  # Hebrew
    "؀-ۿ"  # Arabic
    "ऀ-ॿ"  # Devanagari
    "ঀ-৿"  # Bengali
    "฀-๿"  # Thai
    "぀-ヿ"  # Hiragana + Katakana
    "㐀-鿿"  # CJK
    "가-힯"  # Hangul
    "]"
)


def tagged_artifact(output: str, tag: str) -> str:
    """Extract a controller-owned artifact from OpenCode's terminal output."""
    clean = ANSI_RE.sub("", output)
    match = re.search(
        rf"<\s*{re.escape(tag)}\s*>\s*(.*?)\s*<\s*/\s*{re.escape(tag)}\s*>",
        clean,
        re.DOTALL,
    )
    if not match or not match.group(1).strip():
        raise PipelineError(f"model response did not contain a non-empty <{tag}> artifact")
    return match.group(1).strip() + "\n"


_HATTER_TAG_RE = re.compile(r"<\s*/?\s*HATTER_ARTIFACT\s*>", re.IGNORECASE)


def draft_artifact(output: str) -> Tuple[str, bool]:
    """Extract the Hatter chapter, salvaging an untagged or unclosed draft.

    Prose-tuned models (Cydonia and the like) reliably write a clean chapter but
    routinely ignore the ``<HATTER_ARTIFACT>`` wrapper, finishing with
    ``finish_reason: stop``. The draft is the deliverable, not bookkeeping, so a
    missing wrapper must not dead-end the chapter. Returns ``(draft_text,
    tagged)`` where ``tagged`` is False when the wrapper had to be salvaged or was
    absent; the caller's length guard still rejects genuinely empty output.
    """
    clean = ANSI_RE.sub("", output)
    tag = "HATTER_ARTIFACT"
    closed = re.search(
        rf"<\s*{tag}\s*>\s*(.*?)\s*<\s*/\s*{tag}\s*>", clean, re.DOTALL
    )
    if closed and closed.group(1).strip():
        return closed.group(1).strip() + "\n", True
    open_only = re.search(rf"<\s*{tag}\s*>\s*(.*)$", clean, re.DOTALL)
    if open_only and open_only.group(1).strip():
        return open_only.group(1).strip() + "\n", False
    # No usable wrapper: the whole response is the chapter. Strip any stray tag
    # fragments the model may have sprinkled in and take the prose as written.
    salvaged = _HATTER_TAG_RE.sub("", clean).strip()
    if salvaged:
        return salvaged + "\n", False
    return "", False


# Models sometimes append their own handoff footer — a horizontal rule followed
# by italic bookkeeping like "*Word count: 1489*" / "*Status: pending Hare …*".
# That must never reach a published chapter.
_FOOTER_META_RE = re.compile(
    r"^(word count|words|status|next state|state|target|minimum|draft|note)\b",
    re.IGNORECASE,
)


def strip_model_footer(text: str) -> str:
    """Drop a trailing rule-plus-metadata footer; leave real scene breaks alone."""
    body = text.rstrip()
    rules = list(re.finditer(r"\n[ \t]*-{3,}[ \t]*\n", body))
    if not rules:
        return body + "\n"
    last = rules[-1]
    tail_lines = [line.strip() for line in body[last.end():].splitlines() if line.strip()]
    if tail_lines and all(
        _FOOTER_META_RE.match(line.strip("*_ ")) for line in tail_lines
    ):
        return body[: last.start()].rstrip() + "\n"
    return body + "\n"


def write_state(transaction: Path, stage: Stage) -> None:
    counts: Dict[str, int] = {}
    for name in ("Hatter Draft.md", "Hare Candidate.md"):
        path = transaction / name
        if artifact_exists(path):
            counts[name] = count_words(path)
    data = {
        "stage": STAGE_NAMES[stage],
        "derived_from_files": True,
        "word_counts": counts,
        "updated_at": dt.datetime.now(dt.timezone.utc).isoformat(),
    }
    atomic_write(transaction / "State.json", json.dumps(data, indent=2) + "\n")


def restart_omlx() -> None:
    """Abort an orphaned generation after a controller timeout."""
    studio = load_studio()
    subprocess.run(["pkill", "-TERM", "-x", "omlx-server"], check=False)
    subprocess.run(
        ["pkill", "-TERM", "-f", "/Applications/oMLX.app/Contents/MacOS/oMLX"],
        check=False,
    )
    time.sleep(2)
    subprocess.run(["open", "-a", "oMLX"], check=False)
    base_url = str(studio.provider["base_url"]).rsplit("/v1", 1)[0]
    deadline = time.monotonic() + int(studio.runtime["restart_ready_seconds"])
    while time.monotonic() < deadline:
        try:
            with urllib.request.urlopen(base_url + "/health", timeout=2):
                return
        except Exception:
            time.sleep(1)
    raise PipelineError("oMLX did not become healthy after restart")


def prepare_model(agent: str) -> None:
    """Select the model for a stage.

    oMLX loads and swaps weights by id on demand, so the default path simply
    requests the right model id (run_agent sends it) and lets oMLX manage memory
    — no app restart. The legacy ``restart_omlx`` mode stays available for
    environments where on-demand swapping is unavailable.
    """
    global _active_model_family
    studio = load_studio()
    requested = str(studio.role(agent).family)
    if _active_model_family == requested:
        return
    previous = _active_model_family or "unknown/previous session"
    if str(studio.runtime.get("model_switch", "on_demand")) == "restart_omlx":
        print(f"  oMLX unload: {previous} -> {requested}", flush=True)
        restart_omlx()
    else:
        print(f"  oMLX load: {previous} -> {requested}", flush=True)
    _active_model_family = requested


def agent_system_prompt(agent: str) -> str:
    cast = {
        "alice": ROOT / "Alice.md", "hatter": ROOT / "Hatter.md",
        "hare": ROOT / "Hare.md", "caterpillar": ROOT / "Caterpillar.md",
        "white-rabbit": ROOT / "White Rabbit.md",
    }
    path = cast.get(agent)
    if path is None:
        try:
            text = INTERNAL_AGENT_PROMPTS[agent]
        except KeyError as error:
            raise PipelineError(f"no controller contract for role {agent!r}") from error
    else:
        text = path.read_text(encoding="utf-8")
        if text.startswith("---\n"):
            closing = text.find("\n---\n", 4)
            if closing >= 0:
                text = text[closing + 5 :].strip()
            else:
                text = text.strip()
        else:
            text = text.strip()
    if agent in {"hatter", "hare", "hatter-polisher", "bill-the-lizard", "white-knight", "duchess"}:
        craft_path = ROOT / "Craft Rules.md"
        if not artifact_exists(craft_path):
            raise PipelineError(f"missing core fiction craft layer: {craft_path}")
        craft = craft_path.read_text(encoding="utf-8").strip()
        return craft + "\n\n# Role contract\n\n" + text
    return text


def run_agent(agent: str, prompt: str, log_path: Path, max_output: Optional[int] = None) -> str:
    """Run one non-thinking oMLX completion; there is no autonomous agent loop."""
    global _active_model_family, _run_calls
    studio = load_studio()
    role = studio.role(agent)
    if _run_started is not None and time.monotonic() - _run_started > int(studio.runtime["chapter_max_seconds"]):
        raise PipelineError("chapter execution budget exhausted before another model call")
    if _run_calls >= int(studio.runtime["chapter_max_calls"]):
        raise PipelineError("chapter model-call budget exhausted before another model call")
    system = agent_system_prompt(agent)
    estimated_input = (len(system) + len(prompt)) // 4
    if estimated_input > role.input_budget:
        raise PipelineError(
            f"{agent} input context exceeds Studio.toml budget "
            f"({estimated_input}/{role.input_budget} tokens); compact the Bible or chapter plan"
        )
    prepare_model(agent)
    _run_calls += 1
    output_limit = min(role.max_output, max_output or role.max_output)
    payload = {
        "model": role.model_id,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": prompt},
        ],
        "temperature": role.temperature,
        "max_tokens": output_limit,
    }
    if role.thinking:
        # Suppress chain-of-thought on thinking-capable models. Models without a
        # thinking mode (e.g. Mistral-based Cydonia) reject this kwarg with a
        # 400, so omit it for them (Studio.toml: thinking = false).
        payload["chat_template_kwargs"] = {"enable_thinking": False}
    try:
        api_key = studio.api_key
    except StudioError as error:
        raise PipelineError(str(error)) from error
    request = urllib.request.Request(
        studio.provider["base_url"].rstrip("/") + "/chat/completions",
        data=json.dumps(payload).encode("utf-8"),
        headers={
            "Content-Type": "application/json",
            "Authorization": f"Bearer {api_key}",
        },
        method="POST",
    )
    started_at = dt.datetime.now(dt.timezone.utc)
    started = time.monotonic()
    result = None
    last_error: Optional[Exception] = None
    for attempt in range(2):
        try:
            with urllib.request.urlopen(request, timeout=role.timeout_seconds) as response:
                result = json.loads(response.read().decode("utf-8"))
            break
        except urllib.error.HTTPError as error:
            last_error = error
        except (TimeoutError, urllib.error.URLError) as error:
            last_error = error
        if attempt == 0:
            if str(studio.runtime.get("model_switch", "on_demand")) == "restart_omlx":
                print(f"  {agent}: operational retry after oMLX restart", flush=True)
                restart_omlx()
                _active_model_family = None
                prepare_model(agent)
            else:
                print(f"  {agent}: operational retry", flush=True)
            if _run_calls >= int(studio.runtime["chapter_max_calls"]):
                raise PipelineError("chapter model-call budget exhausted before operational retry")
            _run_calls += 1
            continue
    if result is None:
        if isinstance(last_error, urllib.error.HTTPError):
            body = last_error.read().decode("utf-8", errors="replace")
            raise PipelineError(f"{agent} oMLX HTTP {last_error.code}: {body[-2000:]}") from last_error
        raise PipelineError(f"{agent} oMLX request failed after one clean retry: {last_error}") from last_error

    elapsed = time.monotonic() - started
    try:
        choice = result["choices"][0]
        output = choice["message"]["content"]
        finish_reason = choice.get("finish_reason")
    except (KeyError, IndexError, TypeError) as error:
        raise PipelineError(f"invalid oMLX response for {agent}: {result}") from error
    returned_model = result.get("model")
    if returned_model and returned_model != role.model_id:
        raise PipelineError(
            f"{agent} returned model {returned_model!r}, expected {role.model_id!r}"
        )
    atomic_write(log_path, output)
    atomic_write(
        log_path.with_suffix(".meta.json"),
        json.dumps(
            {
                "role": agent,
                "family": role.family,
                "model": role.model_id,
                "started_at": started_at.isoformat(),
                "finished_at": dt.datetime.now(dt.timezone.utc).isoformat(),
                "elapsed_seconds": round(elapsed, 3),
                "finish_reason": finish_reason,
            },
            indent=2,
            sort_keys=True,
        )
        + "\n",
    )
    if finish_reason not in {"stop", "length"}:
        raise PipelineError(
            f"{agent} stopped with finish_reason={finish_reason!r}; artifact was not accepted"
        )
    if finish_reason == "length":
        print(f"  {agent}: output limit reached; validating closed artifact", flush=True)
    print(f"  {agent}: {elapsed:.1f}s", flush=True)
    return output


def ensure_ready(bible: str) -> None:
    normalized = bible.replace("*", "").lower()
    if "status: ready" not in normalized:
        raise PipelineError("Story Bible status is not ready")


def _field_value(text: str, labels: Sequence[str]) -> Optional[str]:
    for line in text.splitlines():
        plain = line.replace("*", "").replace("`", "").strip().lstrip("- ")
        for label in labels:
            prefix = label + ":"
            if plain.lower().startswith(prefix.lower()):
                return plain[len(prefix) :].strip()
    return None


def validate_brief_voice_overrides(bible_text: str, brief_text: str) -> None:
    """Briefs may copy an explicit Bible override but never infer one."""
    expected = _field_value(bible_text, ("Voice overrides",))
    actual = _field_value(brief_text, ("Voice overrides", "Tone overrides"))
    empty_values = {"", "none", "no overrides", "n/a"}
    if expected is None or expected.lower() in empty_values:
        if actual is not None and actual.lower() not in empty_values:
            raise PipelineError(
                "Alice invented a voice override not present in Story Bible.md"
            )
        return
    if actual != expected:
        raise PipelineError(
            "Brief voice override does not exactly match Story Bible.md"
        )


def migrate_legacy(book: str) -> Path:
    current = WORKING / book
    legacy = LEGACY_WORKING / book
    WORKING.mkdir(parents=True, exist_ok=True)
    if legacy.exists() and current.exists():
        raise PipelineError(
            f"both legacy and current working folders exist: {legacy} and {current}"
        )
    if legacy.exists():
        print(f"Migrating {legacy.relative_to(ROOT)} -> {current.relative_to(ROOT)}")
        shutil.move(str(legacy), str(current))
    current.mkdir(parents=True, exist_ok=True)
    return current


def bible_path_for(book: str) -> Path:
    return BIBLES / f"{book}.md"


def chapter_paths(book: str, number: int, title: str) -> Tuple[Path, Path]:
    transaction = WORKING / book / f"Chapter {number:02d}"
    published = STORIES / book / f"{number:02d} - {title}.md"
    return transaction, published


def ensure_wikilink(bible_path: Path, book: str, number: int, title: str) -> None:
    text = bible_path.read_text(encoding="utf-8")
    link = f"[[Stories/{book}/{number:02d} - {title}]]"
    if link in text:
        return
    if "## Chapters" not in text:
        text = text.rstrip() + "\n\n## Chapters\n"
    text = text.rstrip() + f"\n{link}\n"
    atomic_write(bible_path, text)


def collect_model_audit(transaction: Path) -> List[dict]:
    entries = []
    for path in (transaction / "Runs").glob("*.meta.json"):
        try:
            entry = json.loads(path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as error:
            raise PipelineError(f"invalid model audit {path}: {error}") from error
        if not all(entry.get(key) for key in ("role", "family", "model")):
            raise PipelineError(f"incomplete model audit: {path}")
        entry["artifact"] = path.name.removesuffix(".meta.json")
        entries.append(entry)
    return sorted(entries, key=lambda item: (item.get("started_at", ""), item["artifact"]))


def update_manifest(
    manifest_path: Path,
    number: int,
    published: Path,
    words: int,
    model_audit: Optional[List[dict]] = None,
    exception: Optional[dict] = None,
) -> None:
    data = {"chapters": {}}
    if manifest_path.exists():
        try:
            data = json.loads(manifest_path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as error:
            raise PipelineError(f"invalid Manifest.json: {error}")
    digest = hashlib.sha256(published.read_bytes()).hexdigest()
    entry = {
        "path": str(published.relative_to(ROOT)),
        "sha256": digest,
        "word_count": words,
        "status": "complete",
        "model_audit": model_audit or [],
        "updated_at": dt.datetime.now(dt.timezone.utc).isoformat(),
    }
    if exception:
        entry["exception"] = exception
    data.setdefault("chapters", {})[f"{number:02d}"] = entry
    atomic_write(manifest_path, json.dumps(data, indent=2, sort_keys=True) + "\n")


def reconcile_manifest(book: str, chapters: List[Tuple[int, str]], book_working: Path) -> None:
    """Repair advisory manifest state without ever inventing a published chapter."""
    path = book_working / "Manifest.json"
    data = {"chapters": {}}
    if path.exists():
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as error:
            raise PipelineError(f"invalid Manifest.json: {error}") from error
    known = data.setdefault("chapters", {})
    changed = False
    for number, title in chapters:
        key = f"{number:02d}"
        published = STORIES / book / f"{number:02d} - {title}.md"
        entry = known.get(key)
        if published.exists() and not entry:
            known[key] = {
                "path": str(published.relative_to(ROOT)),
                "sha256": hashlib.sha256(published.read_bytes()).hexdigest(),
                "word_count": count_words(published),
                "status": "imported",
                "model_audit": [],
                "updated_at": dt.datetime.now(dt.timezone.utc).isoformat(),
            }
            changed = True
        elif entry and entry.get("status") in {"complete", "imported"} and not published.exists():
            entry["status"] = "orphaned"
            entry["orphaned_at"] = dt.datetime.now(dt.timezone.utc).isoformat()
            changed = True
    if changed:
        atomic_write(path, json.dumps(data, indent=2, sort_keys=True) + "\n")


def create_brief(
    book: str,
    number: int,
    title: str,
    bible_path: Path,
    transaction: Path,
    target: int,
    minimum: int,
) -> None:
    brief = transaction / "Brief.md"
    previous = sorted((STORIES / book).glob(f"{number - 1:02d} - *.md")) if number > 1 else []
    previous_text = previous[0].read_text(encoding="utf-8") if previous else "No previous chapter."
    previous_words = previous_text.split()
    if len(previous_words) > 1200:
        previous_text = "[last 1,200 words only]\n" + " ".join(previous_words[-1200:])
    bible_text = bible_path.read_text(encoding="utf-8")
    voice = ensure_voice_selected(bible_text)
    overrides = _field_value(bible_text, ("Voice overrides",)) or "None"
    section = chapter_section(bible_text, number)
    author_direction = bible_section(bible_text, "Author Direction", 400)
    author_block = (
        ""
        if author_direction.strip() in {"", "Not specified."}
        else f"### Author Direction (honor exactly)\n\n{author_direction}\n\n"
    )
    content = f"""# Chapter {number:02d}: {title} Brief

Voice Pack: {voice}
Voice overrides: {overrides}
Target: {target}
Minimum: {minimum}

## Viewpoint and Tense

Use the viewpoint and tense defined by the Bible or selected voice pack. If the
Bible does not specify them, use close third-person limited and past tense.

## Relevant Canon

{author_block}### Story Intent

{bible_section(bible_text, "Story Intent", 450)}

### Canon and World Rules

{bible_section(bible_text, "Canon and World Rules", 700)}

### Characters and Relationships

{bible_section(bible_text, "Characters and Relationships", 700)}

### Timeline and Current State

{bible_section(bible_text, "Timeline and Current State", 450)}

### Unresolved Threads

{bible_section(bible_text, "Unresolved Threads", 350)}

## Immediate Continuity

{previous_text}

## Required Chapter Plan

{section}

## Continuity Constraints

- Preserve all ordered events and the stated ending state.
- Use the previous chapter only for immediate continuity.
- Do not reset resources, danger, knowledge, or emotional cost.
- Do not introduce a sequel hook that prevents this planned story from ending.

## Forbidden Moves

- Do not write around the chapter plan with summary.
- Do not solve the central problem through unexplained luck, invisible helpers,
  unlimited money, unlimited compute, or sudden off-page access.
- Do not change the selected voice pack or invent voice overrides.
- Do not mention the harness, Bible, controller, Hatter, Hare, or Caterpillar in
  manuscript prose.
"""
    validate_brief_voice_overrides(bible_text, content)
    atomic_write(brief, content)


def run_hatter(transaction: Path, minimum: int) -> None:
    brief = transaction / "Brief.md"
    draft = transaction / "Hatter Draft.md"
    draft_target = max(800, int(minimum * 0.72))
    brief_text = brief.read_text(encoding="utf-8")
    voice_name, voice_text = voice_pack_text(brief_text)
    prompt = f"""Process one Hatter artifact using only the embedded Brief and
voice pack. The controller has already loaded {voice_name}; do not call a skill
or use any tool. Write a complete first-pass
chapter of roughly {draft_target} words, with a hard preference for 1,100-1,500
words. It may be shorter than the final minimum because Hare owns expansion.
Preserve all planned events and ending. Return only the complete Markdown
chapter between <HATTER_ARTIFACT> and </HATTER_ARTIFACT>. You must close the
artifact tag. The controller will write {draft}. Do not add a handoff, count
words, search files, edit memory, or invoke another role."""
    prompt += f"""

<voice-pack name="{voice_name}">
{voice_text}
</voice-pack>

<brief>
{brief_text}
</brief>"""
    output = run_agent(
        "hatter", prompt, transaction / "Runs" / "hatter.log",
        max_output=min(
            4096,
            int(draft_target * float(load_studio().runtime["token_ratio"]) * 1.55) + 900,
        ),
    )
    draft_text, tagged = draft_artifact(output)
    if not tagged and draft_text:
        print("  hatter: draft had no artifact wrapper; salvaged the prose as written", flush=True)
    atomic_write(draft, draft_text)
    if count_words(draft) < 500:
        raise PipelineError("Hatter Draft.md is implausibly short")


def run_hare(transaction: Path, minimum: int, target: int) -> None:
    brief = transaction / "Brief.md"
    draft = transaction / "Hatter Draft.md"
    candidate = transaction / "Hare Candidate.md"
    brief_text = hare_context(transaction, brief.read_text(encoding="utf-8"))
    draft_text = draft.read_text(encoding="utf-8")
    voice_name, voice_text = voice_pack_text(brief_text)
    expanded = selective_hare_expansion(
        transaction,
        draft_text,
        brief_text,
        voice_name,
        voice_text,
        minimum,
        target,
        "hare.log",
        require_minimum=False,
    )
    atomic_write(candidate, expanded)
    words = count_words(candidate)
    print(f"  Hare candidate: {words} words", flush=True)


def hare_context(transaction: Path, brief_text: str) -> str:
    packets = sorted((transaction / "Research").glob("*.md"))
    if len(packets) > 2:
        raise PipelineError("a chapter may contain at most two research packets")
    if not packets:
        return brief_text
    sections = []
    for packet in packets:
        content = packet.read_text(encoding="utf-8").strip()
        words = len(content.split())
        if words > 800:
            raise PipelineError(f"research packet exceeds 800 words: {packet}")
        sections.append(f"### {packet.stem}\n\n{content}")
    return brief_text.rstrip() + "\n\n## Supplied research packets\n\n" + "\n\n".join(sections)


def expansion_slots(text: str, count: int) -> Tuple[str, List[str], List[int]]:
    paragraphs = [item.strip() for item in text.strip().split("\n\n") if item.strip()]
    if len(paragraphs) < count + 2:
        raise PipelineError("chapter has too few paragraphs for selective Hare expansion")
    indexes: List[int] = []
    for slot in range(1, count + 1):
        index = max(1, min(len(paragraphs) - 2, round(slot * len(paragraphs) / (count + 1))))
        while index in indexes and index < len(paragraphs) - 2:
            index += 1
        indexes.append(index)
    index_to_slot = {index: slot for slot, index in enumerate(indexes, 1)}
    marked: List[str] = []
    for index, paragraph in enumerate(paragraphs):
        marked.append(paragraph)
        if index in index_to_slot:
            marked.append(f"[EXPANSION_SLOT_{index_to_slot[index]}]")
    return "\n\n".join(marked), paragraphs, indexes


def selective_hare_expansion(
    transaction: Path,
    base_text: str,
    brief_text: str,
    voice_name: str,
    voice_text: str,
    minimum: int,
    target: int,
    log_name: str,
    require_minimum: bool = True,
) -> str:
    base_words = len(base_text.split())
    desired = max(minimum + 100 - base_words, min(1000, target - base_words))
    desired = max(300, desired)
    slot_count = max(2, min(4, (desired + 249) // 250))
    words_per_slot = max(180, (desired + slot_count - 1) // slot_count)
    marked, paragraphs, indexes = expansion_slots(base_text, slot_count)
    prompt = f"""Act as a selective creative co-author. Using only the embedded
context, write exactly {slot_count} insertion passages for the marked locations.
Each insertion should be about {words_per_slot} words and must flow between its
surrounding paragraphs. Deepen only existing action, emotional causality,
sensory grounding, dialogue texture, transitions, climax, or aftermath. Add no
new event, revelation, relationship, power, conflict, subplot, or outcome. Do not
repeat surrounding sentences. Write prose only: no headings, notes, analysis, or
word-count discussion. Use no tools.

Return exactly this structure:
<HARE_INSERTIONS>
<INSERT_1>prose for slot 1</INSERT_1>
...
<INSERT_{slot_count}>prose for slot {slot_count}</INSERT_{slot_count}>
</HARE_INSERTIONS>

<voice-pack name="{voice_name}">
{voice_text}
</voice-pack>

<brief>
{brief_text}
</brief>

<chapter-with-slots>
{marked}
</chapter-with-slots>"""
    output = run_agent(
        "hare", prompt, transaction / "Runs" / log_name,
        # The budget must cover every requested slot; run_agent still caps it
        # at the hare role's configured max_output. A hard floor-independent
        # constant here truncated the artifact mid-tag whenever the slots
        # legitimately needed more, surfacing as "no usable insertions".
        max_output=int(slot_count * words_per_slot * float(load_studio().runtime["token_ratio"])) + 256,
    )
    clean = ANSI_RE.sub("", output)
    insertions: Dict[int, str] = {}
    for slot in range(1, slot_count + 1):
        match = re.search(
            rf"<INSERT_{slot}>\s*(.*?)\s*</INSERT_{slot}>", clean, re.DOTALL
        )
        if match and match.group(1).strip():
            insertions[slot] = match.group(1).strip()
    if not insertions:
        raise PipelineError("Hare returned no usable insertions")
    if len(insertions) < slot_count:
        # A prose model dropping one tag must not void the whole expansion:
        # missing slots simply stay unexpanded and the length gate decides.
        print(
            f"  hare: salvaged {len(insertions)}/{slot_count} insertions",
            flush=True,
        )

    merged: List[str] = []
    slot_by_index = {index: slot for slot, index in enumerate(indexes, 1)}
    for index, paragraph in enumerate(paragraphs):
        merged.append(paragraph)
        slot = slot_by_index.get(index)
        if slot in insertions:
            merged.append(insertions[slot])
    result = "\n\n".join(merged).strip() + "\n"
    if require_minimum and len(result.split()) < minimum:
        raise PipelineError(
            f"selective Hare pass remained short ({len(result.split())}/{minimum})"
        )
    return result


def expand_hare_once(transaction: Path, minimum: int, target: int) -> int:
    """Allow one bounded expansion, with a durable marker preventing loops."""
    marker = transaction / "Hare Expansion Attempted.json"
    candidate = transaction / "Hare Candidate.md"
    words = count_words(candidate)
    if words >= minimum:
        return minimum
    if marker.exists():
        ratio = float(load_studio().runtime["automatic_length_exception_ratio"])
        if words >= int(minimum * ratio):
            atomic_write(
                transaction / "Length Exception.json",
                json.dumps({"minimum": minimum, "accepted_minimum": words, "ratio": ratio}, indent=2) + "\n",
            )
            return words
        review_required(
            transaction, "length", "LENGTH_GATE",
            f"Hare Candidate.md remains short ({words}/{minimum}) after its one controlled expansion attempt",
            ["lower_minimum", "retry_hare", "restart_from_brief", "discard"],
            {"words": words, "minimum": minimum, "automatic_exception_ratio": ratio},
        )

    atomic_write(
        marker,
        json.dumps(
            {
                "attempted_at": dt.datetime.now(dt.timezone.utc).isoformat(),
                "before_words": words,
                "minimum": minimum,
            },
            indent=2,
        )
        + "\n",
    )
    brief_text = hare_context(
        transaction, (transaction / "Brief.md").read_text(encoding="utf-8")
    )
    candidate_text = candidate.read_text(encoding="utf-8")
    voice_name, voice_text = voice_pack_text(brief_text)
    expanded = selective_hare_expansion(
        transaction,
        candidate_text,
        brief_text,
        voice_name,
        voice_text,
        minimum,
        target,
        "hare-expansion.log",
    )
    atomic_write(candidate, expanded)
    expanded_words = count_words(candidate)
    if expanded_words < minimum:
        ratio = float(load_studio().runtime["automatic_length_exception_ratio"])
        if expanded_words >= int(minimum * ratio):
            atomic_write(
                transaction / "Length Exception.json",
                json.dumps({"minimum": minimum, "accepted_minimum": expanded_words, "ratio": ratio}, indent=2) + "\n",
            )
            print(f"  Length exception: {expanded_words}/{minimum} ({ratio:.0%} floor)", flush=True)
            return expanded_words
        review_required(
            transaction, "length", "LENGTH_GATE",
            f"Hare Candidate.md remains short ({expanded_words}/{minimum}) after its one controlled expansion attempt",
            ["lower_minimum", "retry_hare", "restart_from_brief", "discard"],
            {"words": expanded_words, "minimum": minimum, "automatic_exception_ratio": ratio},
        )
    print(f"  Hare expanded candidate: {expanded_words} words", flush=True)
    return minimum


def prose_style_issues(text: str) -> List[str]:
    sentences = [
        sentence.strip()
        for sentence in re.split(r'(?<=[.!?])(?:[\"”’*]+)?\s+', text)
        if sentence.strip()
    ]
    openings: Dict[str, int] = {}
    short_run = 0
    max_short_run = 0
    for sentence in sentences:
        words = re.findall(r"\b[A-Za-z][A-Za-z’'-]*\b", sentence)
        if words:
            opening = " ".join(word.lower() for word in words[:2])
            openings[opening] = openings.get(opening, 0) + 1
        short_run = short_run + 1 if len(words) <= 6 else 0
        max_short_run = max(max_short_run, short_run)
    issues = []
    if openings:
        opening, count = max(openings.items(), key=lambda item: item[1])
        threshold = max(6, int(len(sentences) * 0.05) + 1)
        if count > threshold:
            issues.append(
                f"sentence opening {opening!r} repeats {count} times (limit {threshold})"
            )
    formula_count = sum(
        text.lower().count(phrase)
        for phrase in ("not just", "wasn't just", "was not just", "not merely")
    )
    if formula_count > 3:
        issues.append(f"not-X-but-Y style formulas occur {formula_count} times")
    copula_count = len(
        re.findall(r"\bit (?:was|wasn't|wasn’t)\b", text, re.IGNORECASE)
    )
    copula_limit = max(12, int(len(sentences) * 0.08) + 1)
    if copula_count > copula_limit:
        issues.append(
            f"it-was/wasn't constructions occur {copula_count} times "
            f"(limit {copula_limit})"
        )
    paragraphs = [
        re.sub(r"\s+", " ", paragraph.strip())
        for paragraph in text.split("\n\n")
        if len(paragraph.split()) >= 20
    ]
    duplicates = sum(count - 1 for count in Counter(paragraphs).values() if count > 1)
    if duplicates:
        issues.append(f"exact long paragraphs are duplicated {duplicates} times")
    if max_short_run > 5:
        issues.append(f"short-sentence run reaches {max_short_run}")
    if re.search(r"\b[A-Z][A-Za-z]+[’']ing\b", text):
        issues.append("malformed possessive/participle token detected")
    artifact_patterns = (
        r"\brapid-fire staccato\b",
        r"\bCalibrationtal\b",
        r"\beventualation\b",
    )
    found_artifacts = [
        pattern for pattern in artifact_patterns if re.search(pattern, text, re.IGNORECASE)
    ]
    if found_artifacts:
        issues.append("model-artifact phrase or typo detected")
    if FOREIGN_SCRIPT_RE.search(text):
        issues.append("foreign-script characters detected (possible corruption)")
    return issues


def style_issue_penalty(text: str) -> int:
    """Return a comparable severity score for the deterministic style gate."""
    penalty = 0
    for issue in prose_style_issues(text):
        numbers = [int(value) for value in re.findall(r"\d+", issue)]
        if "limit" in issue and len(numbers) >= 2:
            penalty += max(1, numbers[0] - numbers[1])
        elif "short-sentence run" in issue and numbers:
            penalty += max(1, numbers[0] - 5)
        elif "not-X-but-Y" in issue and numbers:
            penalty += max(1, numbers[0] - 3)
        elif "duplicated" in issue and numbers:
            penalty += numbers[0] * 20
        else:
            penalty += 20
    return penalty


def residual_style_is_publishable(text: str, tolerance: int = 10) -> bool:
    """Allow a small voice-dependent residue after both repairs, never corruption."""
    issues = prose_style_issues(text)
    hard_markers = (
        "duplicated",
        "malformed",
        "model-artifact",
        "foreign-script",
    )
    return (
        bool(issues)
        and style_issue_penalty(text) <= tolerance
        and not any(marker in issue for marker in hard_markers for issue in issues)
    )


def style_repair_targets(text: str, limit: int = 8) -> Tuple[List[str], List[int]]:
    """Select the paragraphs contributing most to repetition and short runs."""
    paragraphs = [item.strip() for item in text.strip().split("\n\n") if item.strip()]
    ranked: List[Tuple[int, int]] = []
    paragraph_counts = Counter(re.sub(r"\s+", " ", item) for item in paragraphs)
    seen_paragraphs: Counter[str] = Counter()
    for index, paragraph in enumerate(paragraphs):
        if paragraph.startswith("#"):
            continue
        normalized_paragraph = re.sub(r"\s+", " ", paragraph)
        duplicate_copy = (
            paragraph_counts[normalized_paragraph] > 1
            and seen_paragraphs[normalized_paragraph] > 0
        )
        seen_paragraphs[normalized_paragraph] += 1
        sentences = [
            sentence.strip()
            for sentence in re.split(r'(?<=[.!?])(?:[\"”’*]+)?\s+', paragraph)
            if sentence.strip()
        ]
        openings: Counter[str] = Counter()
        short_run = 0
        max_short_run = 0
        for sentence in sentences:
            words = re.findall(r"\b[A-Za-z][A-Za-z’'-]*\b", sentence)
            if words:
                openings[" ".join(word.lower() for word in words[:2])] += 1
            short_run = short_run + 1 if len(words) <= 6 else 0
            max_short_run = max(max_short_run, short_run)
        repeated_openings = sum(max(0, count - 1) for count in openings.values())
        copulas = len(re.findall(r"\bit (?:was|wasn't|wasn’t)\b", paragraph, re.I))
        formulas = sum(
            paragraph.lower().count(phrase)
            for phrase in ("not just", "wasn't just", "was not just", "not merely")
        )
        score = copulas * 5 + repeated_openings * 3 + formulas * 4
        score += max(0, max_short_run - 3) * 2
        if duplicate_copy:
            score += 100
        if FOREIGN_SCRIPT_RE.search(paragraph):
            score += 100
        if score:
            ranked.append((score, index))
    indexes = sorted(index for _, index in sorted(ranked, reverse=True)[:limit])
    return paragraphs, indexes


def tagged_style_replacements(output: str, count: int) -> List[str]:
    clean = ANSI_RE.sub("", output)
    replacements = []
    for number in range(1, count + 1):
        match = re.search(
            rf"<REPLACEMENT_{number}>\s*(.*?)\s*</REPLACEMENT_{number}>",
            clean,
            re.DOTALL,
        )
        if not match or not match.group(1).strip():
            raise PipelineError(f"style repair omitted replacement {number}")
        replacements.append(match.group(1).strip())
    return replacements


def partial_style_replacements(output: str, count: int) -> Dict[int, str]:
    """Collect whichever numbered replacements the polisher actually returned.

    Prose models routinely drop one tag out of several (the chapter-3 dead-end:
    "style repair omitted replacement 5"). A missing replacement simply leaves
    that paragraph as it was; only usable slots are applied. Salvage over raise,
    always — the deterministic penalty comparison decides whether the partial
    repair is kept.
    """
    clean = ANSI_RE.sub("", output)
    replacements: Dict[int, str] = {}
    for number in range(1, count + 1):
        match = re.search(
            rf"<REPLACEMENT_{number}>\s*(.*?)\s*</REPLACEMENT_{number}>",
            clean,
            re.DOTALL,
        )
        if match and match.group(1).strip():
            replacements[number] = match.group(1).strip()
    return replacements


def _accept_repaired_length(transaction: Path, text: str, minimum: int) -> bool:
    """Apply the standard automatic length-exception floor to a repaired text.

    A style repair that trims a candidate a few percent under its minimum is a
    wording change, not a story loss; blocking at 98% of minimum (the Winter
    Relay chapter-1 dead-end) helps nobody. At or above the configured ratio
    the shortfall is recorded as a length exception; below it the repair is
    still rejected.
    """
    words = len(text.split())
    if words >= minimum:
        return True
    ratio = float(load_studio().runtime["automatic_length_exception_ratio"])
    if words >= int(minimum * ratio):
        atomic_write(
            transaction / "Length Exception.json",
            json.dumps(
                {"minimum": minimum, "accepted_minimum": words, "ratio": ratio, "cause": "style repair"},
                indent=2,
            )
            + "\n",
        )
        print(f"  Length exception after style repair: {words}/{minimum} ({ratio:.0%} floor)", flush=True)
        return True
    return False


def polish_candidate_once(transaction: Path, minimum: int) -> None:
    candidate = transaction / "Hare Candidate.md"
    if (transaction / "Style Exception.json").exists():
        return
    text = candidate.read_text(encoding="utf-8")
    brief_text = (transaction / "Brief.md").read_text(encoding="utf-8")
    voice_name, voice_text = voice_pack_text(brief_text)
    attempts = (
        ("Targeted Style Repair 1.json", "style-repair-1.log", "style-repair-1-candidate.md"),
    )
    for attempt_number, (marker_name, log_name, recovered_name) in enumerate(attempts, 1):
        issues = prose_style_issues(text)
        if not issues:
            return
        marker = transaction / marker_name
        log_path = transaction / "Runs" / log_name
        recovered = transaction / "Runs" / recovered_name
        if marker.exists() and recovered.is_file():
            repaired = recovered.read_text(encoding="utf-8")
            if not _accept_repaired_length(transaction, repaired, minimum):
                raise PipelineError(
                    f"style repair {attempt_number} recovered artifact is below minimum"
                )
            atomic_write(candidate, repaired)
            text = repaired
            print(f"  Hatter targeted repair {attempt_number}: recovered", flush=True)
            continue
        elif marker.exists():
            # A crash between marker and recovered artifact (e.g. the repair
            # result was rejected) must not dead-end the chapter; re-attempt.
            marker.unlink()
            print(
                f"  Hatter targeted repair {attempt_number}: stale marker without "
                "artifact; re-attempting the repair",
                flush=True,
            )

        paragraphs, indexes = style_repair_targets(text)
        if not indexes:
            break
        before_penalty = style_issue_penalty(text)
        atomic_write(
            marker,
            json.dumps(
                {
                    "attempted_at": dt.datetime.now(dt.timezone.utc).isoformat(),
                    "issues": issues,
                    "paragraph_indexes": indexes,
                    "before_penalty": before_penalty,
                },
                indent=2,
            )
            + "\n",
        )
        repair_blocks = "\n\n".join(
            f"<PARAGRAPH_{slot}>\n{paragraphs[index]}\n</PARAGRAPH_{slot}>"
            for slot, index in enumerate(indexes, 1)
        )
        prompt = f"""Perform targeted style repair {attempt_number} of at most two.
Rewrite exactly the numbered paragraphs below, not the whole chapter. Preserve
every fact, action, image, viewpoint, tense, causality, and paragraph function.
Vary sentence openings and lengths. Use `it was` at most once per replacement.
Do not create runs of more than three sentences of six words or fewer. Preserve
roughly the original amount of detail; add no plot and no commentary. Return
exactly one non-empty replacement for each supplied paragraph using these tags:
<STYLE_REPAIRS>
<REPLACEMENT_1>complete replacement paragraph</REPLACEMENT_1>
...
<REPLACEMENT_{len(indexes)}>complete replacement paragraph</REPLACEMENT_{len(indexes)}>
</STYLE_REPAIRS>

<measured-style-issues>
{chr(10).join('- ' + issue for issue in issues)}
</measured-style-issues>
<voice-pack name="{voice_name}">
{voice_text}
</voice-pack>
<brief>
{brief_text}
</brief>

<paragraphs-to-repair>
{repair_blocks}
</paragraphs-to-repair>"""
        output = run_agent(
            "hatter-polisher", prompt, log_path,
            max_output=min(2200, int(len(repair_blocks.split()) * float(load_studio().runtime["token_ratio"])) + 256),
        )
        replacements = partial_style_replacements(output, len(indexes))
        if not replacements:
            print(
                f"  Hatter targeted repair {attempt_number}: no usable replacements "
                "returned; keeping candidate as written",
                flush=True,
            )
            break
        if len(replacements) < len(indexes):
            print(
                f"  Hatter targeted repair {attempt_number}: salvaged "
                f"{len(replacements)}/{len(indexes)} replacements",
                flush=True,
            )
        repaired_paragraphs = list(paragraphs)
        for slot, index in enumerate(indexes, 1):
            if slot in replacements:
                repaired_paragraphs[index] = replacements[slot]
        repaired = "\n\n".join(repaired_paragraphs).strip() + "\n"
        if not _accept_repaired_length(transaction, repaired, minimum):
            raise PipelineError(
                "targeted style repair shortened candidate below minimum "
                f"({len(repaired.split())}/{minimum})"
            )
        after_penalty = style_issue_penalty(repaired)
        if after_penalty < before_penalty:
            text = repaired
            atomic_write(candidate, text)
        atomic_write(recovered, text)
        print(
            f"  Hatter targeted repair {attempt_number}: penalty "
            f"{before_penalty} -> {style_issue_penalty(text)}, {len(text.split())} words",
            flush=True,
        )
    remaining = prose_style_issues(text)
    if remaining:
        if residual_style_is_publishable(text):
            print(
                "  Style gate accepted small voice-dependent residue after one "
                f"repair (penalty {style_issue_penalty(text)}): "
                + "; ".join(remaining),
                flush=True,
            )
            return
        review_required(
            transaction,
            "style",
            "STYLE_GATE",
            "candidate still fails style gate after one targeted repair: " + "; ".join(remaining),
            ["retry_hare", "restart_from_brief", "accept_style_exception", "discard"],
            {"penalty": style_issue_penalty(text), "issues": remaining},
        )


def _numbered_paragraphs(text: str) -> Tuple[List[str], str]:
    paragraphs = [item.strip() for item in text.strip().split("\n\n") if item.strip()]
    numbered = "\n\n".join(
        f"<PARAGRAPH_{slot}>\n{para}\n</PARAGRAPH_{slot}>"
        for slot, para in enumerate(paragraphs, 1)
    )
    return paragraphs, numbered


_VERDICT_RE = re.compile(r"VERDICT\s*:\s*(publish|revise)", re.IGNORECASE)
_CRITIC_ISSUE_RE = re.compile(r"paragraph\s+(\d+)\s*[:—–-]\s*(.+)", re.IGNORECASE)


def parse_critique(output: str) -> Tuple[str, List[Tuple[int, str]]]:
    """Parse the critic's verdict and paragraph-anchored issues.

    A missing or mangled verdict means publish: the critique loop is a quality
    amplifier, never a gate, so sloppy critic output must not stall a chapter.
    """
    clean = ANSI_RE.sub("", output)
    block = re.search(r"<\s*CRITIQUE\s*>\s*(.*?)\s*(?:<\s*/\s*CRITIQUE\s*>|\Z)", clean, re.DOTALL)
    body = block.group(1) if block else clean
    verdict_match = _VERDICT_RE.search(body)
    if not verdict_match:
        return "publish", []
    verdict = verdict_match.group(1).lower()
    issues: List[Tuple[int, str]] = []
    seen = set()
    for line in body.splitlines():
        match = _CRITIC_ISSUE_RE.search(line)
        if not match:
            continue
        index = int(match.group(1))
        note = " ".join(match.group(2).split()).strip()
        if index in seen or len(note.split()) < 3:
            continue
        seen.add(index)
        issues.append((index, note))
        if len(issues) == 5:
            break
    if verdict == "revise" and not issues:
        return "publish", []
    return verdict, issues


def critique_and_revise(transaction: Path, minimum: int, max_passes: int = 2) -> None:
    """Bounded draft→critique→revise convergence before continuity and publish.

    Each pass: the critic measures the candidate against its brief; if it says
    revise, the chapter-doctor fixes exactly the named paragraphs. Durable
    per-pass markers keep resumed runs from re-critiquing, and the loop is
    purely advisory — it improves the candidate or leaves it alone, it never
    blocks publishing.
    """
    candidate = transaction / "Hare Candidate.md"
    brief_text = (transaction / "Brief.md").read_text(encoding="utf-8")
    voice_name, voice_text = voice_pack_text(brief_text)
    studio = load_studio()
    for attempt in range(1, max_passes + 1):
        marker = transaction / f"Critique Pass {attempt}.json"
        if marker.exists():
            continue
        # Never spend the calls the continuity stage still needs.
        if _run_calls + 3 > int(studio.runtime["chapter_max_calls"]):
            print("  duchess: skipped; model-call budget reserved for continuity", flush=True)
            return
        text = candidate.read_text(encoding="utf-8")
        paragraphs, numbered = _numbered_paragraphs(text)
        critic_prompt = f"""Judge this chapter candidate against its brief, voice pack, and your
craft standards. The controller numbered every paragraph. Report at most five
concrete fixable problems, each anchored to one numbered paragraph. If the
chapter delivers its planned events, ending state, and voice competently, the
verdict is publish.

Return exactly:
<CRITIQUE>
VERDICT: publish or revise
- paragraph N: the problem and what would fix it
</CRITIQUE>

<voice-pack name="{voice_name}">
{voice_text}
</voice-pack>

<brief>
{brief_text}
</brief>

<candidate>
{numbered}
</candidate>"""
        output = run_agent("duchess", critic_prompt, transaction / "Runs" / f"duchess-{attempt}.log")
        verdict, issues = parse_critique(output)
        record = {
            "attempted_at": dt.datetime.now(dt.timezone.utc).isoformat(),
            "verdict": verdict,
            "issues": [{"paragraph": index, "note": note} for index, note in issues],
        }
        if verdict == "publish":
            atomic_write(marker, json.dumps(record, indent=2) + "\n")
            print(f"  duchess pass {attempt}: publishable", flush=True)
            return
        issue_lines = "\n".join(f"- paragraph {index}: {note}" for index, note in issues)
        doctor_prompt = f"""The critic found these problems in a chapter still in production. Fix
exactly these problems in exactly these paragraphs, nothing else. Keep every
planned event and all surrounding continuity. Each replacement must be a full
paragraph carrying at least as much story as the original.

<critic-issues>
{issue_lines}
</critic-issues>

<voice-pack name="{voice_name}">
{voice_text}
</voice-pack>

<brief>
{brief_text}
</brief>

The chapter, one numbered paragraph at a time:

{numbered}

Return one <EDIT paragraph="N" op="replace">…</EDIT> per fixed paragraph. Emit
nothing for paragraphs the critic did not name."""
        output = run_agent(
            "white-knight", doctor_prompt, transaction / "Runs" / f"white-knight-{attempt}.log"
        )
        edits = parse_revise_edits(output, len(paragraphs))
        named = {index for index, _ in issues}
        edits = [edit for edit in edits if edit[0] in named]
        record["edits"] = len(edits)
        atomic_write(marker, json.dumps(record, indent=2) + "\n")
        if not edits:
            print(f"  duchess pass {attempt}: revision produced no usable edits; keeping candidate", flush=True)
            return
        revised_paragraphs = list(paragraphs)
        for index, op, replacement in edits:
            revised_paragraphs[index - 1] = None if op == "delete" else replacement
        revised = "\n\n".join(para for para in revised_paragraphs if para is not None).strip() + "\n"
        before_words = len(text.split())
        revised_words = len(revised.split())
        floor = max(int(minimum * 0.9), int(before_words * 0.8))
        if (
            revised_words < floor
            or FOREIGN_SCRIPT_RE.search(revised)
            or style_issue_penalty(revised) > style_issue_penalty(text) + 10
        ):
            print(
                f"  duchess pass {attempt}: revision rejected by guards "
                f"({revised_words} words, floor {floor}); keeping candidate",
                flush=True,
            )
            return
        atomic_write(candidate, revised)
        print(
            f"  duchess pass {attempt}: applied {len(edits)} targeted edits "
            f"({before_words} -> {revised_words} words)",
            flush=True,
        )
    # Out of passes: the loop is advisory; the deterministic gates still stand.


UNVERIFIED_CONTINUITY = (
    "# Continuity Report (unverified)\n\n"
    "Automated continuity extraction returned no usable artifact for this "
    "chapter, so it was published without a verified report. Review the chapter "
    "manually before relying on its canon.\n\n"
    "## Contradictions Requiring Judgment\n"
    "- None identified (continuity extraction unavailable).\n"
)


def caterpillar_artifact(output: str) -> Tuple[str, bool]:
    """Extract the continuity report, salvaging a truncated (unclosed) artifact.

    Continuity is bookkeeping, not a publish gate. GPT-OSS routinely hits its
    output ceiling and never emits the closing tag; rather than blocking the
    whole chapter, salvage everything after the opening tag and flag it
    unverified. Returns ``(report_text, verified)`` where ``verified`` is False
    when the artifact had to be salvaged or could not be found at all.
    """
    clean = ANSI_RE.sub("", output)
    tag = "CATERPILLAR_ARTIFACT"
    closed = re.search(
        rf"<\s*{tag}\s*>\s*(.*?)\s*<\s*/\s*{tag}\s*>", clean, re.DOTALL
    )
    if closed and closed.group(1).strip():
        return closed.group(1).strip() + "\n", True
    open_only = re.search(rf"<\s*{tag}\s*>\s*(.*)$", clean, re.DOTALL)
    if open_only and open_only.group(1).strip():
        return open_only.group(1).strip() + "\n", False
    return "", False


def run_caterpillar(transaction: Path, bible_path: Path) -> None:
    brief = transaction / "Brief.md"
    candidate = transaction / "Hare Candidate.md"
    report = transaction / "Continuity Report.md"
    brief_text = brief.read_text(encoding="utf-8")
    candidate_text = candidate.read_text(encoding="utf-8")
    bible_text = bible_path.read_text(encoding="utf-8")
    prompt = f"""Perform one Caterpillar continuity action using only the embedded
context. Do not use tools, read, list, glob, grep, or search files. Produce a
compact factual continuity report. Include only new canon, character/relationship/knowledge
state changes, exact ending state, thread movement, and contradictions requiring
judgment. Distinguish fact from inference. Return only the complete Markdown
report between <CATERPILLAR_ARTIFACT> and </CATERPILLAR_ARTIFACT>. The controller
will write {report}. Do not edit the Bible or invoke another role.

<brief>
{brief_text}
</brief>

<candidate>
{candidate_text}
</candidate>

<story-bible>
{bible_text}
</story-bible>"""
    try:
        output = run_agent("caterpillar", prompt, transaction / "Runs" / "caterpillar.log")
    except PipelineError as err:
        # Budget overflow or timeout: continuity is bookkeeping, not a publish gate.
        # Record an unverified placeholder and let the chapter through.
        print(f"  caterpillar: skipped due to pipeline error ({err}); publishing unverified", flush=True)
        atomic_write(report, UNVERIFIED_CONTINUITY)
        return
    report_text, verified = caterpillar_artifact(output)
    if not report_text:
        report_text = UNVERIFIED_CONTINUITY
        print(
            "  caterpillar: no usable artifact; recording unverified report and "
            "publishing anyway",
            flush=True,
        )
    elif not verified:
        report_text = (
            "> Continuity unverified: the report was truncated before its closing "
            "tag; review before relying on this chapter's canon.\n\n" + report_text
        )
        print("  caterpillar: salvaged truncated report; marked unverified", flush=True)
    atomic_write(report, report_text)


def finalize_bible(
    transaction: Path, bible_path: Path, number: int, title: str
) -> None:
    report = transaction / "Continuity Report.md"
    report_text = report.read_text(encoding="utf-8").strip()
    if re.search(r"Contradictions.*\n(?!- \*\*None|None)", report_text, re.IGNORECASE):
        # Reports are still preserved for inspection; do not guess through a
        # possible contradiction during an unattended run.
        contradiction_block = re.search(
            r"## Contradictions.*?(?=\n## |\Z)", report_text, re.IGNORECASE | re.DOTALL
        )
        if contradiction_block and "none" not in contradiction_block.group(0).lower():
            review_required(
                transaction, "continuity", "CONTINUITY_CONTRADICTION",
                "Continuity Report contains a contradiction",
                ["restart_from_brief", "discard"],
                {"report": str(report.relative_to(ROOT))},
            )

    text = bible_path.read_text(encoding="utf-8")
    heading_pattern = re.compile(
        rf"(^###\s+Chapter\s+{number:02d}\s*(?::|—|-)\s*{re.escape(title)}\s*$)",
        re.MULTILINE,
    )
    match = heading_pattern.search(text)
    if not match:
        raise PipelineError(f"cannot locate Chapter {number:02d} plan in Bible")
    section_end_match = re.search(r"^###\s+Chapter\s+\d+|^##\s+Chapters", text[match.end():], re.MULTILINE)
    section_end = match.end() + section_end_match.start() if section_end_match else len(text)
    section = text[match.end():section_end]
    if re.search(r"^\s*-\s*\*\*Status:\*\*", section, re.MULTILINE):
        section = re.sub(
            r"^\s*-\s*\*\*Status:\*\*.*$",
            "\n- **Status:** complete",
            section,
            count=1,
            flags=re.MULTILINE,
        )
    else:
        section = "\n- **Status:** complete" + section
    text = text[:match.end()] + section + text[section_end:]

    start = f"<!-- continuity:chapter-{number:02d}:start -->"
    end = f"<!-- continuity:chapter-{number:02d}:end -->"
    block = (
        f"{start}\n#### Chapter {number:02d} — {title}\n\n"
        f"{report_text}\n{end}"
    )
    existing = re.compile(re.escape(start) + r".*?" + re.escape(end), re.DOTALL)
    if existing.search(text):
        text = existing.sub(block, text, count=1)
    elif "## Continuity Updates" in text:
        insert_at = text.index("## Continuity Updates") + len("## Continuity Updates")
        text = text[:insert_at] + "\n\n" + block + text[insert_at:]
    else:
        chapters_at = text.find("## Chapters")
        continuity = "## Continuity Updates\n\n" + block + "\n\n"
        if chapters_at >= 0:
            text = text[:chapters_at] + continuity + text[chapters_at:]
        else:
            text = text.rstrip() + "\n\n" + continuity

    atomic_write(bible_path, text)
    ensure_wikilink(bible_path, bible_path.stem, number, title)
    atomic_write(
        transaction / "Runs" / "finalize.log",
        "Deterministic Bible merge completed from Continuity Report.md\n",
    )


def publish_chapter(
    book_working: Path,
    transaction: Path,
    published: Path,
    number: int,
) -> None:
    candidate = transaction / "Hare Candidate.md"
    model_audit = collect_model_audit(transaction)
    if published.exists():
        raise PipelineError(f"refusing to overwrite published chapter: {published}")
    published.parent.mkdir(parents=True, exist_ok=True)
    cleaned = strip_model_footer(candidate.read_text(encoding="utf-8"))
    temp = published.with_name(f".{published.name}.publishing")
    temp.write_text(cleaned, encoding="utf-8")
    os.replace(str(temp), str(published))
    words = count_words(published)
    exception_path = transaction / "Length Exception.json"
    exception = (
        json.loads(exception_path.read_text(encoding="utf-8"))
        if exception_path.exists()
        else None
    )
    update_manifest(
        book_working / "Manifest.json", number, published, words, model_audit, exception
    )
    outcome = write_outcome(
        transaction, "published", stage="committed", code="PUBLISHED",
        message=f"published {published.relative_to(ROOT)}",
        measurements={"word_count": words},
    )
    outcomes = book_working / "Outcomes"
    outcomes.mkdir(parents=True, exist_ok=True)
    atomic_write(outcomes / f"Chapter {number:02d}.json", json.dumps(outcome, indent=2) + "\n")
    shutil.rmtree(str(transaction))
    print(f"  published: {published.relative_to(ROOT)} ({words} words)", flush=True)


_EDIT_RE = re.compile(
    r'<\s*EDIT\s+paragraph\s*=\s*"(\d+)"\s+op\s*=\s*"(replace|delete)"\s*>(.*?)<\s*/\s*EDIT\s*>',
    re.DOTALL | re.IGNORECASE,
)


def parse_revise_edits(output: str, paragraph_count: int) -> List[Tuple[int, str, str]]:
    """Parse the reviser's <EDIT paragraph=N op=replace|delete> markers.

    Returns (index, op, text) tuples for in-range paragraphs. Replace edits with
    empty bodies and out-of-range indices are ignored rather than fatal, so a
    slightly sloppy model still yields the usable edits.
    """
    clean = ANSI_RE.sub("", output)
    edits: List[Tuple[int, str, str]] = []
    seen = set()
    for match in _EDIT_RE.finditer(clean):
        index = int(match.group(1))
        op = match.group(2).lower()
        text = match.group(3).strip()
        if not 1 <= index <= paragraph_count or index in seen:
            continue
        if op == "replace" and not text:
            continue
        seen.add(index)
        edits.append((index, op, text))
    return edits


def revise_chapter(book: str, number: int, instruction: str) -> dict:
    """Apply a plain-language author revision to an already-published chapter.

    The chapter is edited paragraph by paragraph — the reviser returns only the
    paragraphs that change — so untouched prose is preserved exactly and the
    output never has to hold a whole chapter. The prior version is archived
    before the new one replaces it.
    """
    global _run_started, _run_calls, _last_outcome
    instruction = (instruction or "").strip()
    if not instruction:
        raise PipelineError("revision needs an instruction describing the change")
    bible_path = bible_path_for(book)
    if not bible_path.exists():
        raise PipelineError(f"missing Story Bible: {bible_path}")
    bible_text = bible_path.read_text(encoding="utf-8")
    title = next((t for n, t in parse_chapters(bible_text) if n == number), None)
    if title is None:
        raise PipelineError(f"chapter {number:02d} not found in Bible")
    _, published = chapter_paths(book, number, title)
    if not published.exists():
        raise PipelineError(f"chapter {number:02d} isn't written yet; write it before revising")

    original = published.read_text(encoding="utf-8")
    paragraphs = [item.strip() for item in original.strip().split("\n\n") if item.strip()]
    if not paragraphs:
        raise PipelineError("the published chapter is empty")
    numbered = "\n\n".join(
        f"<PARAGRAPH_{slot}>\n{para}\n</PARAGRAPH_{slot}>"
        for slot, para in enumerate(paragraphs, 1)
    )
    canon = bible_section(bible_text, "Canon and World Rules", 500)
    prompt = f"""Apply this author revision to the chapter below, changing only what it asks
and leaving everything else identical. Keep continuity with the story canon.

<author-instruction>
{instruction}
</author-instruction>

<canon>
{canon}
</canon>

The chapter, one numbered paragraph at a time:

{numbered}

Return one <EDIT paragraph="N" op="replace">…</EDIT> for each paragraph you change,
or <EDIT paragraph="N" op="delete"></EDIT> to remove a paragraph. Emit nothing for
unchanged paragraphs."""

    transaction = WORKING / book / f"Chapter {number:02d}"
    runs = transaction / "Runs"
    runs.mkdir(parents=True, exist_ok=True)
    lock = acquire_lease(WORKING / ".omlx.lease", f"revise:{book}:{number}")
    _run_started = time.monotonic()
    _run_calls = 0
    try:
        output = run_agent("bill-the-lizard", prompt, runs / "bill-the-lizard.log")
    finally:
        lock.unlink(missing_ok=True)

    edits = parse_revise_edits(output, len(paragraphs))
    if not edits:
        raise PipelineError(
            "the reviser proposed no usable change; try a more specific instruction"
        )
    revised = list(paragraphs)
    for index, op, text in edits:
        revised[index - 1] = None if op == "delete" else text
    final_paragraphs = [para for para in revised if para is not None]
    if not final_paragraphs:
        raise PipelineError("that revision would delete the whole chapter; refused")
    revised_text = strip_model_footer("\n\n".join(final_paragraphs) + "\n")
    if len(revised_text.split()) < 0.5 * len(original.split()):
        raise PipelineError(
            "that revision shrank the chapter by more than half; refused — try a narrower change"
        )

    archive_dir = ARCHIVE / book
    archive_dir.mkdir(parents=True, exist_ok=True)
    stamp = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    shutil.copy2(str(published), str(archive_dir / f"{number:02d} - {title} ({stamp}).md"))
    atomic_write(published, revised_text)
    words = count_words(published)
    update_manifest(WORKING / book / "Manifest.json", number, published, words, collect_model_audit(transaction))
    shutil.rmtree(str(transaction), ignore_errors=True)

    print(f"  revised: {published.relative_to(ROOT)} ({len(edits)} edits, {words} words)", flush=True)
    outcome = {
        "schema": "alice.outcome/v1", "outcome": "revised", "operation": "revise",
        "book": book, "chapter": number, "title": title,
        "stage": "committed", "code": "REVISED",
        "message": str(published.relative_to(ROOT)),
        "measurements": {"word_count": words, "edits": len(edits)},
        "actions": [],
    }
    _last_outcome = outcome
    return outcome


def _revision_delta(book: str, number: int, title: str, current_text: str) -> Optional[str]:
    """Render what the latest revision of a chapter actually changed.

    The newest archived copy is the text as it stood before the last revision;
    diffing it against the published text yields the exact BEFORE/AFTER
    passages. Ripple's continuity check anchors on this delta — comparing whole
    chapters instead invites the detector to flag ordinary chapter-boundary
    evolution (time skips, new decisions) as contradictions.
    """
    candidates = sorted((ARCHIVE / book).glob(f"{number:02d} - {title} (*).md"))
    if not candidates:
        return None
    previous = candidates[-1].read_text(encoding="utf-8")
    old_paragraphs = [item.strip() for item in previous.strip().split("\n\n") if item.strip()]
    new_paragraphs = [item.strip() for item in current_text.strip().split("\n\n") if item.strip()]
    matcher = difflib.SequenceMatcher(a=old_paragraphs, b=new_paragraphs, autojunk=False)
    blocks = []
    for tag, old_start, old_end, new_start, new_end in matcher.get_opcodes():
        if tag == "equal":
            continue
        before = "\n".join(old_paragraphs[old_start:old_end]) or "(nothing)"
        after = "\n".join(new_paragraphs[new_start:new_end]) or "(removed)"
        blocks.append(f"BEFORE:\n{before}\n\nAFTER:\n{after}")
    if not blocks:
        return None
    delta = "\n\n---\n\n".join(blocks)
    words = delta.split()
    if len(words) > 1200:
        delta = " ".join(words[:1200]) + " …"
    return delta


def ripple_chapters(book: str, from_chapter: int) -> dict:
    """Propagate a revision downstream: reconcile every later published chapter.

    After the author revises chapter N, each published chapter after N is
    checked against the revised text and edited only where it now contradicts
    it — names, injuries, objects, knowledge, timeline. Chapters that already
    agree are left byte-for-byte untouched. Every edited chapter is archived
    first, and one refusal never stops the sweep.
    """
    global _run_started, _run_calls, _last_outcome
    bible_path = bible_path_for(book)
    if not bible_path.exists():
        raise PipelineError(f"missing Story Bible: {bible_path}")
    bible_text = bible_path.read_text(encoding="utf-8")
    chapters = parse_chapters(bible_text)
    source_title = next((t for n, t in chapters if n == from_chapter), None)
    if source_title is None:
        raise PipelineError(f"chapter {from_chapter:02d} not found in Bible")
    _, source_published = chapter_paths(book, from_chapter, source_title)
    if not source_published.exists():
        raise PipelineError(f"chapter {from_chapter:02d} isn't written; nothing to ripple from")
    downstream = [
        (number, title)
        for number, title in chapters
        if number > from_chapter and (STORIES / book / f"{number:02d} - {title}.md").exists()
    ]
    results: List[dict] = []
    if not downstream:
        outcome = {
            "schema": "alice.outcome/v1", "outcome": "rippled", "operation": "ripple",
            "book": book, "chapter": from_chapter, "stage": "committed", "code": "RIPPLE_EMPTY",
            "message": f"no published chapters after chapter {from_chapter:02d}",
            "measurements": {"checked": 0, "edited": 0}, "results": [], "actions": [],
        }
        _last_outcome = outcome
        return outcome

    source_text = source_published.read_text(encoding="utf-8")
    delta = _revision_delta(book, from_chapter, source_title, source_text)
    source_words = source_text.split()
    if len(source_words) > 2400:
        source_text = "[abridged to its last 2,400 words]\n" + " ".join(source_words[-2400:])
    if delta:
        change_context = f"""Only the passages below changed in the revision. BEFORE is the old text;
AFTER is now authoritative. Everything else in Chapter {from_chapter:02d} is unchanged.

<revision-changes>
{delta}
</revision-changes>"""
        scope = "the AFTER passages above"
    else:
        change_context = f"""<revised-chapter number="{from_chapter:02d}">
{source_text}
</revised-chapter>"""
        scope = "the revised chapter"
    canon = bible_section(bible_text, "Canon and World Rules", 400)
    runs = WORKING / book / "Ripple" / "Runs"
    runs.mkdir(parents=True, exist_ok=True)
    # Idempotency ledger: a chapter already reconciled against this exact
    # revision delta is skipped. Without it, every rerun invites the detector
    # to manufacture new "contradictions" and each sweep degrades the prose.
    state_path = WORKING / book / "Ripple State.json"
    try:
        ripple_state = json.loads(state_path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        ripple_state = {}
    delta_sha = hashlib.sha256((delta or source_text).encode("utf-8")).hexdigest()
    lock = acquire_lease(WORKING / ".omlx.lease", f"ripple:{book}:{from_chapter}")
    try:
        for number, title in downstream:
            _, published = chapter_paths(book, number, title)
            original = published.read_text(encoding="utf-8")
            ledger_key = f"{from_chapter:02d}->{number:02d}"
            chapter_sha = hashlib.sha256(original.encode("utf-8")).hexdigest()
            entry = ripple_state.get(ledger_key)
            if entry and entry.get("delta_sha") == delta_sha and entry.get("chapter_sha") == chapter_sha:
                print(f"  ripple chapter {number:02d}: already reconciled with this revision", flush=True)
                results.append({"chapter": number, "title": title, "status": "consistent", "edits": 0})
                continue
            paragraphs, numbered = _numbered_paragraphs(original)
            # Detect-then-edit, like the in-pipeline critique loop: a bare
            # "change only what contradicts" instruction invites a 27B model to
            # rewrite the whole chapter (the chapter-02 sweep returned one
            # replacement plus 84 deletes). Anchored issues first, surgery second.
            detect_prompt = f"""Chapter {from_chapter:02d} of this book was revised after later chapters were
written. {change_context}

Report every paragraph of Chapter {number:02d} that now CONTRADICTS {scope}:
facts, names, objects, origins, injuries, discoveries, knowledge the characters
could not yet have, elapsed time. Only a statement that is INCOMPATIBLE with the
changed content counts. A paragraph that simply does not mention the changed
facts is consistent — never ask for the new facts to be added or repeated.
Style, pacing, chapter-boundary time skips, new decisions, and everything the
revision did not touch are out of scope. If nothing conflicts, the verdict is
publish. Keep each finding to one or two sentences.

Return exactly:
<CRITIQUE>
VERDICT: publish or revise
- paragraph N: what it says now and what the revision requires instead
</CRITIQUE>

<canon>
{canon}
</canon>

Chapter {number:02d}, one numbered paragraph at a time:

{numbered}"""
            _run_started = time.monotonic()
            _run_calls = 0
            try:
                output = run_agent("duchess", detect_prompt, runs / f"ripple-detect-{number:02d}.log")
            except PipelineError as error:
                print(f"  ripple chapter {number:02d}: skipped ({error})", flush=True)
                results.append({"chapter": number, "title": title, "status": "skipped", "edits": 0})
                continue
            verdict, issues = parse_critique(output)
            if verdict == "publish":
                print(f"  ripple chapter {number:02d}: consistent", flush=True)
                results.append({"chapter": number, "title": title, "status": "consistent", "edits": 0})
                ripple_state[ledger_key] = {
                    "delta_sha": delta_sha, "chapter_sha": chapter_sha,
                    "checked_at": dt.datetime.now(dt.timezone.utc).isoformat(),
                }
                atomic_write(state_path, json.dumps(ripple_state, indent=2, sort_keys=True) + "\n")
                continue
            issue_lines = "\n".join(f"- paragraph {index}: {note}" for index, note in issues)
            doctor_prompt = f"""An earlier chapter of this book was revised; the continuity check found
these contradictions in the chapter below. Fix exactly these contradictions in
exactly these paragraphs, nothing else — keep every event, image, and the
paragraph's length and function. Each replacement must be a full paragraph.

<contradictions>
{issue_lines}
</contradictions>

{change_context}

The chapter to fix, one numbered paragraph at a time:

{numbered}

Return one <EDIT paragraph="N" op="replace">…</EDIT> per fixed paragraph. Emit
nothing for paragraphs the check did not name."""
            try:
                output = run_agent("white-knight", doctor_prompt, runs / f"ripple-fix-{number:02d}.log")
            except PipelineError as error:
                print(f"  ripple chapter {number:02d}: fix skipped ({error})", flush=True)
                results.append({"chapter": number, "title": title, "status": "skipped", "edits": 0})
                continue
            named = {index for index, _ in issues}
            edits = [edit for edit in parse_revise_edits(output, len(paragraphs)) if edit[0] in named]
            if not edits:
                print(f"  ripple chapter {number:02d}: no usable fix; left untouched", flush=True)
                results.append({"chapter": number, "title": title, "status": "rejected", "edits": 0})
                continue
            revised_paragraphs = list(paragraphs)
            for index, op, replacement in edits:
                revised_paragraphs[index - 1] = None if op == "delete" else replacement
            kept = [para for para in revised_paragraphs if para is not None]
            revised = strip_model_footer("\n\n".join(kept) + "\n") if kept else ""
            if (
                not revised
                or len(revised.split()) < 0.5 * len(original.split())
                or FOREIGN_SCRIPT_RE.search(revised)
            ):
                print(f"  ripple chapter {number:02d}: proposed edits rejected by guards", flush=True)
                results.append({"chapter": number, "title": title, "status": "rejected", "edits": 0})
                continue
            archive_dir = ARCHIVE / book
            archive_dir.mkdir(parents=True, exist_ok=True)
            stamp = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
            shutil.copy2(str(published), str(archive_dir / f"{number:02d} - {title} ({stamp}).md"))
            atomic_write(published, revised)
            update_manifest(WORKING / book / "Manifest.json", number, published, count_words(published))
            print(f"  ripple chapter {number:02d}: {len(edits)} continuity edits applied", flush=True)
            results.append({"chapter": number, "title": title, "status": "edited", "edits": len(edits)})
            ripple_state[ledger_key] = {
                "delta_sha": delta_sha,
                "chapter_sha": hashlib.sha256(revised.encode("utf-8")).hexdigest(),
                "checked_at": dt.datetime.now(dt.timezone.utc).isoformat(),
            }
            atomic_write(state_path, json.dumps(ripple_state, indent=2, sort_keys=True) + "\n")
    finally:
        lock.unlink(missing_ok=True)
        shutil.rmtree(WORKING / book / "Ripple", ignore_errors=True)

    edited = sum(1 for item in results if item["status"] == "edited")
    outcome = {
        "schema": "alice.outcome/v1", "outcome": "rippled", "operation": "ripple",
        "book": book, "chapter": from_chapter, "stage": "committed", "code": "RIPPLED",
        "message": f"checked {len(results)} chapters after chapter {from_chapter:02d}; edited {edited}",
        "measurements": {"checked": len(results), "edited": edited},
        "results": results, "actions": [],
    }
    _last_outcome = outcome
    return outcome


def _pid_is_alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
    except OSError:
        return False
    return True


def acquire_lease(path: Path, operation: str) -> Path:
    """Acquire a global, recoverable oMLX lease; never wait in a hidden loop."""
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        try:
            existing = json.loads(path.read_text(encoding="utf-8"))
            pid = int(existing.get("pid", 0))
        except (ValueError, json.JSONDecodeError):
            pid = 0
        if pid and _pid_is_alive(pid):
            raise PipelineError(f"another Alice controller owns oMLX (pid {pid})")
        stale = path.with_name(path.name + ".stale-" + dt.datetime.now().strftime("%Y%m%d%H%M%S"))
        os.replace(path, stale)
    payload = {
        "pid": os.getpid(), "operation": operation,
        "started_at": dt.datetime.now(dt.timezone.utc).isoformat(),
    }
    atomic_write(path, json.dumps(payload, indent=2) + "\n")
    return path


def _checkpoint_path(book: str, number: int) -> Path:
    return WORKING / book / f"Chapter {number:02d}" / "Outcome.json"


def _remove_transaction_artifacts(transaction: Path, names: Sequence[str]) -> None:
    for name in names:
        path = transaction / name
        if path.is_dir():
            shutil.rmtree(path)
        else:
            path.unlink(missing_ok=True)


def resolve_checkpoint(book: str, number: int, checkpoint_id: str, action: str, value: Optional[str] = None) -> dict:
    """Apply one explicit human decision to a reviewed, uncommitted transaction."""
    outcome_path = _checkpoint_path(book, number)
    if not outcome_path.is_file():
        raise PipelineError(f"no review checkpoint exists for Chapter {number:02d}")
    outcome = json.loads(outcome_path.read_text(encoding="utf-8"))
    if outcome.get("outcome") != "review_required":
        raise PipelineError("transaction is not awaiting review")
    if outcome.get("run_id") != checkpoint_id:
        raise PipelineError("checkpoint id is stale; inspect the current transaction first")
    allowed = set(outcome.get("actions", []))
    if action not in allowed:
        raise PipelineError(f"action {action!r} is not allowed; choose: {', '.join(sorted(allowed))}")
    transaction = outcome_path.parent
    if action == "discard":
        shutil.rmtree(transaction)
        return {
            "schema": "alice.outcome/v1", "outcome": "discarded", "stage": "discard",
            "code": "DISCARDED", "message": f"discarded Chapter {number:02d}", "actions": [],
        }
    if action == "retry_hare":
        _remove_transaction_artifacts(transaction, (
            "Hare Candidate.md", "Continuity Report.md", "Outcome.json", "Hare Expansion Attempted.json",
            "Length Exception.json", "Targeted Style Repair 1.json", "Style Exception.json",
            "Critique Pass 1.json", "Critique Pass 2.json",
        ))
        return {"schema": "alice.outcome/v1", "outcome": "ready", "stage": "hare", "code": "RETRY_HARE", "message": "Hare retry armed", "actions": ["run_chapter"]}
    if action == "restart_from_brief":
        _remove_transaction_artifacts(transaction, (
            "Hatter Draft.md", "Hare Candidate.md", "Continuity Report.md", "Outcome.json",
            "Hare Expansion Attempted.json", "Length Exception.json", "Targeted Style Repair 1.json", "Style Exception.json",
            "Critique Pass 1.json", "Critique Pass 2.json",
        ))
        return {"schema": "alice.outcome/v1", "outcome": "ready", "stage": "hatter", "code": "RESTART_BRIEF", "message": "Hatter restart armed", "actions": ["run_chapter"]}
    if action == "accept_style_exception":
        if outcome.get("code") != "STYLE_GATE":
            raise PipelineError("style exception can only resolve a style checkpoint")
        atomic_write(transaction / "Style Exception.json", json.dumps({"accepted_at": dt.datetime.now(dt.timezone.utc).isoformat(), "checkpoint": checkpoint_id}, indent=2) + "\n")
        outcome_path.unlink(missing_ok=True)
        return {"schema": "alice.outcome/v1", "outcome": "ready", "stage": "continuity", "code": "STYLE_EXCEPTION_ACCEPTED", "message": "style exception accepted", "actions": ["run_chapter"]}
    if action == "lower_minimum":
        if value is None or not value.isdigit():
            raise PipelineError("lower_minimum requires an integer word count")
        new_minimum = int(value)
        actual = int(outcome.get("measurements", {}).get("words", 0))
        if new_minimum < actual or new_minimum <= 0:
            raise PipelineError("new minimum must be a positive value at or above current candidate words")
        bible_path = bible_path_for(book)
        text = bible_path.read_text(encoding="utf-8")
        heading = re.compile(rf"(^###\s+Chapter\s+{number:02d}\b.*?)(?=^###\s+Chapter\s+\d+|^##\s+|\Z)", re.M | re.S)
        match = heading.search(text)
        if not match:
            raise PipelineError("cannot locate chapter plan to record its lower minimum")
        section = match.group(1)
        replacement = re.sub(r"(?im)^(-\s*\*\*Minimum:\*\*\s*)\d+.*$", rf"\g<1>{new_minimum}", section)
        if replacement == section:
            replacement = section.rstrip() + f"\n- **Minimum:** {new_minimum}\n"
        atomic_write(bible_path, text[:match.start()] + replacement + text[match.end():])
        outcome_path.unlink(missing_ok=True)
        return {"schema": "alice.outcome/v1", "outcome": "ready", "stage": "continuity", "code": "MINIMUM_LOWERED", "message": f"chapter minimum set to {new_minimum}", "actions": ["run_chapter"]}
    raise PipelineError(f"unhandled checkpoint action: {action}")


def inspect_book(book: str, chapter_filter: Optional[int]) -> int:
    bible_path = bible_path_for(book)
    if not bible_path.exists():
        raise PipelineError(f"missing Story Bible: {bible_path}")
    bible = bible_path.read_text(encoding="utf-8")
    rows = []
    for number, title in parse_chapters(bible):
        if chapter_filter is not None and number != chapter_filter:
            continue
        transaction, published = chapter_paths(book, number, title)
        if not transaction.exists() and (LEGACY_WORKING / book / f"Chapter {number:02d}").exists():
            transaction = LEGACY_WORKING / book / f"Chapter {number:02d}"
        stage = derive_stage(transaction, published.exists())
        rows.append(
            {
                "chapter": number,
                "title": title,
                "stage": STAGE_NAMES[stage],
                "next": next_action(transaction, published.exists()),
                "transaction": str(transaction.relative_to(ROOT)),
                "published": published.exists(),
            }
        )
    print(json.dumps(rows, indent=2))
    return 0


def checkpoint_pipeline_error(transaction: Path, error: PipelineError) -> None:
    """Turn an in-transaction failure into a resolvable review checkpoint.

    A bare ``blocked`` outcome with no checkpoint left the director with no legal
    move (the Bee chapter-2 dead-end). Every mid-chapter failure now carries a
    checkpoint id and explicit next actions, so the author can always retry,
    restart, or discard through ``alice-resolve-checkpoint``.
    """
    actions: List[str] = []
    if artifact_exists(transaction / "Hatter Draft.md"):
        actions.append("retry_hare")
    actions.extend(["restart_from_brief", "discard"])
    review_required(
        transaction,
        "pipeline",
        "PIPELINE_ERROR",
        str(error),
        actions,
        {"failed_stage": next_action(transaction, False)},
    )


def run_pipeline(book: str, chapter_filter: Optional[int]) -> int:
    global _run_started, _run_calls, _last_outcome
    _run_started = time.monotonic()
    _run_calls = 0
    _last_outcome = None
    bible_path = bible_path_for(book)
    if not bible_path.exists():
        raise PipelineError(f"missing Story Bible: {bible_path}")
    bible = bible_path.read_text(encoding="utf-8")
    ensure_ready(bible)
    chapters = parse_chapters(bible)
    if not chapters:
        raise PipelineError("no chapter plans found in the Story Bible")
    if chapter_filter is not None:
        chapters = [item for item in chapters if item[0] == chapter_filter]
        if not chapters:
            raise PipelineError(f"chapter {chapter_filter:02d} not found in Bible")

    book_working = migrate_legacy(book)
    reconcile_manifest(book, chapters, book_working)
    ensure_voice_selected(bible)
    target = parse_number(bible, "Default chapter target", 2200)
    minimum = parse_number(bible, "Default chapter minimum", 1800)
    lock = acquire_lease(WORKING / ".omlx.lease", f"pipeline:{book}")

    try:
        for number, title in chapters:
            transaction, published = chapter_paths(book, number, title)
            if published.exists():
                print(
                    f"Chapter {number:02d} — {title}: committed -> done",
                    flush=True,
                )
                print(
                    f"  already published: {published.relative_to(ROOT)} "
                    f"({count_words(published)} words)",
                    flush=True,
                )
                _last_outcome = {
                    "schema": "alice.outcome/v1", "outcome": "already_published",
                    "stage": "committed", "code": "ALREADY_PUBLISHED",
                    "message": str(published.relative_to(ROOT)), "actions": [],
                }
                continue
            transaction.mkdir(parents=True, exist_ok=True)
            (transaction / "Runs").mkdir(exist_ok=True)
            _run_started = time.monotonic()
            _run_calls = 0
            chapter_floor = chapter_minimum(bible, number, minimum)
            stage = derive_stage(transaction, False)
            print(
                f"Chapter {number:02d} — {title}: {STAGE_NAMES[stage]} -> "
                f"{next_action(transaction, published.exists())}",
                flush=True,
            )
            try:
                if stage < Stage.BRIEFED:
                    create_brief(book, number, title, bible_path, transaction, target, chapter_floor)
                    write_state(transaction, Stage.BRIEFED)
                if derive_stage(transaction, False) < Stage.DRAFTED:
                    run_hatter(transaction, chapter_floor)
                    write_state(transaction, Stage.DRAFTED)
                if derive_stage(transaction, False) < Stage.COAUTHORED:
                    run_hare(transaction, chapter_floor, target)
                    write_state(transaction, Stage.COAUTHORED)
                effective_minimum = expand_hare_once(transaction, chapter_floor, target)
                polish_candidate_once(transaction, effective_minimum)
                critique_and_revise(transaction, effective_minimum)
                if derive_stage(transaction, False) < Stage.VERIFIED:
                    run_caterpillar(transaction, bible_path)
                    write_state(transaction, Stage.VERIFIED)
                finalize_bible(transaction, bible_path, number, title)
                publish_chapter(book_working, transaction, published, number)
            except ReviewRequired:
                raise
            except PipelineError as error:
                checkpoint_pipeline_error(transaction, error)
            _last_outcome = json.loads(
                (book_working / "Outcomes" / f"Chapter {number:02d}.json").read_text(encoding="utf-8")
            )
        return 0
    finally:
        lock.unlink(missing_ok=True)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("book", help="folder name under Stories/")
    parser.add_argument("--chapter", type=int, help="run/inspect one chapter")
    parser.add_argument(
        "--inspect", action="store_true", help="show derived state without mutation"
    )
    return parser


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        if args.inspect:
            return inspect_book(args.book, args.chapter)
        status = run_pipeline(args.book, args.chapter)
        if _last_outcome:
            print(json.dumps(_last_outcome, ensure_ascii=False))
        return status
    except ReviewRequired as error:
        print(json.dumps(json.loads((error.transaction / "Outcome.json").read_text(encoding="utf-8")), ensure_ascii=False))
        return 3
    except PipelineError as error:
        print(json.dumps({
            "schema": "alice.outcome/v1", "outcome": "blocked", "code": "PIPELINE_BLOCKED",
            "message": str(error), "actions": [],
        }, ensure_ascii=False))
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
