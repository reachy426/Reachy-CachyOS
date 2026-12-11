use reachy_core::store::{ImportKind, Store, store_path};
use std::{fs, process::Command};
use tempfile::tempdir;

const FIRST: &str = r#"{"ts":"2025-01-01T00:00:01+00:00","turn":1,"engine":"fake","user":"你好","reply":"合成测试","status":"complete"}"#;
const EMPTY: &str = r#"{"ts":"2025-01-01T00:00:02+00:00","turn":2,"engine":"fake","user":"hello","reply":"","status":"complete"}"#;
const PARTIAL: &str = r#"{"ts":"2025-01-01T00:00:03+00:00","turn":3,"engine":"fake","user":"测试","reply":"已消费。","status":"interrupted"}"#;

#[test]
fn import_reopen_backup_dedup_and_batch_rollback() {
    let root = tempdir().unwrap();
    let input = root.path().join("source.jsonl");
    let bytes = format!("{FIRST}\n{FIRST}\n{{bad\n{EMPTY}\n{PARTIAL}\n{FIRST}");
    fs::write(&input, &bytes).unwrap();
    let db = root.path().join("db");
    let mut store = Store::open(&db).unwrap();
    let first = store.import(ImportKind::Dialogue, &input).unwrap();
    assert_eq!(
        (
            first.inserted,
            first.duplicate,
            first.corrupt,
            first.empty_replies,
            first.interrupted
        ),
        (3, 1, 2, 1, 1)
    );
    assert_eq!(first.corrupt_lines_first_64, [3, 6]);
    drop(store);
    let mut store = Store::open(&db).unwrap();
    assert!(
        store
            .import(ImportKind::Dialogue, &input)
            .unwrap()
            .already_imported
    );
    assert_eq!(
        store
            .import_bytes(ImportKind::Dialogue, format!("{FIRST}\n").as_bytes())
            .unwrap()
            .duplicate,
        1
    );
    assert_eq!(store.turn_count().unwrap(), 3);
    let back = root.path().join("backup");
    let backup = store_path(&back);
    Store::open(&back).unwrap();
    fs::remove_file(&backup).unwrap();
    store.backup(&backup).unwrap();
    assert!(store.backup(&backup).is_err());
    assert_eq!(Store::open(&back).unwrap().turn_count().unwrap(), 3);
    assert!(store.rollback(&first.batch).unwrap());
    assert_eq!(store.turn_count().unwrap(), 0);
    assert_eq!(fs::read_to_string(&input).unwrap(), bytes);
    assert_eq!(
        store.import(ImportKind::Dialogue, &input).unwrap().inserted,
        3
    );
}

#[test]
fn profile_versions_rollback_and_env_is_allowlisted_data_only() {
    let mut store = Store::memory().unwrap();
    store
        .import_bytes(
            ImportKind::Profile,
            "{\"profile\":\"合成画像 A\"}".as_bytes(),
        )
        .unwrap();
    let next = store
        .import_bytes(ImportKind::Profile, b"{\"profile\":\"synthetic B\"}")
        .unwrap();
    assert_eq!(store.profile().unwrap().as_deref(), Some("synthetic B"));
    store.rollback(&next.batch).unwrap();
    assert_eq!(store.profile().unwrap().as_deref(), Some("合成画像 A"));
    let env = b"OPENAI_API_KEY=not-a-real-key\nVLM_API_KEY=test-only\nTTS_REF_AUDIO=/tmp/should-not-read.wav\nREACHY_OUTPUT_VOLUME='45' # comment\nREACHY_OUTPUT_VOLUME=99\nMIXER_HZ=900\nREACHY_CAMERA_ENABLED=$(something)\n";
    let report = store.import_bytes(ImportKind::Env, env).unwrap();
    assert_eq!((report.inserted, report.corrupt, report.skipped), (1, 2, 4));
    assert_eq!(
        store.setting("REACHY_OUTPUT_VOLUME").unwrap().as_deref(),
        Some("45")
    );
    assert!(store.setting("OPENAI_API_KEY").unwrap().is_none());
    assert!(store.setting("TTS_REF_AUDIO").unwrap().is_none());
    let changed_key =
        String::from_utf8_lossy(env).replace("not-a-real-key", "dummy-different-value");
    assert_eq!(
        store
            .import_bytes(ImportKind::Env, changed_key.as_bytes())
            .unwrap()
            .sha256,
        report.sha256
    );
}

#[cfg(unix)]
#[test]
fn rejects_shared_destinations_and_existing_backup_links() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let root = tempdir().unwrap();
    let shared = root.path().join("shared");
    fs::create_dir(&shared).unwrap();
    fs::set_permissions(&shared, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(Store::open(&shared).is_err());
    assert!(!store_path(&shared).exists());
    let path = root.path().join("store");
    let store = Store::open(&path).unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(store_path(&path))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let source = root.path().join("original");
    fs::write(&source, b"keep").unwrap();
    let link = path.join("backup.sqlite3");
    symlink(&source, &link).unwrap();
    assert!(store.backup(&link).is_err());
    assert_eq!(fs::read(&source).unwrap(), b"keep");
}

#[test]
fn crash_leaves_no_half_import() {
    const CHILD: &str = "REACHY_PHASE1_CRASH_DB";
    if let Some(path) = std::env::var_os(CHILD) {
        let c = rusqlite::Connection::open(path).unwrap();
        c.execute_batch("BEGIN IMMEDIATE;
            INSERT INTO imports VALUES ('crash','dialogue','0000000000000000000000000000000000000000000000000000000000000000');
            INSERT INTO turns(id,timestamp,user_raw,heard_reply,outcome,route,batch) VALUES ('crash','t','test','','empty','fake','crash');").unwrap();
        std::process::exit(37); // bypass Drop; recovery uses the actual rollback journal
    }
    let root = tempdir().unwrap();
    let db = root.path().join("db");
    drop(Store::open(&db).unwrap());
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "crash_leaves_no_half_import"])
        .env(CHILD, store_path(&db))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(37));
    let mut store = Store::open(&db).unwrap();
    assert_eq!(store.turn_count().unwrap(), 0);
    assert!(!store.rollback("crash").unwrap());
}
