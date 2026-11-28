// SPDX-License-Identifier: AGPL-3.0-only
//! The SQLite side of the migration flow. The flow itself is `masjiduna_ports::migration::migrate`,
//! written once against the ports; this file implements the ports for SQLite:
//!
//! - the schema catalogue: the durable tables read from `sqlite_schema` and the pragmas;
//! - the migration ledger: `platform_schema_migration`;
//! - the engine: the allow-list, the dry run on a scratch copy of the schema, and the real run
//!   inside BEGIN IMMEDIATE with the ledger row, the verified gate again (through the flow's
//!   check) and the foreign-key check, then COMMIT. Any failure is a ROLLBACK.
use crate::allow::{self, LEDGER};
use crate::schema::{non_durable_tables, read_schema, table_names, Interner};
use crate::split::{split, Statement};
use masjiduna_core::ledger::Entry;
use masjiduna_ports::ids::MigrationVersion;
use masjiduna_ports::migration::{self, words, MigrationEngine, MigrationLedger, Schema, SchemaCatalogue};
pub use masjiduna_ports::migration::{gate, plan, MigrationFile, Refusal};
use masjiduna_ports::Clock;
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::path::Path;

fn refuse<T>(s: impl Into<String>) -> Result<T, Refusal> {
    Err(Refusal(s.into()))
}

/// A migration file, with the SHA-256 of its exact bytes.
pub fn new_file(version: u64, name: &str, text: &str) -> MigrationFile {
    let sha256: [u8; 32] = Sha256::digest(text.as_bytes()).into();
    MigrationFile { version: MigrationVersion(version), name: name.to_string(), text: text.to_string(), sha256 }
}

fn from_hex(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 || !s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// Loads `NNNN_name.sql` files in version order. Any other file in the folder is a refusal.
pub fn load_dir(dir: &Path) -> Result<Vec<MigrationFile>, Refusal> {
    let entries = std::fs::read_dir(dir).map_err(|e| Refusal(format!("{}: {e}", dir.display())))?;
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Refusal(e.to_string()))?;
        let fname = entry.file_name().to_string_lossy().to_string();
        let ok_shape = fname.len() > 9
            && fname.as_bytes()[..4].iter().all(|c| c.is_ascii_digit())
            && fname.as_bytes()[4] == b'_'
            && fname.ends_with(".sql");
        if !ok_shape {
            return refuse(format!("{fname}: a migration file must be named NNNN_name.sql"));
        }
        let version: u64 = fname[..4].parse().map_err(|_| Refusal(format!("{fname}: bad version")))?;
        let name = fname[5..fname.len() - 4].to_string();
        let bytes = std::fs::read(entry.path()).map_err(|e| Refusal(format!("{fname}: {e}")))?;
        let text = String::from_utf8(bytes).map_err(|_| Refusal(format!("{fname}: not UTF-8")))?;
        files.push(new_file(version, &name, &text));
    }
    files.sort_by_key(|f| f.version);
    Ok(files)
}

/// The ledger rows, in version order. A missing ledger table means nothing was applied.
pub fn read_ledger(conn: &Connection) -> Result<Vec<Entry>, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let exists: i64 = conn
        .query_row("SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name = ?1", [LEDGER], |r| r.get(0))
        .map_err(e)?;
    if exists == 0 {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(&format!("SELECT version, checksum FROM {LEDGER} ORDER BY version")).map_err(e)?;
    let rows: Vec<(i64, String)> = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let mut out = Vec::new();
    for (v, sum) in rows {
        let bytes = from_hex(&sum).ok_or_else(|| format!("ledger row {v}: checksum is not 64 hex characters"))?;
        let version = u64::try_from(v).map_err(|_| format!("ledger row {v}: negative version"))?;
        out.push(Entry { version, sum: words(&bytes) });
    }
    Ok(out)
}

fn schema_of(conn: &Connection, names: &mut Interner) -> Result<Schema, String> {
    Ok(Schema { tables: read_schema(conn, names)?, names: table_names(conn)?, dictionary: crate::dictionary::read(conn)? })
}

/// A scratch in-memory database with the same durable schema as `base`, and no rows but the
/// current rows of the data dictionary, which the dictionary check reads.
pub fn scratch_copy(base: &Connection) -> Result<Connection, Refusal> {
    let e = |e: rusqlite::Error| Refusal(e.to_string());
    let skip = non_durable_tables(base).map_err(Refusal)?;
    let scratch = crate::connection::open_scratch().map_err(Refusal)?;
    let mut stmt = base
        .prepare("SELECT type, name, tbl_name, sql FROM sqlite_schema WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY rowid")
        .map_err(e)?;
    let rows: Vec<(String, String, String, String)> =
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    for (_ty, name, tbl, sql) in rows {
        if skip.contains(&name) || skip.contains(&tbl) {
            continue;
        }
        scratch.execute_batch(&sql).map_err(|x| Refusal(format!("scratch replay of {name}: {x}")))?;
    }
    crate::dictionary::copy_rows(base, &scratch).map_err(Refusal)?;
    Ok(scratch)
}

fn run_statements(conn: &Connection, stmts: &[Statement]) -> Result<(), String> {
    for (n, st) in stmts.iter().enumerate() {
        conn.execute(&st.text, []).map(|_| ()).map_err(|e| format!("statement {}: {e}", n + 1))?;
    }
    Ok(())
}

/// Runs `apply` on a scratch copy of `base` and asks the verified gate about the result.
/// The allow-list is not involved, so tests can show what the gate alone refuses.
pub fn gate_on_scratch(base: &Connection, apply: impl FnOnce(&Connection) -> Result<(), String>) -> Result<(), Refusal> {
    let scratch = scratch_copy(base)?;
    let mut names = Interner::new();
    let old = schema_of(&scratch, &mut names).map_err(Refusal)?;
    apply(&scratch).map_err(|e| Refusal(format!("the migration failed on the scratch copy: {e}")))?;
    let new = schema_of(&scratch, &mut names).map_err(Refusal)?;
    gate(&old, &new)
}

/// The system clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(1)
    }
}

/// The SQLite implementation of the migration ports.
pub struct SqliteEngine<'c> {
    conn: &'c mut Connection,
    names: Interner,
    clock: &'c dyn Clock,
}

impl<'c> SqliteEngine<'c> {
    /// Refuses a connection that was not opened by `connection::open_file` or `open_memory`.
    pub fn new(conn: &'c mut Connection, clock: &'c dyn Clock) -> Result<Self, Refusal> {
        if !crate::connection::is_configured(conn).map_err(Refusal)? {
            return refuse("the connection was not opened by connection::open_file or open_memory");
        }
        Ok(SqliteEngine { conn, names: Interner::new(), clock })
    }
}

/// A table with history: columns `since` and `until`, a `<t>_fixed` trigger that refuses an
/// update of every other column it lists and does not list `until`, and residency
/// `same_everywhere` in the data dictionary. Only such a table may have
/// its rows closed by a migration.
fn history_table(conn: &Connection, t: &str) -> Result<(), String> {
    let cols: Vec<String> = {
        let mut st = conn.prepare("SELECT name FROM pragma_table_info(?1)").map_err(|e| e.to_string())?;
        let v = st.query_map([t], |r| r.get(0)).map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
        v
    };
    let not = |why: &str| Err(format!("refused by the allow-list: UPDATE {t}: {why}; only a table with history may have rows closed"));
    if !cols.iter().any(|c| c == "since") || !cols.iter().any(|c| c == "until") {
        return not("the table has no since and until");
    }
    // Rows about people (residency, attributes) are never closed by a migration: only a table
    // that is the same in every cell.
    let residency: Option<String> = conn
        .query_row("SELECT residency FROM platform_data_table WHERE table_name = ?1 AND until IS NULL", [t], |r| r.get(0))
        .ok();
    if residency.as_deref() != Some("same_everywhere") {
        return not("the table is not same_everywhere in the data dictionary");
    }
    let sql: Option<String> = conn
        .query_row("SELECT sql FROM sqlite_schema WHERE type = 'trigger' AND name = ?1 AND tbl_name = ?2", [format!("{t}_fixed"), t.to_string()], |r| r.get(0))
        .ok();
    let Some(sql) = sql else {
        return not("the table has no _fixed trigger");
    };
    let upper = sql.to_ascii_uppercase();
    let list = upper.split("UPDATE OF").nth(1).and_then(|x| x.split(" ON ").next()).unwrap_or("");
    let listed: Vec<&str> = list.split(',').map(|x| x.trim()).collect();
    if listed.iter().any(|x| *x == "UNTIL") || !cols.iter().filter(|c| *c != "until").all(|c| listed.contains(&c.to_ascii_uppercase().as_str())) {
        return not("its _fixed trigger does not fix every column but until");
    }
    Ok(())
}

impl SchemaCatalogue for SqliteEngine<'_> {
    fn schema(&mut self) -> Result<Schema, String> {
        schema_of(self.conn, &mut self.names)
    }
}

impl MigrationLedger for SqliteEngine<'_> {
    fn applied(&mut self) -> Result<Vec<Entry>, String> {
        read_ledger(self.conn)
    }
}

impl MigrationEngine for SqliteEngine<'_> {
    fn check_text(&self, file: &MigrationFile) -> Result<(), String> {
        let stmts = split(&file.text)?;
        for a in allow::check_file(&stmts)? {
            if let allow::Allowed::CloseHistory(t) = a {
                history_table(self.conn, &t)?;
            }
        }
        Ok(())
    }

    fn dry_run(&mut self, file: &MigrationFile) -> Result<Schema, String> {
        let stmts = split(&file.text)?;
        let scratch = scratch_copy(self.conn).map_err(|e| e.0)?;
        run_statements(&scratch, &stmts).map_err(|e| format!("the migration failed on the scratch copy: {e}"))?;
        schema_of(&scratch, &mut self.names)
    }

    fn apply(&mut self, file: &MigrationFile, check: &mut dyn FnMut(&Schema, &Schema) -> Result<(), Refusal>) -> Result<(), Refusal> {
        let label = file.label();
        let stmts = split(&file.text).map_err(|e| Refusal(format!("{label}: {e}")))?;
        let now = self.clock.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| Refusal(format!("{label}: BEGIN IMMEDIATE: {e}")))?;
        let old = schema_of(&tx, &mut self.names).map_err(Refusal)?;
        run_statements(&tx, &stmts).map_err(|e| Refusal(format!("{label}: {e}")))?;
        tx.execute(
            &format!("INSERT INTO {LEDGER} (version, name, checksum, applied_at) VALUES (?1, ?2, ?3, ?4)"),
            rusqlite::params![file.version.0 as i64, file.name, file.hex(), now],
        )
        .map_err(|e| Refusal(format!("{label}: ledger row: {e}")))?;
        let new = schema_of(&tx, &mut self.names).map_err(Refusal)?;
        check(&old, &new)?;
        let violations: i64 = {
            let mut stmt = tx.prepare("PRAGMA foreign_key_check").map_err(|e| Refusal(e.to_string()))?;
            let mut rows = stmt.query([]).map_err(|e| Refusal(e.to_string()))?;
            let mut n = 0i64;
            while rows.next().map_err(|e| Refusal(e.to_string()))?.is_some() {
                n += 1;
            }
            n
        };
        if violations != 0 {
            return refuse(format!("{label}: {violations} rows break a foreign key"));
        }
        tx.commit().map_err(|e| Refusal(format!("{label}: COMMIT: {e}")))?;
        Ok(())
    }
}

/// Applies the pending files of `files`, in order, through the flow of the ports. Returns the
/// versions applied.
pub fn migrate_files(conn: &mut Connection, files: &[MigrationFile]) -> Result<Vec<u64>, Refusal> {
    let clock = SystemClock;
    let mut engine = SqliteEngine::new(conn, &clock)?;
    Ok(migration::migrate(&mut engine, files)?.into_iter().map(|v| v.0).collect())
}

/// Applies the pending migrations of a folder.
pub fn migrate(conn: &mut Connection, dir: &Path) -> Result<Vec<u64>, Refusal> {
    let files = load_dir(dir)?;
    migrate_files(conn, &files)
}

/// Says which region this database is: writes the one platform_cell row. Only the runner writes
/// it, and only once (the row's triggers refuse a change). The region must be a row of
/// platform_region that is not retired.
pub fn provision(conn: &Connection, region: &str, now_ms: i64) -> Result<(), Refusal> {
    let known: i64 = conn
        .query_row("SELECT count(*) FROM platform_region WHERE code = ?1 AND retired_at IS NULL", [region], |r| r.get(0))
        .map_err(|e| Refusal(format!("provision: {e}")))?;
    if known != 1 {
        return Err(Refusal(format!("provision: {region} is not a current region")));
    }
    let existing: Option<String> = conn
        .query_row("SELECT region FROM platform_cell WHERE id = 1", [], |r| r.get(0))
        .map(Some)
        .or_else(|e| if e == rusqlite::Error::QueryReturnedNoRows { Ok(None) } else { Err(e) })
        .map_err(|e| Refusal(format!("provision: {e}")))?;
    match existing {
        Some(r) if r == region => Ok(()),
        Some(r) => Err(Refusal(format!("provision: this database is already the cell of {r}"))),
        None => conn
            .execute("INSERT INTO platform_cell (id, region, provisioned_at) VALUES (1, ?1, ?2)", rusqlite::params![region, now_ms])
            .map(|_| ())
            .map_err(|e| Refusal(format!("provision: {e}"))),
    }
}
