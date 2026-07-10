"""One visible command interface for Alice Studio."""

from __future__ import annotations

import argparse
import json
import os
import sys

from . import studio


def _error(message: str) -> int:
    print(json.dumps({"schema": "alice.outcome/v1", "outcome": "blocked", "code": "STUDIO_CONFIG", "message": message}))
    return 2


def main(argv: list[str] | None = None) -> int:
    raw = list(sys.argv[1:] if argv is None else argv)
    if raw and raw[0] == "respond":
        # Shell-agnostic humanized front door (OpenCode, Claude Code, or any UI). It does
        # not compile OpenCode adapters and never leaks a stack trace to a writer.
        # The sentence stays friendly on an internal failure, but the exit code
        # goes to 1 so a background or looping shell can detect it.
        try:
            from .respond import dispatch
            print(dispatch(raw[1:]))
            return 0
        except Exception:
            print("Sorry — something went wrong on my side. Try that again?")
            return 1
    if raw and raw[0] == "test":
        # One front door for verification. Runs before adapter compilation on
        # purpose: the suite must pass on a machine with no Studio.toml at all.
        return _run_tests()
    if raw and raw[0] == "doctor":
        # Deterministic preflight; also deliberately before adapter compilation
        # so it can diagnose the very problems compilation would trip over.
        from .doctor import main as doctor_main
        return doctor_main(raw[1:])
    direct_operations = {
        "chapter", "story", "inspect", "extract-voice", "deconstruct",
        "review-voice", "approve-voice", "resolve", "migrate-layout", "start-story",
        "plan-story", "add-direction", "revise", "extend", "ripple", "reset-story",
    }
    if raw and raw[0] in direct_operations:
        try:
            studio.compile_adapters()
            return _dispatch(raw)
        except studio.StudioError as error:
            return _error(str(error))
    parser = argparse.ArgumentParser(prog="alice-cli")
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("sync")
    sub.add_parser("start")
    controller = sub.add_parser("controller")
    controller.add_argument("args", nargs=argparse.REMAINDER)
    args = parser.parse_args(raw)
    try:
        if args.command == "sync":
            print(studio.compile_adapters())
            return 0
        if args.command == "controller":
            if not studio.adapters_are_fresh():
                return _error("Studio controls changed. Quit OpenCode and restart with ./alice-opencode.")
            return _dispatch(args.args)
        if args.command == "start":
            studio.compile_adapters()
            os.execvp("opencode", ["opencode"])
    except studio.StudioError as error:
        return _error(str(error))
    return 0


def _run_tests() -> int:
    import subprocess
    root = studio.ROOT
    env = dict(os.environ)
    src = str(root / ".alice" / "src")
    existing = env.get("PYTHONPATH", "")
    env["PYTHONPATH"] = src + (os.pathsep + existing if existing else "")
    result = subprocess.run(
        [sys.executable, "-m", "unittest", "discover", "-s", str(root / ".alice" / "tests")],
        cwd=root,
        env=env,
    )
    return result.returncode


def _dispatch(argv: list[str]) -> int:
    if not argv:
        return _error("missing Alice operation")
    operation, *args = argv
    if operation in {"chapter", "story", "inspect"}:
        from .pipeline import main as pipeline_main
        if operation == "chapter":
            if len(args) != 2:
                return _error("usage: chapter BOOK NUMBER")
            return pipeline_main([args[0], "--chapter", args[1]])
        if operation == "inspect":
            if not args:
                return _error("usage: inspect BOOK [NUMBER]")
            rest = [args[0], "--inspect"] + (["--chapter", args[1]] if len(args) > 1 else [])
            return pipeline_main(rest)
        if len(args) != 1:
            return _error("usage: story BOOK")
        return pipeline_main([args[0]])
    if operation == "extract-voice":
        from .extract_voice import main as extract_main
        status = extract_main(args)
        if status == 0:
            studio.compile_adapters()
        return status
    if operation == "deconstruct":
        from .deconstruct import main as deconstruct_main
        if len(args) != 3:
            return _error("usage: deconstruct SOURCE BOOK VOICE_PACK")
        return deconstruct_main([args[0], args[1], "--voice", args[2]])
    if operation == "review-voice":
        from .voice_review import main as review_main
        return review_main(["review", *args])
    if operation == "approve-voice":
        from .voice_review import main as review_main
        status = review_main(["approve", *args])
        if status == 0:
            studio.compile_adapters()
        return status
    if operation == "resolve":
        from .pipeline import PipelineError, resolve_checkpoint
        if len(args) not in {4, 5}:
            return _error("usage: resolve BOOK CHAPTER CHECKPOINT_ID ACTION [VALUE]")
        try:
            result = resolve_checkpoint(args[0], int(args[1]), args[2], args[3], args[4] if len(args) == 5 else None)
        except PipelineError as error:
            return _error(str(error))
        print(json.dumps(result, ensure_ascii=False))
        return 0
    if operation == "migrate-layout":
        from .layout import main as migrate_main
        return migrate_main(args)
    if operation == "start-story":
        from .new_story import main as intake_main
        return intake_main(args)
    if operation == "plan-story":
        from .new_story import plan_main
        return plan_main(args)
    if operation == "add-direction":
        from .pipeline import PipelineError
        from .new_story import add_direction
        if len(args) == 2:
            book, chapter, notes = args[0], None, args[1]
        elif len(args) == 3:
            book, notes = args[0], args[2]
            if not args[1].isdigit():
                return _error("usage: add-direction BOOK [CHAPTER] NOTES")
            chapter = int(args[1])
        else:
            return _error("usage: add-direction BOOK [CHAPTER] NOTES")
        try:
            result = add_direction(book, notes, chapter)
        except PipelineError as error:
            return _error(str(error))
        print(json.dumps(result, ensure_ascii=False))
        return 0
    if operation == "revise":
        from .pipeline import PipelineError, revise_chapter
        if len(args) != 3 or not args[1].isdigit():
            return _error("usage: revise BOOK CHAPTER INSTRUCTION")
        try:
            result = revise_chapter(args[0], int(args[1]), args[2])
        except PipelineError as error:
            return _error(str(error))
        print(json.dumps(result, ensure_ascii=False))
        return 0
    if operation == "extend":
        from .pipeline import PipelineError
        from .new_story import extend_story
        if len(args) != 2:
            return _error("usage: extend BOOK INSTRUCTION")
        try:
            result = extend_story(args[0], args[1])
        except PipelineError as error:
            return _error(str(error))
        print(json.dumps(result, ensure_ascii=False))
        return 0
    if operation == "ripple":
        from .pipeline import PipelineError, ripple_chapters
        if len(args) != 2 or not args[1].isdigit():
            return _error("usage: ripple BOOK CHAPTER")
        try:
            result = ripple_chapters(args[0], int(args[1]))
        except PipelineError as error:
            return _error(str(error))
        print(json.dumps(result, ensure_ascii=False))
        return 0
    if operation == "reset-story":
        from .reset_story import main as reset_main
        return reset_main(args)
    return _error(f"unknown Alice operation: {operation}")


if __name__ == "__main__":
    raise SystemExit(main())
