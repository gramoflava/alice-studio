#!/usr/bin/env python3
"""Alice Studio — deterministic prose linter and book compiler.

Catches mechanical prose defects that language models routinely miss in their
own drafts (word counts, duplicate/near-duplicate sentences, meta leakage,
repetition, watch-verb pileups, rhythm uniformity). Zero external dependencies;
Python 3.9+.

Usage:
  python3 studio/lint.py check "Books/<Book>/01 - Title.md" [--min-words N] [--json]
  python3 studio/lint.py compile "Books/<Book>" [-o "/tmp/Book.md"]
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from collections import Counter
from difflib import SequenceMatcher
from pathlib import Path

try:
    import tomllib  # Python 3.11+
except ImportError:  # pragma: no cover
    tomllib = None

ROOT = Path(__file__).resolve().parent.parent

META_RE = re.compile(
    r"^\s*(Beat \d+:|Comment:|Status:\s*[^\w]|Chapter \d+:|TODO\b|FIXME\b|\bXXX\b"
    r"|<\w*ARTIFACT|\[[^\]]*ARTIFACT|\[[^\]]+\]\(https?://)",
    re.M | re.I,
)
SENT_RE = re.compile(r"(?<=[.!?])\s+")
WATCH_RE = re.compile(r"\b(watch\w*|look\w*|glance\w*|gaze\w*|stare\w*|sees?|saw)\b", re.I)
CHAPTER_FILE_RE = re.compile(r"^(\d+)\s*-\s*(.+)\.md$")

STOP_WORDS = {
    "about", "after", "again", "against", "before", "being", "between",
    "could", "every", "first", "found", "great", "herself", "himself",
    "itself", "little", "never", "nothing", "other", "right", "should",
    "since", "something", "still", "their", "there", "these", "thing",
    "think", "those", "through", "under", "until", "water", "where",
    "which", "while", "without", "would",
}


def norm(s: str) -> str:
    return re.sub(r"\s+", " ", s.strip().lower())


def split_title_and_body(text: str) -> tuple[str, str]:
    lines = text.splitlines()
    if lines and lines[0].startswith("#"):
        title = re.sub(r"^#+\s*", "", lines[0]).strip()
        title = re.sub(r"^Chapter\s+\d+\s*[:—-]\s*", "", title, flags=re.I).strip()
        body = "\n".join(lines[1:]).strip()
        return title, body
    return "", text.strip()


def load_lint_config() -> dict:
    cfg = {
        "min_words": None,
        "max_words": None,
        "max_em_dashes": 6,
        "max_semicolons": 4,
        "max_watch_per_1k": 6.0,
        "max_still_count": 8,
        "min_repeat_count": 7,
        "max_chain_words": 35,
        "max_chain_commas": 4,
        "min_rhythm_cv": 0.30,
        "check_title_echo": True,
        "extra_stop_words": [],
        "banned_phrases": [],
    }
    toml_path = ROOT / "custom" / "studio.toml"
    if tomllib is not None and toml_path.is_file():
        try:
            data = tomllib.loads(toml_path.read_text(encoding="utf-8"))
            for k, v in data.get("lint", {}).items():
                if k in cfg:
                    cfg[k] = v
        except Exception:
            pass
    return cfg


def analyze_chapter(path: Path, min_words: int | None = None) -> dict:
    cfg = load_lint_config()
    if min_words is not None:
        cfg["min_words"] = min_words

    text = path.read_text(encoding="utf-8")
    title, body = split_title_and_body(text)
    words = len(body.split())

    fails: list[str] = []
    warns: list[str] = []

    if cfg["min_words"] is not None and words < cfg["min_words"]:
        fails.append(f"length {words} words < minimum {cfg['min_words']}")
    if cfg["max_words"] is not None and words > cfg["max_words"]:
        warns.append(f"length {words} words > configured max {cfg['max_words']}")

    meta_hit = META_RE.search(body)
    if meta_hit:
        fails.append(f"prose meta leakage near: {meta_hit.group(0).strip()!r}")

    art_hit = re.search(r"<(\w*ARTIFACT)[^>]*>", text)
    if art_hit and not re.search(r"</" + re.escape(art_hit.group(1)) + r">", text):
        fails.append("unclosed artifact marker")

    if cfg["check_title_echo"] and title and len(title) >= 4 and norm(title) in norm(body):
        fails.append(f"chapter title {title!r} echoed verbatim inside prose")

    paras = [p.strip() for p in re.split(r"\n\s*\n", body) if len(p.split()) > 3]
    seen_paras: dict[str, int] = {}
    for idx, p in enumerate(paras, 1):
        key = norm(p)
        if key in seen_paras:
            fails.append(f"duplicate paragraph (¶{seen_paras[key]} = ¶{idx})")
        else:
            seen_paras[key] = idx

    long_sents = [s.strip() for p in paras for s in SENT_RE.split(p) if len(s.strip()) > 40]
    for i in range(len(long_sents)):
        ni = norm(long_sents[i])
        for j in range(i + 1, len(long_sents)):
            nj = norm(long_sents[j])
            if ni == nj:
                fails.append(f"duplicate sentence: {long_sents[i][:60]!r}")
                break
            if SequenceMatcher(None, ni, nj).ratio() > 0.86:
                fails.append(
                    f"near-duplicate sentence: {long_sents[i][:50]!r} ~ {long_sents[j][:50]!r}"
                )
                break

    # Mechanical prose-quality warnings
    n_semi = body.count(";")
    if n_semi > cfg["max_semicolons"]:
        warns.append(f"{n_semi} semicolons (limit {cfg['max_semicolons']}; check for stiffness)")

    n_dash = body.count("—")
    if n_dash > cfg["max_em_dashes"]:
        warns.append(f"{n_dash} em dashes (limit {cfg['max_em_dashes']}; use sparingly)")

    watch_count = len(WATCH_RE.findall(body))
    watch_per_k = watch_count * 1000.0 / max(1, words)
    if watch_per_k > cfg["max_watch_per_1k"]:
        warns.append(
            f"{watch_count} watch/look-family verbs ({watch_per_k:.1f}/1k words; aim ≤{cfg['max_watch_per_1k']})"
        )

    still_count = len(re.findall(r"\bstill\b", body, re.I))
    if still_count >= cfg["max_still_count"]:
        warns.append(f"'still' used {still_count}x (hedges piling up)")

    stop_set = STOP_WORDS | {w.strip().lower() for w in cfg["extra_stop_words"] if w.strip()}
    lower_body = body.lower()
    tokens = [w for w in re.findall(r"[a-z]{5,}", lower_body) if w not in stop_set]
    top_rep = [(w, c) for w, c in Counter(tokens).most_common(10) if c >= cfg["min_repeat_count"]]
    if top_rep:
        warns.append(
            "heavy content-word repetition: " + ", ".join(f"{w}×{c}" for w, c in top_rep)
        )

    for phrase in cfg["banned_phrases"]:
        p = phrase.strip()
        if p and p.lower() in lower_body:
            warns.append(f"custom banned phrase matched: {p!r}")

    all_sents = [s.strip() for s in SENT_RE.split(body) if len(s.split()) > 2]
    chains = [
        s
        for s in all_sents
        if len(s.split()) > cfg["max_chain_words"] and s.count(",") >= cfg["max_chain_commas"]
    ]
    if chains:
        warns.append(
            f"{len(chains)} chain sentence(s) >{cfg['max_chain_words']} words with {cfg['max_chain_commas']}+ commas "
            f"(first: {chains[0][:60]!r})"
        )

    lens = [len(s.split()) for s in all_sents]
    avg_len = round(sum(lens) / max(1, len(lens)), 1)
    if len(lens) >= 30:
        mean = sum(lens) / len(lens)
        sd = (sum((x - mean) ** 2 for x in lens) / len(lens)) ** 0.5
        if mean > 0 and (sd / mean) < cfg["min_rhythm_cv"]:
            warns.append(
                f"sentence lengths near-uniform (mean {mean:.1f}, sd {sd:.1f}) — vary rhythm"
            )

    return {
        "file": str(path),
        "title": title,
        "words": words,
        "paragraphs": len(paras),
        "avg_sentence_words": avg_len,
        "outcome": "ok" if not fails else "fail",
        "fails": fails,
        "warnings": warns,
    }


def cmd_check(args: argparse.Namespace) -> int:
    path = Path(args.file)
    if not path.exists():
        print(f"error: file not found: {path}", file=sys.stderr)
        return 2

    res = analyze_chapter(path, min_words=args.min_words)
    if args.json:
        print(json.dumps(res, ensure_ascii=False, indent=2))
    else:
        status = "OK" if res["outcome"] == "ok" else "FAIL"
        print(
            f"[{status}] {path.name} — {res['words']} words, "
            f"{res['paragraphs']} paragraphs, avg {res['avg_sentence_words']} words/sentence"
        )
        for item in res["fails"]:
            print(f"  FAIL: {item}")
        for item in res["warnings"]:
            print(f"  WARN: {item}")
        if not res["fails"] and not res["warnings"]:
            print("  Clean.")

    return 0 if res["outcome"] == "ok" else 1


def cmd_compile(args: argparse.Namespace) -> int:
    book_dir = Path(args.book_dir)
    if not book_dir.is_dir():
        print(f"error: book directory not found: {book_dir}", file=sys.stderr)
        return 2

    chapters: list[tuple[int, Path]] = []
    for p in book_dir.iterdir():
        if p.is_file():
            m = CHAPTER_FILE_RE.match(p.name)
            if m:
                chapters.append((int(m.group(1)), p))
    chapters.sort(key=lambda item: item[0])

    if not chapters:
        print(f"error: no chapter files (NN - Title.md) found in {book_dir}", file=sys.stderr)
        return 2

    parts = [f"# {book_dir.name}\n"]
    total_words = 0
    for nn, p in chapters:
        text = p.read_text(encoding="utf-8").strip()
        title, body = split_title_and_body(text)
        total_words += len(body.split())
        heading = f"## Chapter {nn}: {title}" if title else f"## Chapter {nn}"
        parts.append(f"{heading}\n\n{body}\n")

    compiled = "\n---\n\n".join(parts)
    if args.output:
        out_path = Path(args.output)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(compiled, encoding="utf-8")
        print(
            f"Compiled {len(chapters)} chapters ({total_words} words) -> {out_path}"
        )
    else:
        sys.stdout.write(compiled)
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(prog="studio/lint.py")
    sub = ap.add_subparsers(dest="cmd", required=True)

    c = sub.add_parser("check", help="Run deterministic prose checks on a chapter")
    c.add_argument("file", help="Path to chapter markdown file")
    c.add_argument("--min-words", type=int, default=None, help="Optional minimum word count")
    c.add_argument("--json", action="store_true", help="Output JSON")

    comp = sub.add_parser("compile", help="Compile book chapters into one manuscript")
    comp.add_argument("book_dir", help="Path to Books/<Book> directory")
    comp.add_argument("-o", "--output", default=None, help="Output markdown file (default: stdout)")

    args = ap.parse_args()
    if args.cmd == "check":
        return cmd_check(args)
    return cmd_compile(args)


if __name__ == "__main__":
    raise SystemExit(main())
