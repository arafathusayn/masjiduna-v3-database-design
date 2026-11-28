//! The migration flow, written once against the ports. Every check must pass, or nothing of the
//! file is applied:
//!
//! 1. Ask the verified `plan_exec` which files are pending, from the files and the ledger.
//! 2. For each pending file: the adapter's text check (for SQLite, the allow-list); the schema
//!    after a dry run on an empty copy, judged by the verified gate; then the real run, in which
//!    the adapter records the ledger row and the verified gate judges the schema again before
//!    the adapter commits.
//!
//! There is no option, flag or environment variable that skips a check.
use crate::ids::MigrationVersion;
use masjiduna_core::additive::{admitted_exec, has_extension_exec, Rule, Table};
use masjiduna_core::ledger::{plan_exec, Checksum, Entry};

#[derive(Debug)]
pub struct Refusal(pub String);

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn refuse<T>(s: impl Into<String>) -> Result<T, Refusal> {
    Err(Refusal(s.into()))
}

/// One migration file. The adapter computes `sha256` from the exact bytes of `text`.
#[derive(Clone, Debug)]
pub struct MigrationFile {
    pub version: MigrationVersion,
    pub name: String,
    pub text: String,
    pub sha256: [u8; 32],
}

impl MigrationFile {
    pub fn hex(&self) -> String {
        self.sha256.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn checksum(&self) -> Checksum {
        words(&self.sha256)
    }

    pub fn label(&self) -> String {
        format!("{:04}_{}", self.version.0, self.name)
    }
}

pub fn words(b: &[u8; 32]) -> Checksum {
    let w = |i: usize| u64::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3], b[i + 4], b[i + 5], b[i + 6], b[i + 7]]);
    Checksum { w0: w(0), w1: w(8), w2: w(16), w3: w(24) }
}

/// A schema as the verified gate sees it, with the name of each table.
pub struct Schema {
    pub tables: Vec<Table>,
    pub names: Vec<String>,
}

/// The schema catalogue port.
pub trait SchemaCatalogue {
    /// The durable tables of the live database.
    fn schema(&mut self) -> Result<Schema, String>;
}

/// The migration ledger port.
pub trait MigrationLedger {
    /// The applied migrations, in version order. No ledger means nothing was applied.
    fn applied(&mut self) -> Result<Vec<Entry>, String>;
}

/// What the flow needs from an engine to apply a file.
pub trait MigrationEngine: SchemaCatalogue + MigrationLedger {
    /// The adapter's own check of the file's text. A refusal names the rule.
    fn check_text(&self, file: &MigrationFile) -> Result<(), String>;
    /// The schema after running the file on an empty copy of the current schema. Changes nothing.
    fn dry_run(&mut self, file: &MigrationFile) -> Result<Schema, String>;
    /// Runs the file and records its ledger row in one transaction that holds the write lock.
    /// Before it commits, `check` gets the schema as it was when the transaction began and as it
    /// is now; the transaction commits only when `check` returns Ok, and rolls back otherwise.
    fn apply(&mut self, file: &MigrationFile, check: &mut dyn FnMut(&Schema, &Schema) -> Result<(), Refusal>) -> Result<(), Refusal>;
}

/// Asks the verified `plan_exec` which files are pending.
pub fn plan(files: &[MigrationFile], applied: &[Entry]) -> Result<usize, Refusal> {
    let f: Vec<Entry> = files.iter().map(|m| Entry { version: m.version.0, sum: m.checksum() }).collect();
    let a: Vec<Entry> = applied.to_vec();
    match plan_exec(&f, &a) {
        Some(k) => Ok(k),
        None => refuse(
            "the migration files and the ledger disagree: the files must be numbered 1, 2, 3, ... with no gap, \
             and every ledger row must match its file's version and SHA-256",
        ),
    }
}

fn clone_table(t: &Table) -> Table {
    Table {
        name: t.name,
        cols: t.cols.clone(),
        rules: t.rules.iter().map(|r| Rule { name: r.name, def: r.def, members: r.members.clone() }).collect(),
        strict: t.strict,
    }
}

/// The verified gate, with the name of the first old table that it does not find extended.
pub fn gate(old: &Schema, new: &Schema) -> Result<(), Refusal> {
    let o: Vec<Table> = old.tables.iter().map(clone_table).collect();
    let n: Vec<Table> = new.tables.iter().map(clone_table).collect();
    if admitted_exec(&o, &n) {
        return Ok(());
    }
    for (i, t) in o.iter().enumerate() {
        if !has_extension_exec(t, &n) {
            return refuse(format!(
                "the verified gate refused the change: table {} is dropped, renamed, or has a column or rule \
                 that was removed, changed, narrowed or added",
                old.names.get(i).map(|s| s.as_str()).unwrap_or("?")
            ));
        }
    }
    refuse("the verified gate refused the change: a table is not STRICT")
}

/// Applies the pending files, in order. Returns the versions applied.
pub fn migrate<E: MigrationEngine>(engine: &mut E, files: &[MigrationFile]) -> Result<Vec<MigrationVersion>, Refusal> {
    let applied = engine.applied().map_err(Refusal)?;
    let k = plan(files, &applied)?;
    let mut done = Vec::new();
    for file in &files[k..] {
        let label = file.label();
        engine.check_text(file).map_err(|e| Refusal(format!("{label}: refused by the allow-list: {e}")))?;
        let before = engine.schema().map_err(Refusal)?;
        let after = engine.dry_run(file).map_err(|e| Refusal(format!("{label}: {e}")))?;
        gate(&before, &after).map_err(|e| Refusal(format!("{label}: {e}")))?;
        engine.apply(file, &mut |old, new| gate(old, new).map_err(|e| Refusal(format!("{label}: {e}"))))?;
        done.push(file.version);
    }
    Ok(done)
}
