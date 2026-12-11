use super::{Store, StoreError};
use rusqlite::{TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::Read,
    path::Path,
    str::FromStr,
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const CAP: usize = 16 * 1024 * 1024;
const ROW_CAP: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportKind {
    Dialogue,
    Profile,
    Env,
}
impl FromStr for ImportKind {
    type Err = StoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "dialogue" => Ok(Self::Dialogue),
            "profile" => Ok(Self::Profile),
            "env" => Ok(Self::Env),
            _ => Err(StoreError::Invalid),
        }
    }
}
impl ImportKind {
    fn name(self) -> &'static str {
        match self {
            Self::Dialogue => "dialogue",
            Self::Profile => "profile",
            Self::Env => "env",
        }
    }
}

#[derive(Default, Serialize)]
pub struct ImportReport {
    pub batch: String,
    pub sha256: String,
    pub hash_basis: &'static str,
    pub inserted: usize,
    pub duplicate: usize,
    pub corrupt: usize,
    pub corrupt_lines_first_64: Vec<usize>,
    pub empty_replies: usize,
    pub interrupted: usize,
    pub skipped: usize,
    pub already_imported: bool,
}
impl ImportReport {
    fn corrupt(&mut self, at: usize) {
        self.corrupt += 1;
        if self.corrupt_lines_first_64.len() < 64 {
            self.corrupt_lines_first_64.push(at);
        }
    }
}

#[derive(Deserialize, Serialize)]
struct LegacyTurn {
    ts: String,
    turn: u64,
    engine: String,
    user: String,
    reply: String,
    status: String,
}
#[derive(Deserialize)]
struct LegacyProfile {
    profile: String,
}

impl Store {
    pub fn import(&mut self, kind: ImportKind, path: &Path) -> Result<ImportReport, StoreError> {
        if !path.symlink_metadata()?.is_file() {
            return Err(StoreError::Invalid);
        }
        let mut bytes = Vec::new();
        File::open(path)?
            .take((CAP + 1) as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() > CAP {
            return Err(StoreError::Invalid);
        }
        self.import_bytes(kind, &bytes)
    }
    pub fn import_bytes(
        &mut self,
        kind: ImportKind,
        bytes: &[u8],
    ) -> Result<ImportReport, StoreError> {
        if bytes.len() > CAP {
            return Err(StoreError::Invalid);
        }
        let mut report = ImportReport::default();
        let mut values = BTreeMap::new();
        match kind {
            ImportKind::Dialogue => {}
            ImportKind::Profile => {
                let p: LegacyProfile =
                    serde_json::from_slice(bytes).map_err(|_| StoreError::Invalid)?;
                if p.profile.chars().count() > 600 || p.profile.contains('\0') {
                    return Err(StoreError::Invalid);
                }
                values.insert("profile".to_owned(), p.profile);
            }
            ImportKind::Env => values = env_values(bytes, &mut report)?,
        }
        report.hash_basis = if kind == ImportKind::Env {
            "allowlisted typed settings only"
        } else {
            "source bytes"
        };
        report.sha256 = if kind == ImportKind::Env {
            hash(&serde_json::to_vec(&values).expect("string map"))
        } else {
            hash(bytes)
        };
        report.batch = format!("{}:{}", kind.name(), report.sha256);
        if kind == ImportKind::Env && values.is_empty() {
            return Ok(report);
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let rows = tx.execute(
            "INSERT INTO imports VALUES (?1,?2,?3) ON CONFLICT(id) DO NOTHING",
            params![report.batch, kind.name(), report.sha256],
        )?;
        if rows == 0 {
            report.already_imported = true;
            return Ok(report);
        }
        if kind == ImportKind::Dialogue {
            let mut insert = tx.prepare(
                "INSERT INTO turns(id,timestamp,user_raw,heard_reply,outcome,route,batch)
                VALUES (?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(id) DO NOTHING",
            )?;
            for (i, line) in bytes.split_inclusive(|b| *b == b'\n').enumerate() {
                if line.iter().all(u8::is_ascii_whitespace) {
                    continue;
                }
                let row = (line.len() <= ROW_CAP && line.ends_with(b"\n"))
                    .then(|| serde_json::from_slice::<LegacyTurn>(line).ok())
                    .flatten();
                let Some(mut row) = row.filter(valid_turn) else {
                    report.corrupt(i + 1);
                    continue;
                };
                let time =
                    OffsetDateTime::parse(&row.ts, &Rfc3339).map_err(|_| StoreError::Invalid)?;
                row.ts = time
                    .to_offset(time::UtcOffset::UTC)
                    .format(&Rfc3339)
                    .map_err(|_| StoreError::Invalid)?;
                let interrupted = row.status == "interrupted";
                let empty = row.reply.trim().is_empty();
                report.interrupted += usize::from(interrupted);
                report.empty_replies += usize::from(empty);
                let outcome = if interrupted {
                    "partial"
                } else if empty {
                    "empty"
                } else {
                    "complete"
                };
                let id = hash(&serde_json::to_vec(&row).expect("valid turn"));
                let n = insert.execute(params![
                    id,
                    row.ts,
                    row.user,
                    row.reply,
                    outcome,
                    row.engine,
                    report.batch
                ])?;
                report.inserted += n;
                report.duplicate += 1 - n;
            }
        } else {
            for (key, value) in values {
                report.inserted += tx.execute(
                    "INSERT INTO memory (key,value,batch) VALUES (?1,?2,?3)",
                    params![key, value, report.batch],
                )?;
            }
        }
        tx.commit()?;
        Ok(report)
    }
}

fn valid_turn(row: &LegacyTurn) -> bool {
    matches!(row.status.as_str(), "complete" | "interrupted")
        && !row.user.trim().is_empty()
        && !row.engine.trim().is_empty()
        && row.engine.len() <= 256
        && !row.user.contains('\0')
        && !row.reply.contains('\0')
        && OffsetDateTime::parse(&row.ts, &Rfc3339).is_ok()
}
fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

#[derive(Deserialize)]
struct Catalog {
    items: Vec<Setting>,
}
#[derive(Deserialize)]
struct Setting {
    env: String,
    #[serde(rename = "type")]
    kind: String,
    importable: bool,
    secret: bool,
    min: Option<f64>,
    max: Option<f64>,
    #[serde(default)]
    choices: Vec<String>,
}

fn env_values(
    bytes: &[u8],
    report: &mut ImportReport,
) -> Result<BTreeMap<String, String>, StoreError> {
    let catalog: Catalog =
        serde_json::from_str(include_str!("../../../../assets/v1/settings.json"))
            .expect("frozen catalog");
    let mut seen = HashSet::new();
    let mut values = BTreeMap::new();
    for (i, line) in std::str::from_utf8(bytes)
        .map_err(|_| StoreError::Invalid)?
        .lines()
        .enumerate()
    {
        let line = line.trim();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let Some((key, raw)) = line.split_once('=') else {
            report.corrupt(i + 1);
            continue;
        };
        let key = key.trim();
        let Some(spec) = catalog
            .items
            .iter()
            .find(|p| p.env == key && p.importable && !p.secret)
        else {
            report.skipped += 1;
            continue;
        };
        if !seen.insert(key) {
            report.skipped += 1;
            continue;
        } // legacy uses the first occurrence
        if let Some(value) = literal(raw.trim()).and_then(|s| spec.normalize(s)) {
            values.insert(format!("env:{key}"), value);
        } else {
            report.corrupt(i + 1);
        }
    }
    Ok(values)
}

fn literal(raw: &str) -> Option<&str> {
    if let Some(q @ ('\'' | '"')) = raw.chars().next() {
        let (value, tail) = raw[1..].split_once(q)?;
        (tail.trim().is_empty() || tail.trim_start().starts_with('#')).then_some(value)
    } else {
        let end = raw
            .match_indices('#')
            .find(|(i, _)| *i > 0 && raw.as_bytes()[i - 1].is_ascii_whitespace())
            .map_or(raw.len(), |(i, _)| i);
        Some(raw[..end].trim_end())
    }
}
impl Setting {
    fn normalize(&self, raw: &str) -> Option<String> {
        if raw.len() > 128 {
            return None;
        }
        match self.kind.as_str() {
            "bool" => match raw.to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" | "on" => Some("true".to_owned()),
                "0" | "false" | "no" | "off" => Some("false".to_owned()),
                _ => None,
            },
            "choice" => self.choices.iter().find(|v| v.as_str() == raw).cloned(),
            "int" | "float" => {
                let n: f64 = raw.parse().ok()?;
                if !n.is_finite()
                    || (self.kind == "int" && n.fract() != 0.0)
                    || self.min.is_some_and(|min| n < min)
                    || self.max.is_some_and(|max| n > max)
                {
                    return None;
                }
                Some(n.to_string())
            }
            _ => None,
        }
    }
}
