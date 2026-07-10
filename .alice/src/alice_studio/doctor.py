"""Deterministic studio preflight — no model calls, answers in plain words.

`./alice-cli doctor` prints one alice.outcome/v1 JSON with every check. The respond
layer calls `preflight()` before anything that would talk to oMLX, so a missing
config or a sleeping server costs the writer two seconds and one friendly
sentence instead of a twenty-minute dead end inside a chapter run.
"""

from __future__ import annotations

import json
import urllib.error
import urllib.request
from typing import List, Optional

from .studio import StudioError, load_studio, studio_toml_path

SETUP_SENTENCE = (
    "The studio isn't set up on this machine yet — copy \"Studio.toml.example\" "
    "to \"Studio.toml\", and \".env.example\" to \".env\" with your oMLX key "
    "inside. Then ask me again."
)
KEY_SENTENCE = (
    "The studio key is missing — copy \".env.example\" to \".env\" and put your "
    "oMLX key inside."
)
SERVER_SENTENCE = "oMLX isn't answering — open the oMLX app, then ask me again."


def _served_model_ids(studio, timeout: float = 2.0) -> set:
    url = str(studio.provider["base_url"]).rstrip("/") + "/models"
    request = urllib.request.Request(
        url, headers={"Authorization": f"Bearer {studio.api_key}"}
    )
    with urllib.request.urlopen(request, timeout=timeout) as response:
        payload = json.loads(response.read().decode("utf-8"))
    return {item.get("id") for item in payload.get("data", []) if item.get("id")}


def run_checks(deep: bool = True) -> List[dict]:
    """Ordered checks; stops at the first failure that makes later ones moot."""
    checks: List[dict] = []

    def record(name: str, ok: bool, detail: str, say: Optional[str] = None) -> bool:
        entry = {"check": name, "ok": ok, "detail": detail}
        if say:
            entry["say"] = say
        checks.append(entry)
        return ok

    path = studio_toml_path()
    if not path.is_file():
        record("config", False, f"missing {path}", SETUP_SENTENCE)
        return checks
    try:
        studio = load_studio()
    except StudioError as error:
        record(
            "config", False, str(error),
            f"The studio settings file has a problem: {error}",
        )
        return checks
    record("config", True, f"{path.name} valid")

    try:
        studio.api_key
    except StudioError as error:
        record("key", False, str(error), KEY_SENTENCE)
        return checks
    record("key", True, "oMLX key present")

    try:
        served = _served_model_ids(studio)
    except (urllib.error.URLError, OSError, ValueError) as error:
        record("server", False, str(error), SERVER_SENTENCE)
        return checks
    record("server", True, f"oMLX answering at {studio.provider['base_url']}")

    if deep:
        for alias, model in studio.models.items():
            model_id = model.get("id", "")
            if model_id in served:
                continue
            roles = sorted(
                name for name, role in studio.roles.items()
                if role.get("model") == alias
            )
            used_by = f" (used by {', '.join(roles)})" if roles else ""
            record(
                "models", False, f"{model_id} not served",
                f"The model \"{model_id}\"{used_by} isn't installed in oMLX — "
                "install it there, or route those roles to another model in "
                "Studio.toml.",
            )
        if not any(check["check"] == "models" for check in checks):
            record("models", True, "every configured model is installed")

    # Import lazily: pipeline pulls in the full controller, and the checks
    # above must work even if a future controller change grows import cost.
    from .pipeline import WORKING, _pid_is_alive

    lease = WORKING / ".omlx.lease"
    if lease.exists():
        try:
            pid = int(json.loads(lease.read_text(encoding="utf-8")).get("pid", 0))
        except (ValueError, json.JSONDecodeError, OSError):
            pid = 0
        if pid and _pid_is_alive(pid):
            record(
                "lease", False, f"controller run in progress (pid {pid})",
                "I'm already writing — another run has the studio right now. "
                "Wait for it to finish, or stop it first.",
            )
        else:
            record("lease", True, "stale lease; the next run reclaims it automatically")
    else:
        record("lease", True, "no active run")

    return checks


def outcome(deep: bool = True) -> dict:
    checks = run_checks(deep)
    problems = [check for check in checks if not check["ok"]]
    return {
        "schema": "alice.outcome/v1",
        "outcome": "blocked" if problems else "ready",
        "stage": "doctor",
        "code": "DOCTOR",
        "message": problems[0]["detail"] if problems else "studio ready",
        "checks": checks,
        "actions": [],
    }


def preflight() -> Optional[str]:
    """One writer-facing sentence when the studio can't write right now, else None.

    Skips the per-model inventory (deep=False): a missing model surfaces from
    the run itself, and the common failures — no config, no key, server down,
    busy studio — are exactly the cheap checks.
    """
    for check in run_checks(deep=False):
        if not check["ok"]:
            return str(check.get("say") or check["detail"])
    return None


def main(argv: List[str]) -> int:
    result = outcome(deep=True)
    print(json.dumps(result, ensure_ascii=False))
    return 0 if result["outcome"] == "ready" else 2
