"""Export a sanitized bridge projection. Run with env -i in the pinned git archive."""

import hashlib
import json
import os
import re
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BASELINE = (ROOT / "assets/v1/MAC_COMMIT").read_text(encoding="ascii").strip()
MAC = Path.cwd()
SOURCE = Path("app-macos/Sources/ReachyConsole")
FIXTURES = Path("app-macos/Tests/ReachyConsoleTests/Fixtures")

# ruff: noqa: SIM905
# Everything not independently portable is metadata-only. No defaults read from a user .env.
PLATFORM = set("""
REACHY_CAMERA_DEVICE REACHY_MIC_DEVICE REACHY_MIC_AEC REACHY_OUTPUT_DEVICE
REACHY_MEDIA_BACKEND AUDIO_DEVICE_KEYWORD AUDIO_DEVICE_INDEX CAMERA_KEYWORDS CAMERA_INDEX
REACHY_FX_PARAMS STT_ENGINE STT_SENSEVOICE_DIR VAD_MODEL MUSIC_META_SOURCE MUSIC_AUDIO_SOURCE
MUSIC_AUDIO_DEVICE SPOTIFY_TOKEN_PATH DIALOGUE_LOG DIALOGUE_MD
""".split())
COMPAT = set("""
TTS_BACKEND TTS_FALLBACK_TIMEOUT FISH_AUDIO_VOICE_ID SEED_TTS_VOICE_ID DEEPSEEK_TTS_VOICE
REACHY_VOICE_BACKEND QWEN_LIVE_PROVIDER QWEN_LIVE_REGION QWEN_LIVE_WORKSPACE_ID QWEN_LIVE_VOICE
QWEN_LIVE_INSTRUCTIONS QWEN_LIVE_MAX_SESSION_MINUTES TTS_MODEL_SIZE TTS_MODEL_DIR TTS_VOICE_MODE
TTS_SPEAKER TTS_MIXED_LANGUAGE TTS_ZH_TEMPERATURE TTS_EN_TEMPERATURE TTS_TOP_P TTS_REPETITION_PENALTY
MLX_AUDIO_VENV_PY STT_MLX_MODEL STT_INITIAL_PROMPT STT_RECHECK LLM_MODE LLM_PROVIDER
OPENAI_CHAT_ENABLED OPENAI_CHAT_MODEL LLM_BASE_URL LLM_MODEL DEEPSEEK_MODEL LOCAL_LLM_BASE_URL
LOCAL_LLM_MODEL CLOUD_FIRST_TOKEN_TIMEOUT CLOUD_STALL_TIMEOUT CLOUD_RETRY_AFTER CLOUD_RECOVER_AFTER
CLOUD_TRANSIENT_BACKOFF CLOUD_TRANSIENT_MAX
""".split())
CLOSED = set("""
REACHY_SPEAKER_ALLOWLIST REACHY_SPEAKER_ALLOWLIST_SCOPE TTS_REF_AUDIO TTS_REF_TEXT
REACHY_AGENT_ENABLED WEB_SEARCH_ENABLED WEB_SEARCH_TIMEOUT DRUM_DEBUG_UI DRUM_DEBUG_PORT
VLM_ENABLED VLM_BASE_URL VLM_MODEL VLM_TIMEOUT
""".split())


def dump(destination: Path, obj: dict) -> None:
    destination.parent.mkdir(exist_ok=True, parents=True)
    destination.write_text(json.dumps(obj, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def freeze_catalog(client, headers, output: Path) -> None:
    catalog = client.get("/api/catalog/settings", headers=headers).raise_for_status().json()
    items = catalog["items"]
    names = {row["env"] for row in items}
    assert len(names) == len(items) == 130 and (CLOSED | COMPAT | PLATFORM) <= names
    for row in items:
        name = row["env"]
        assert row.pop("file_value") is None, "catalog is not a clean baseline"
        raw = row.pop("value")
        disposition = (
            "不开放" if row["secret"] or name in CLOSED else
            "平台替代" if name in PLATFORM else "只兼容" if name in COMPAT else "原样"
        )
        row["migration"] = disposition
        safe = disposition == "原样" and row["type"] in ("bool", "int", "float", "choice")
        row["importable"] = safe
        if safe:
            if isinstance(raw, (bool, int, float)) or raw in row.get("choices", []):
                row["clean_baseline"] = raw
            else:
                assert raw == "", f"unexpected baseline for {name}"
                row["clean_baseline"] = None
    dump(output / "assets/v1/settings.json", {"version": 1, "mac_commit": BASELINE, **catalog})


def freeze_bridge(client, headers, bus, websocket_error, output: Path) -> None:
    def request(method, path, **kwargs):
        response = client.request(method, path, headers=headers, **kwargs)
        return {"status": response.status_code, "body": response.json()}

    commands = {"no_session": request("POST", "/api/actions/chat", json={"text": "你好"})}
    assert client.post("/api/session/connect", headers=headers).is_success
    assert client.post("/api/session/start", headers=headers, json={"mode": "voice"}).is_success
    deadline = time.monotonic() + 8
    while True:
        snapshot = client.get("/api/state", headers=headers).raise_for_status().json()
        if (snapshot.get("session") or {}).get("ttsReady"):
            break
        assert time.monotonic() < deadline, "fake never became ready"
        time.sleep(0.025)
    commands["mute"] = request("POST", "/api/actions/mute", json={"muted": True})
    commands["chat"] = request("POST", "/api/actions/chat", json={"text": "现在几点？"})
    commands["invalid"] = request("POST", "/api/actions/chat", json={"text": "  "})
    client.post("/api/session/stop", headers=headers).raise_for_status()
    commands["stopped"] = request("POST", "/api/actions/chat", json={"text": "你好"})
    assert [row["status"] for row in commands.values()] == [409, 200, 200, 400, 409]

    for _ in range(805):
        bus.emit("future_fixture", example=True)
    token = headers["Authorization"].removeprefix("Bearer ")
    with client.websocket_connect(f"/api/events?token={token}&since=0") as ws:
        gap, replay = ws.receive_json(), ws.receive_json()
    assert gap["data"]["oldest"] == replay["seq"] and replay["replay"] is True
    # Normalize timestamps and cursors; preserve real stream relations and event fields.
    gap = {**gap, "t": 0, "data": {**gap["data"], "oldest": 2, "latest": 801}}
    replay = {**replay, "seq": 2, "t": 0.1, "future_field": "ignore me"}
    try:
        with client.websocket_connect("/api/events?token=expired&since=0"):
            raise AssertionError("expired credential accepted")
    except websocket_error as error:
        assert error.code == 4401
    swift = json.loads((FIXTURES / "state.json").read_bytes())
    assert snapshot["session"]["mode"] == swift["session"]["mode"] == "voice"
    projected = {k: snapshot[k] for k in ("version", "stage", "offline", "fake")}
    projected.update(bridgeId="fake-fixture-v1", eventSeq=801, future_field=23)
    projected["session"] = {
        k: snapshot["session"][k] for k in ("mode", "active", "state", "muted", "ttsReady")
    }
    dump(output / "contracts/v1/legacy-fixtures.json", {
        "mac_commit": BASELINE,
        "swift_fixtures_sha256": {p.name: digest(p) for p in sorted(FIXTURES.glob("*.json"))},
        "commands": commands, "expired_websocket_close": 4401,
        "snapshot": projected, "gap": gap, "replay": replay,
    })


def freeze_glyphs(output: Path) -> None:
    catalog = SOURCE / "Model/GlyphCatalog.swift"
    prefs = SOURCE / "Model/ConsolePreferences.swift"
    text = catalog.read_text(encoding="utf-8")
    groups = text.split("var category: Category", 1)[1].split("var usesSharedPose", 1)[0]
    categories = {name: category for cases, category in re.findall(r"case ([.\w,\s]+): \.(\w+)", groups)
                  for name in re.findall(r"\.(\w+)", cases)}
    ids = dict(re.findall(r'\b(\w+) = "(\w+)"', prefs.read_text(encoding="utf-8")))
    glyphs = [{"symbol": name, "id": ids.get(name, name), "category": categories[name], "label": label}
              for name, label in re.findall(r'case \.(\w+): "([^"]+)"', text) if name in categories]
    assert len({g["id"] for g in glyphs}) == len(categories) == 80
    dump(output / "assets/v1/glyphs.json", {
        "version": 1, "mac_commit": BASELINE, "glyphs": glyphs,
        "sha256": {p.name: digest(p) for p in (catalog, prefs, SOURCE / "Model/ConsoleShortcuts.swift")},
    })


def main() -> None:
    if not __debug__:
        raise SystemExit("Freezing requires assertions; unset PYTHONOPTIMIZE and remove -O")
    if len(sys.argv) != 4 or sys.argv[2] != BASELINE:
        raise SystemExit("Expected the pinned archive revision from verify_mac.sh --freeze")
    output = Path(sys.argv[3])
    if (MAC / ".git").exists() or (MAC / ".env").exists() or MAC == ROOT:
        raise SystemExit("Run only in an isolated source archive without .env")
    if any(name.endswith("_API_KEY") for name in os.environ):
        raise SystemExit("Refusing to capture with credential-bearing environment")
    sys.path.insert(0, str(MAC))
    # Only the isolated legacy interpreter resolves these modules.
    from app.bridge import TOKEN, create_app  # ty: ignore[import-not-found]
    from fastapi import WebSocketDisconnect  # ty: ignore[import-not-found]
    from fastapi.testclient import TestClient  # ty: ignore[import-not-found]

    app = create_app(fake=True, auto_connect=False)
    headers = {"Authorization": f"Bearer {TOKEN}"}
    with TestClient(app) as client:
        if sys.argv[1] == "catalog":
            freeze_catalog(client, headers, output)
            freeze_glyphs(output)
        elif sys.argv[1] == "bridge":
            freeze_bridge(client, headers, app.state.bus, WebSocketDisconnect, output)
        else:
            raise SystemExit("Expected catalog or bridge")


if __name__ == "__main__":
    main()
