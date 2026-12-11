# /// script
# requires-python = ">=3.12"
# dependencies = ["jsonschema==4.25.1"]
# ///
"""Validate the frozen JSON Schema assets and the compatibility probes."""

import json
from pathlib import Path

from jsonschema import Draft202012Validator, FormatChecker  # ty: ignore[import-not-found]
from jsonschema.exceptions import ValidationError  # ty: ignore[import-not-found]

ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT / "contracts/v1"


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

settings = read(ROOT / "assets/v1/settings.json")
assert len({row["env"] for row in settings["items"]}) == len(settings["items"]) == 130
for row in settings["items"]:
    assert row["migration"] in ("原样", "平台替代", "只兼容", "不开放")
    assert not {"value", "file_value"} & row.keys()
    if row["secret"]:
        assert row["migration"] == "不开放" and not row["importable"]
        assert "clean_baseline" not in row
print("OK: gateway/bridge schema, frozen fixtures, 130 settings")
