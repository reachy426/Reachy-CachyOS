# /// script
# requires-python = ">=3.12"
# dependencies = ["jsonschema==4.25.1"]
# ///
"""Validate the frozen JSON Schema assets and the compatibility probes."""

import hashlib
import json
import re
from pathlib import Path

from jsonschema import Draft202012Validator, FormatChecker  # ty: ignore[import-not-found]
from jsonschema.exceptions import ValidationError  # ty: ignore[import-not-found]

if not __debug__:
    raise SystemExit("Contract checks require assertions; unset PYTHONOPTIMIZE and remove -O")

ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT / "contracts/v1"
ASSETS = ROOT / "assets/v1"


def read(path):
    return json.loads(path.read_bytes())


def validators(kind):
    schema = read(BASE / f"{kind}.schema.json")
    Draft202012Validator.check_schema(schema)
    return lambda name: Draft202012Validator(
        {**schema, "$ref": f"#/$defs/{name}"}, format_checker=FormatChecker()
    )


gateway = validators("gateway")
fixtures = read(BASE / "gateway-fixtures.json")
for key, obj in fixtures.items():
    if key == "tts_frames":
        for frame in obj:
            gateway("tts_frame").validate(frame)
    else:
        gateway(key).validate(obj)
try:
    gateway("reply").validate({**fixtures["reply"], "unknown": True})
except ValidationError:
    pass
else:
    raise AssertionError("reply must not accept unknown fields")

legacy = validators("legacy")
fixtures = read(BASE / "legacy-fixtures.json")
for key, kind in [("snapshot", "snapshot"), ("gap", "gap"), ("replay", "event")]:
    legacy(kind).validate(fixtures[key])
for command in fixtures["commands"].values():
    legacy("accepted" if command["status"] == 200 else "error").validate(command["body"])
assert fixtures["expired_websocket_close"] == 4401
assert fixtures["gap"]["data"]["oldest"] == fixtures["replay"]["seq"]
assert fixtures["replay"]["replay"] is True

commit = (ASSETS / "MAC_COMMIT").read_text(encoding="ascii").strip()
assert re.fullmatch(r"[0-9a-f]{40}", commit)
settings = read(ASSETS / "settings.json")
glyphs = read(ASSETS / "glyphs.json")
for obj in (fixtures, settings, glyphs, read(ASSETS / "preferences.json"), read(ASSETS / "sources.json")):
    assert obj["mac_commit"] == commit, "mixed Mac revisions in v1 assets"
assert len({g["id"] for g in glyphs["glyphs"]}) == len(glyphs["glyphs"]) == 80

rows = {row["env"]: row for row in settings["items"]}
assert len(rows) == len(settings["items"]) == 130
assert "gemma" in rows["LLM_MODE"]["choices"] and rows["LLM_MODE"]["migration"] == "只兼容"
assert "留空仅用声纹" in rows["TTS_REF_TEXT"]["label"] and rows["TTS_REF_TEXT"]["migration"] == "不开放"
assert sum(row["importable"] for row in rows.values()) == 47
for row in rows.values():
    assert row["migration"] in ("原样", "平台替代", "只兼容", "不开放")
    assert not {"value", "file_value"} & row.keys()
    if row["importable"]:
        assert row["migration"] == "原样" and row["type"] in ("bool", "int", "float", "choice")
    else:
        assert "clean_baseline" not in row
    if row["secret"]:
        assert row["migration"] == "不开放" and not row["importable"]

files = [ASSETS / "MAC_COMMIT", ASSETS / "sqlite.sql", *ASSETS.glob("*.json"), *BASE.glob("*.json")]
actual = {f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.relative_to(ROOT).as_posix()}" for p in files}
expected = set((ASSETS / "SHA256SUMS").read_text(encoding="ascii").splitlines())
assert actual == expected, f"SHA256SUMS mismatch: {actual ^ expected}"
print(f"OK: Mac {commit[:7]}, gateway/bridge schema, fixtures, 130 settings, 80 glyphs, SHA256SUMS")
