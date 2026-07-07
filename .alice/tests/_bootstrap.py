"""Point the suite at the shareable example registry.

Imported first by every test module that touches alice_studio, so the suite is
green on a clean clone: no private Studio.toml, no .env, no oMLX key required.
Real oMLX traffic is always mocked; these values only satisfy config loading.
"""

import os
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

os.environ.setdefault("ALICE_STUDIO_TOML", str(ROOT / "Studio.toml.example"))
os.environ.setdefault("OMLX_API_KEY", "test-key")
