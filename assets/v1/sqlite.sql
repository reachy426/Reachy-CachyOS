PRAGMA application_id = 0x52434859;
CREATE TABLE imports (
    id TEXT PRIMARY KEY NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('dialogue','profile','env')),
    sha256 TEXT NOT NULL CHECK (length(sha256)=64)
) STRICT;
CREATE TABLE turns (
    id TEXT PRIMARY KEY NOT NULL,
    timestamp TEXT NOT NULL,
    user_raw TEXT NOT NULL,
    user_fix TEXT,
    heard_reply TEXT NOT NULL,
    outcome TEXT NOT NULL CHECK (outcome IN ('complete','partial','empty')),
    route TEXT NOT NULL,
    batch TEXT REFERENCES imports(id) ON DELETE CASCADE
) STRICT;
CREATE TABLE memory (
    key TEXT NOT NULL,
    revision INTEGER PRIMARY KEY,
    value TEXT NOT NULL,
    batch TEXT NOT NULL REFERENCES imports(id) ON DELETE CASCADE
) STRICT;
CREATE INDEX memory_versions ON memory(key, revision DESC);
PRAGMA user_version = 1;
