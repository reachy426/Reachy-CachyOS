use reachy_core::store::{Store, StoreError};
use std::{path::Path, process::ExitCode};

const USAGE: &str = "reachy-store preview <dialogue|profile|env> <source>\n\
reachy-store import <private-dir> <dialogue|profile|env> <source>\n\
reachy-store backup <private-dir> <new-file-in-private-dir>\n\
reachy-store rollback <private-dir> <batch-id>";

fn run(args: &[String]) -> Result<(), StoreError> {
    match args {
        [action, kind, source] if action == "preview" => {
            let report = Store::memory()?.import(kind.parse()?, Path::new(source))?;
            println!("{}", serde_json::to_string_pretty(&report).expect("report"));
        }
        [action, directory, kind, source] if action == "import" => {
            let report =
                Store::open(Path::new(directory))?.import(kind.parse()?, Path::new(source))?;
            println!("{}", serde_json::to_string_pretty(&report).expect("report"));
        }
        [action, directory, target] if action == "backup" => {
            Store::open(Path::new(directory))?.backup(Path::new(target))?
        }
        [action, directory, batch] if action == "rollback" => {
            if !Store::open(Path::new(directory))?.rollback(batch)? {
                return Err(StoreError::Invalid);
            }
        }
        _ => {
            eprintln!("{USAGE}");
            return Err(StoreError::Invalid);
        }
    }
    Ok(())
}
fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
