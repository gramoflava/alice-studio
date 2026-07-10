"""Author-visible Studio.toml registry and generated OpenCode adapters."""

from __future__ import annotations

import hashlib
import json
import os
import re
import shutil
import tomllib
from dataclasses import dataclass
from pathlib import Path
from typing import Any


ROOT = Path(__file__).resolve().parents[3]
RUNTIME = ROOT / ".alice"
OPENCODE = ROOT / ".opencode"
MANIFEST = RUNTIME / "generated-manifest.json"

CAST_FILES = {
    "alice": "Alice.md",
    "hatter": "Hatter.md",
    "hare": "Hare.md",
    "caterpillar": "Caterpillar.md",
    "white-rabbit": "White Rabbit.md",
}


class StudioError(RuntimeError):
    pass


@dataclass(frozen=True)
class RoleRuntime:
    name: str
    model_alias: str
    model_id: str
    family: str
    temperature: float
    max_output: int
    input_budget: int
    timeout_seconds: int
    thinking: bool


class Studio:
    def __init__(self, data: dict[str, Any]):
        self.data = data
        self.provider = data["provider"]
        self.models = data["models"]
        self.roles = data["roles"]
        self.frontends = data.get("frontends", {})
        self.runtime = data["runtime"]

    # Internal roles fall back through aliases until a [roles.*] section
    # matches; an explicit Studio.toml entry always wins. The legacy technical
    # names (planner/critic/chapter-doctor/reviser) still resolve so an older
    # Studio.toml keeps working after the Wonderland renames.
    ROLE_ALIASES = {
        "voice-extractor": "caterpillar", "bible-builder": "caterpillar",
        "voice-editor": "hare", "hatter-polisher": "hatter",
        "white-queen": "planner", "planner": "caterpillar",
        "duchess": "critic", "critic": "caterpillar",
        "white-knight": "bill-the-lizard", "chapter-doctor": "bill-the-lizard",
        "bill-the-lizard": "reviser",
    }

    def role(self, name: str) -> RoleRuntime:
        actual = name
        visited = set()
        while actual not in self.roles and actual in self.ROLE_ALIASES and actual not in visited:
            visited.add(actual)
            actual = self.ROLE_ALIASES[actual]
        try:
            role = self.roles[actual]
            model = self.models[role["model"]]
        except KeyError as error:
            raise StudioError(f"Studio.toml has no routing for role {name!r}") from error
        return RoleRuntime(
            name=name,
            model_alias=role["model"],
            model_id=model["id"],
            family=model["family"],
            temperature=float(role["temperature"]),
            max_output=int(role["max_output"]),
            input_budget=int(role["input_budget"]),
            timeout_seconds=int(role["timeout_seconds"]),
            thinking=bool(model.get("thinking", True)),
        )

    def opencode_director_limits(self) -> dict[str, int]:
        """Return the bounded OpenCode profile for the active director.

        The controller's creative roles need larger prompts than the persistent
        OpenCode chat. Keeping that chat budget here prevents a director routed
        to an otherwise large writing model from allocating its full KV cache.
        Older registries fall back to the Alice role budget.
        """
        config = self.frontends.get("opencode", {})
        if not isinstance(config, dict):
            raise StudioError("[frontends.opencode] must be a table")
        director = self.role("alice")
        input_budget = int(config.get("input_budget", director.input_budget))
        max_output = int(config.get("max_output", director.max_output))
        if input_budget <= 0 or max_output <= 0:
            raise StudioError("OpenCode input_budget and max_output must be positive")
        return {"context": input_budget + max_output, "output": max_output}

    def opencode_compaction(self) -> bool:
        config = self.frontends.get("opencode", {})
        if not isinstance(config, dict):
            raise StudioError("[frontends.opencode] must be a table")
        return bool(config.get("compaction", False))

    @property
    def api_key(self) -> str:
        name = self.provider["api_key_env"]
        value = os.environ.get(name, "").strip()
        if not value:
            raise StudioError(
                f"missing {name}; copy .env.example to .env and set {name}"
            )
        return value


def load_dotenv(path: Path = ROOT / ".env") -> None:
    """Load the small, predictable subset of dotenv syntax the studio needs.

    Existing environment variables win so a caller can intentionally supply a
    temporary credential without changing the author's local .env file.
    """
    if not path.is_file():
        return
    try:
        lines = path.read_text(encoding="utf-8").splitlines()
    except OSError as error:
        raise StudioError(f"cannot read .env: {error}") from error
    for number, raw in enumerate(lines, start=1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("export "):
            line = line[7:].lstrip()
        name, separator, value = line.partition("=")
        name = name.strip()
        if not separator or not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", name):
            raise StudioError(f"invalid .env assignment on line {number}")
        value = value.strip()
        if len(value) >= 2 and value[:1] == value[-1:] and value[:1] in {"'", '"'}:
            value = value[1:-1]
        os.environ.setdefault(name, value)


def studio_toml_path() -> Path:
    """The active registry file.

    ALICE_STUDIO_TOML lets the test suite (or any harness) point at an
    alternate registry — e.g. Studio.toml.example — so config loading and
    adapter fingerprinting never require the author's private Studio.toml.
    """
    override = os.environ.get("ALICE_STUDIO_TOML", "").strip()
    return Path(override) if override else ROOT / "Studio.toml"


def load_studio() -> Studio:
    load_dotenv()
    path = studio_toml_path()
    try:
        with path.open("rb") as handle:
            data = tomllib.load(handle)
    except (OSError, tomllib.TOMLDecodeError) as error:
        raise StudioError(f"invalid Studio.toml: {error}") from error
    required = {"provider", "models", "roles", "runtime"}
    missing = required - data.keys()
    if missing:
        raise StudioError("Studio.toml missing sections: " + ", ".join(sorted(missing)))
    studio = Studio(data)
    for name in CAST_FILES:
        studio.role(name)
    if not 0 < float(studio.runtime["automatic_length_exception_ratio"]) <= 1:
        raise StudioError("automatic_length_exception_ratio must be between 0 and 1")
    return studio


def _source_files() -> list[Path]:
    files = [studio_toml_path(), ROOT / "Craft Rules.md", *(
        ROOT / value for value in CAST_FILES.values()
    )]
    files.extend(sorted(ROOT.glob("Voice - *.md")))
    return files


def source_fingerprint() -> str:
    digest = hashlib.sha256()
    for path in _source_files():
        if not path.is_file():
            raise StudioError(f"missing editable studio source: {path.name}")
        digest.update(path.name.encode("utf-8"))
        digest.update(path.read_bytes())
    return digest.hexdigest()


def _split_frontmatter(text: str) -> tuple[str, str]:
    if not text.startswith("---\n"):
        return "", text
    closing = text.find("\n---\n", 4)
    if closing < 0:
        raise StudioError("persona source has an unclosed frontmatter block")
    return text[4:closing], text[closing + 5 :]


def _agent_adapter(source: Path, role: RoleRuntime) -> str:
    frontmatter, body = _split_frontmatter(source.read_text(encoding="utf-8"))
    retained = [
        line for line in frontmatter.splitlines()
        if not line.startswith(("model:", "temperature:"))
    ]
    header = "\n".join(
        [*retained, f"model: omlx/{role.model_id}", f"temperature: {role.temperature}"]
    ).strip()
    return f"---\n{header}\n---\n{body.lstrip()}"


def _voice_id(path: Path) -> str:
    frontmatter, _ = _split_frontmatter(path.read_text(encoding="utf-8"))
    for line in frontmatter.splitlines():
        if line.startswith("name:"):
            name = line.partition(":")[2].strip()
            if name.startswith("voice-"):
                return name
    raise StudioError(f"voice source has no voice-* name: {path.name}")


def _opencode_model_limits(
    studio: Studio, model_alias: str, fallback: dict[str, int]
) -> dict[str, int]:
    """Derive safe shell limits from the roles routed to one model.

    Studio.toml role budgets are the source of truth. Keeping the generated
    OpenCode context and output limits tied to them prevents a shell-only model
    setting from silently allocating a larger prefill/KV cache than the
    controller is configured to use.
    """
    routed = [
        role for role in studio.roles.values()
        if role.get("model") == model_alias
    ]
    # An installed model may be retained for occasional manual selection even
    # when no controller role presently uses it. Give it the conservative
    # director profile instead of failing adapter compilation or reviving a
    # large, stale shell-only context setting.
    if not routed:
        return fallback
    output = max(int(role["max_output"]) for role in routed)
    context = max(
        int(role["input_budget"]) + int(role["max_output"])
        for role in routed
    )
    return {"context": context, "output": output}


def compile_adapters() -> str:
    """Render hidden OpenCode adapters. Root sources always win."""
    studio = load_studio()
    fingerprint = source_fingerprint()
    agents = OPENCODE / "agents"
    skills = OPENCODE / "skills"
    agents.mkdir(parents=True, exist_ok=True)
    skills.mkdir(parents=True, exist_ok=True)
    # This directory is generated, not a second source of truth. Remove old
    # helper or persona adapters before rendering the current root cast.
    for existing in agents.glob("*.md"):
        existing.unlink()
    for name, filename in CAST_FILES.items():
        (agents / f"{name}.md").write_text(
            _agent_adapter(ROOT / filename, studio.role(name)), encoding="utf-8"
        )
    # `extract-voice` is an implementation skill. Every `voice-*` directory is
    # a generated copy of a root voice pack and must disappear with its source.
    for existing in skills.glob("voice-*"):
        if existing.is_dir():
            shutil.rmtree(existing)
    for source in ROOT.glob("Voice - *.md"):
        name = _voice_id(source)
        destination = skills / name / "SKILL.md"
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, destination)
    director = studio.role("alice")
    director_limits = studio.opencode_director_limits()
    models = {
        value["id"]: {
            "name": value.get("label", value["id"]),
            "modalities": {"input": ["text", "image"], "output": ["text"]},
            "attachment": True,
            "limit": (
                director_limits
                if alias == director.model_alias
                else _opencode_model_limits(studio, alias, director_limits)
            ),
        }
        for alias, value in studio.models.items()
    }
    config = {
        "$schema": "https://opencode.ai/config.json",
        "default_agent": "alice",
        "model": f"omlx/{director.model_id}",
        "small_model": f"omlx/{director.model_id}",
        "instructions": ["AGENTS.md"],
        "provider": {
            studio.provider["name"]: {
                "npm": "@ai-sdk/openai-compatible",
                "name": "oMLX",
                "options": {
                    "baseURL": studio.provider["base_url"],
                    "apiKey": f"{{env:{studio.provider['api_key_env']}}}",
                },
                "models": models,
            }
        },
        "permission": {
            "external_directory": "deny", "skill": "deny", "webfetch": "deny", "websearch": "deny"
        },
        "compaction": {"auto": studio.opencode_compaction()},
    }
    (OPENCODE / "opencode.json").write_text(
        json.dumps(config, indent=2) + "\n", encoding="utf-8"
    )
    RUNTIME.mkdir(exist_ok=True)
    MANIFEST.write_text(
        json.dumps({"version": 1, "fingerprint": fingerprint}, indent=2) + "\n",
        encoding="utf-8",
    )
    return fingerprint


def adapters_are_fresh() -> bool:
    try:
        recorded = json.loads(MANIFEST.read_text(encoding="utf-8"))["fingerprint"]
        return recorded == source_fingerprint()
    except (OSError, ValueError, KeyError, StudioError):
        return False
