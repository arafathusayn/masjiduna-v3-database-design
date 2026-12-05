// SPDX-License-Identifier: AGPL-3.0-only
//! One command that runs every check of the database design, in order, and stops at the first
//! failure. Run it from the database-design folder (the one that holds `Cargo.toml`):
//!
//! ```text
//! VERUS_HOME=<folder that holds the verus binary> cargo run --release -p masjiduna_verify --bin verify
//! ```
//!
//! Steps:
//! 1. Scan the core for escape hatches; check that every crate root forbids unsafe code and that
//!    every item of the core sits inside `verus! { }`.
//! 2. Run Verus on the core with `--no-cheating`; require 0 errors.
//! 3. Mutation checks: each mutant changes one piece of the core and must fail to verify.
//! 4. The dependency rule: `cargo tree` of the core and of the ports names no SQLite crate.
//! 5. Build the whole workspace, release, with warnings as errors.
//! 6. The statecharts: a fresh generation from the core equals the committed bytes, and
//!    `xmllint` validates every file against the W3C SCXML 1.0 schema, offline.
//! 7. `migrate --check adapters/sqlite/migrations`.
//! 8. `rcdc adapters/sqlite/migrations examples/later_features.sql statecharts verification/RESULTS.md`.
//! 9. `rcdc --diagrams adapters/sqlite/migrations README.md`: the README's diagrams equal a
//!    fresh generation from the manifests and the built schema.
//!
//! There is no option that skips a step.
#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

const PROOFS: &str = "core/src";
const MIGRATIONS: &str = "adapters/sqlite/migrations";
const W3C: &str = "verification/w3c-scxml";
const MUTANTS: &str = "verification/target/mutants";
const BUILD: &str = "verification/target/build";

/// Whole words that must not occur in a proof source.
const BANNED_WORDS: &[&str] = &[
    "assume",
    "admit",
    "axiom",
    "unsafe",
    "uninterp",
    "assume_specification",
    "exec_allows_no_decreases_clause",
    "assume_termination",
    "rlimit",
];

/// Text that must not occur anywhere in a proof source.
const BANNED_TEXT: &[&str] = &["verifier::external", "verus::trusted", "--no-verify", "--no-lifetime"];

/// The crate roots that must hold `#![forbid(unsafe_code)]`.
const CRATE_ROOTS: &[&str] = &[
    "core/src/lib.rs",
    "ports/src/lib.rs",
    "adapters/sqlite/src/lib.rs",
    "adapters/sqlite/src/bin/migrate.rs",
    "verification/rcdc/src/main.rs",
    "verification/verify/src/lib.rs",
    "verification/verify/src/main.rs",
    "verification/verify/src/bin/statecharts.rs",
];

/// Crates that the core and the ports must not depend on.
const ENGINE_CRATES: &[&str] = &["rusqlite", "libsqlite3-sys"];

struct Mutant {
    name: &'static str,
    file: &'static str,
    from: &'static str,
    to: &'static str,
}

const MUTANTS_LIST: &[Mutant] = &[
    Mutant {
        name: "coverage_find_pair_skips_outcome",
        file: "coverage.rs",
        from: "if differ_only_at_exec(&obs[p].conds, &obs[q].conds, i) && outcome_rel_exec(\n                pk,\n                obs[p].outcome,\n                obs[q].outcome,\n            ) {",
        to: "if differ_only_at_exec(&obs[p].conds, &obs[q].conds, i) {",
    },
    Mutant {
        name: "coverage_judge_swaps_verdicts",
        file: "coverage.rs",
        from: "                Verdict::Uncovered\n            } else {\n                Verdict::Infeasible",
        to: "                Verdict::Infeasible\n            } else {\n                Verdict::Uncovered",
    },
    Mutant {
        name: "coupling_drops_lo_le_hi",
        file: "coupling.rs",
        from: "        le(lo, hi),\n        (lo_cond as int) < conds.len(),",
        to: "        (lo_cond as int) < conds.len(),",
    },
    Mutant {
        name: "partial_unique_allows_conflict",
        file: "partial_unique.rs",
        from: "        if conflict_exec(&rows[i], r) {\n            return false;",
        to: "        if conflict_exec(&rows[i], r) {\n            return true;",
    },
    Mutant {
        name: "schedule_edit_changes_revision",
        file: "schedule.rs",
        from: "        Op::EditRevision(_, _) => s,",
        to: "        Op::EditRevision(k, r) => if 0 <= k < s.revs.len() {\n            Sched { revs: s.revs.update(k, r), current: s.current }\n        } else {\n            s\n        },",
    },
    Mutant {
        name: "additive_addable_always",
        file: "additive.rs",
        from: "pub open spec fn addable(c: Column) -> bool {\n    !c.primary_key && (!c.not_null || c.has_default)\n}",
        to: "pub open spec fn addable(c: Column) -> bool {\n    true\n}",
    },
    Mutant {
        name: "additive_widens_skips_members",
        file: "additive.rs",
        from: "    while k < old.members.len()\n",
        to: "    while k < 0\n",
    },
    Mutant {
        name: "additive_rules_kept_skips_length",
        file: "additive.rs",
        from: "    if old.len() != new.len() {\n        return false;\n    }\n",
        to: "",
    },
    Mutant {
        name: "ids_delete_lowers_high",
        file: "ids.rs",
        from: "Alloc { live: s.live.remove(id), issued: s.issued, high: s.high }",
        to: "Alloc { live: s.live.remove(id), issued: s.issued, high: s.high - 1 }",
    },
    Mutant {
        name: "revision_wins_on_mismatch",
        file: "revision.rs",
        from: "pub open spec fn command(stored: int, expected: int) -> (int, bool) {\n    if expected == stored {",
        to: "pub open spec fn command(stored: int, expected: int) -> (int, bool) {\n    if expected != stored {",
    },
    Mutant {
        name: "ledger_skips_checksum",
        file: "ledger.rs",
        from: "a.version == b.version && checksum_eq(&a.sum, &b.sum)",
        to: "a.version == b.version",
    },
    Mutant {
        name: "abac_permits_before_denies",
        file: "abac.rs",
        from: "{\n    let mut i: usize = 0;\n    while i < pols.len()\n",
        to: "{\n    let mut x: usize = 0;\n    while x < pols.len()\n        invariant\n            x <= pols.len(),\n        decreases pols.len() - x,\n    {\n        if is_permit_exec(&pols[x]) && applies_exec(&pols[x], req) {\n            return Outcome { permit: true, reason: Reason::PermitPolicy, policy: Some(x) };\n        }\n        x += 1;\n    }\n    let mut i: usize = 0;\n    while i < pols.len()\n",
    },
    Mutant {
        name: "abac_unknown_stops_deny",
        file: "abac.rs",
        from: "        forall|k: int| 0 <= k < p.conds@.len() ==> cond_value(#[trigger] p.conds@[k], req) != Tri::False",
        to: "        forall|k: int| 0 <= k < p.conds@.len() ==> cond_value(#[trigger] p.conds@[k], req) == Tri::True",
    },
    Mutant {
        name: "lifecycle_allowed_accepts_missing_pair",
        file: "lifecycle.rs",
        from: "to as nat) by {\n        if 0 <= k < n {\n        }\n    }\n    false\n}",
        to: "to as nat) by {\n        if 0 <= k < n {\n        }\n    }\n    true\n}",
    },
    Mutant {
        name: "lifecycle_conforms_skips_unobserved_pair",
        file: "lifecycle.rs",
        from: "                assert(!pair_observed(obs@, f as nat, t as nat));\n                assert(!conforms(m@, obs@));\n                return false;\n",
        to: "",
    },
    Mutant {
        name: "lifecycle_well_formed_skips_determinism",
        file: "lifecycle.rs",
        from: "if j != i && m.moves[j].from == mv.from && m.moves[j].event == mv.event {",
        to: "if false {",
    },
    Mutant {
        name: "lifecycle_reachable_marks_every_state",
        file: "lifecycle.rs",
        from: "        marks.push(false);",
        to: "        marks.push(true);",
    },
    Mutant {
        name: "residency_skips_dictionary_row",
        file: "residency.rs",
        from: "    c.described == 1 && (!c.actor_fk",
        to: "    (!c.actor_fk",
    },
    Mutant {
        name: "residency_actor_key_not_pseudonym",
        file: "residency.rs",
        from: "(!c.actor_fk || c.cat == CAT_PSEUDONYM) && (!c.published",
        to: "(!c.published",
    },
    Mutant {
        name: "residency_published_any_class",
        file: "residency.rs",
        from: "(!c.published || c.public_class) && (!(personal",
        to: "(!(personal",
    },
    Mutant {
        name: "residency_personal_in_permanent",
        file: "residency.rs",
        from: "(!permanent && (erasure == ER_DELETE_ROW",
        to: "((erasure == ER_DELETE_ROW",
    },
    Mutant {
        name: "residency_free_text_unchecked",
        file: "residency.rs",
        from: "(!(personal && c.subj == SUBJ_ANY) || !permanent || c.nullable || !c.fixed) && ",
        to: "",
    },
    Mutant {
        name: "residency_attached_anywhere",
        file: "residency.rs",
        from: "(c.cat != CAT_ATTACHED\n        || erasure == ER_RELEASE) && ",
        to: "",
    },
    Mutant {
        name: "residency_no_release_path",
        file: "residency.rs",
        from: " && (!release_needed || c.release || !c.fixed)",
        to: "",
    },
    Mutant {
        name: "residency_home_trigger_one_way",
        file: "residency.rs",
        from: "((t.residency == RES_HOME_ONLY) == t.home_trigger)",
        to: "(t.residency != RES_HOME_ONLY || t.home_trigger)",
    },
    Mutant {
        name: "erasure_release_without_erased_at",
        file: "erasure.rs",
        from: "    if db.erased.contains(s) {\n        Db { rows: db.rows.map_values(|r: Row| release_row(r, s)), ..db }",
        to: "    if true {\n        Db { rows: db.rows.map_values(|r: Row| release_row(r, s)), ..db }",
    },
    Mutant {
        name: "erasure_revoke_by_any_actor_column",
        file: "erasure.rs",
        from: "    if owns(r, s) {\n        Row { active: false, ..r }",
        to: "    if names(r, s) {\n        Row { active: false, ..r }",
    },
    Mutant {
        name: "erasure_delete_by_any_actor_column",
        file: "erasure.rs",
        from: "    r.deletes && owns(r, s)\n",
        to: "    r.deletes && names(r, s)\n",
    },
    Mutant {
        name: "erasure_keeps_own_content",
        file: "erasure.rs",
        from: "    r.deletes && owns(r, s)\n",
        to: "    r.deletes && r.personal_of == Some(s)\n",
    },
    Mutant {
        name: "residency_owner_on_any_column",
        file: "residency.rs",
        from: "(c.role != ROLE_OWNER || bearing) && ",
        to: "",
    },
    Mutant {
        name: "residency_actor_value_unowned",
        file: "residency.rs",
        from: "    if value && !(t.erasure == ER_DELETE_ROW && owner) {",
        to: "    if value && !(t.erasure == ER_DELETE_ROW) {",
    },
    Mutant {
        name: "residency_agent_in_delete_table_unreleased",
        file: "residency.rs",
        from: "!(erasure == ER_DELETE_ROW && c.role\n        == ROLE_OWNER)",
        to: "!(erasure == ER_DELETE_ROW)",
    },
    Mutant {
        name: "erasure_release_before_revoke",
        file: "erasure.rs",
        from: "        release(mark(delete(revoke(db, s), s), s), s)",
        to: "        revoke(release(mark(delete(db, s), s), s), s)",
    },
    Mutant {
        name: "erasure_ledger_written_twice",
        file: "erasure.rs",
        from: "    if db.erased.contains(s) {\n        db\n    } else {\n        Db { erased: db.erased.insert(s), ledger: db.ledger.push(s), ..db }\n    }",
        to: "    Db { erased: db.erased.insert(s), ledger: db.ledger.push(s), ..db }",
    },
    Mutant {
        name: "presence_stub_before_presence",
        file: "presence.rs",
        from: "    c.presence.contains((a, o))\n}",
        to: "    true\n}",
    },
    Mutant {
        name: "presence_walk_skips_a_cell",
        file: "presence.rs",
        from: "    if c.presence.contains((a, o)) {\n        erase(d, a)",
        to: "    if false {\n        erase(d, a)",
    },
    Mutant {
        name: "ids_uuid7_accepts_version_6",
        file: "ids.rs",
        from: "    b[6] / 16 == 7 && b[8] / 64 == 2",
        to: "    b[6] / 16 >= 6 && b[8] / 64 == 2",
    },
    Mutant {
        name: "ids_order_reversed",
        file: "ids.rs",
        from: "        a[0] < b[0]\n",
        to: "        a[0] > b[0]\n",
    },
    Mutant {
        name: "ledger_fleet_skips_a_cell",
        file: "ledger.rs",
        from: "            None => {\n                assert(view[c as int] == cells[c as int]@);\n                return false;\n            },",
        to: "            None => {},",
    },
    Mutant {
        name: "region_any_matching_row_accepts",
        file: "region.rs",
        from: "    row_says(rows, c, deciding_sub(rows, c, s), region)",
        to: "    row_says(rows, c, s, region) || row_says(rows, c, 0, region)",
    },
    Mutant {
        name: "region_resolver_ignores_subdivision_row",
        file: "region.rs",
        from: "            Some(_) => s,",
        to: "            Some(_) => 0,",
    },
    Mutant {
        name: "ledger_fleet_at_least_skips_a_cell",
        file: "ledger.rs",
        from: "        if (cells[c].len() as u64) < v {",
        to: "        if false {",
    },
    Mutant {
        name: "region_held_check_skips_the_country",
        file: "region.rs",
        from: "        if c == k {",
        to: "        if false {",
    },
    Mutant {
        name: "zone_gap_uses_offset_after",
        file: "zone.rs",
        from: "let u = l - before;",
        to: "let u = l - o;",
    },
    Mutant {
        name: "zone_fold_takes_later",
        file: "zone.rs",
        from: "if j == n || l < z.ats[j] + o {",
        to: "if j == n || l < z.ats[j] + o - 1 {",
    },
    Mutant {
        name: "zone_gap_bound_inclusive",
        file: "zone.rs",
        from: "if j >= 1 && l < z.ats[j - 1] + o {",
        to: "if j >= 1 && l <= z.ats[j - 1] + o {",
    },
    Mutant {
        name: "reminder_effective_counts_cancelled",
        file: "reminder.rs",
        from: "if !sl.cancelled && sl.start <= d {",
        to: "if sl.start <= d {",
    },
    Mutant {
        name: "reminder_effective_takes_earliest",
        file: "reminder.rs",
        from: "if slots[b].start < sl.start {",
        to: "if slots[b].start > sl.start {",
    },
    Mutant {
        name: "reminder_end_date_ignored",
        file: "reminder.rs",
        from: "Some(e) => e < d,\n                None => false,\n            };",
        to: "Some(e) => e < d - 1,\n                None => false,\n            };",
    },
    Mutant {
        name: "reminder_day_offset_ignored",
        file: "reminder.rs",
        from: "let l = (d + t.day_offset as i64) * DAY_S",
        to: "let l = (d + 0) * DAY_S",
    },
    Mutant {
        name: "reminder_old_revision_rings",
        file: "reminder.rs",
        from: "if t.rev == rev && want {",
        to: "if want {",
    },
    Mutant {
        name: "reminder_rings_after_jamaat",
        file: "reminder.rs",
        from: "if now < u {",
        to: "if now < u + 600 {",
    },
    Mutant {
        name: "reminder_deadline_takes_latest",
        file: "reminder.rs",
        from: "if a.at < t {",
        to: "if a.at > t {",
    },
    Mutant {
        name: "reminder_change_ignores_instant",
        file: "reminder.rs",
        from: "&& b.ordinal == a.ordinal && b.instant == a.instant {",
        to: "&& b.ordinal == a.ordinal {",
    },
    Mutant {
        name: "zone_check_skips_local_starts",
        file: "zone.rs",
        from: "            if la > z.ats[c] + z.offs[c] {",
        to: "            if la > z.ats[c] + z.offs[c] + 3600 {",
    },
    Mutant {
        name: "reminder_slot_check_skips_pairs",
        file: "reminder.rs",
        from: "            if s[a].start == s[b].start {\n                return false;",
        to: "            if s[a].start == s[b].start && a > b {\n                return false;",
    },
    Mutant {
        name: "reminder_time_check_ignores_ordinal",
        file: "reminder.rs",
        from: "            if ts[a].rev == ts[b].rev && ts[a].kind == ts[b].kind && ts[a].ordinal == ts[b].ordinal {",
        to: "            if ts[a].rev == ts[b].rev && ts[a].kind == ts[b].kind && ts[a].ordinal == ts[b].ordinal && ts[a].minute == ts[b].minute {",
    },
];

fn fail(step: &str, msg: &str) -> ! {
    eprintln!("verify: FAILED at {step}: {msg}");
    std::process::exit(1);
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn rs_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let p = entry.map_err(|e| e.to_string())?.path();
        if p.is_dir() {
            out.extend(rs_files(&p)?);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
    out.sort();
    Ok(out)
}

fn step_scan() -> Result<usize, String> {
    let files = rs_files(Path::new(PROOFS))?;
    let mut hits = Vec::new();
    for f in &files {
        let text = fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        for (n, line) in text.lines().enumerate() {
            for w in line.split(|c: char| !is_word_char(c)) {
                if BANNED_WORDS.contains(&w) {
                    hits.push(format!("{}:{}: the word `{w}`", f.display(), n + 1));
                }
            }
            for t in BANNED_TEXT {
                if line.contains(t) {
                    hits.push(format!("{}:{}: the text `{t}`", f.display(), n + 1));
                }
            }
        }
    }
    for root in CRATE_ROOTS {
        let text = fs::read_to_string(root).map_err(|e| format!("{root}: {e}"))?;
        if !text.contains("#![forbid(unsafe_code)]") {
            hits.push(format!("{root}: no #![forbid(unsafe_code)]"));
        }
    }
    if hits.is_empty() {
        Ok(files.len())
    } else {
        Err(hits.join("\n"))
    }
}

/// The AGPL version 3 text as https://www.gnu.org/licenses/agpl-3.0.txt serves it.
const LICENSE_SHA256: &str = "0d96a4ff68ad6d4b6f1f30f713b18d5184912ba8dd389f86aa7710db079abcb0";
const MANIFESTS: [&str; 5] = ["core/Cargo.toml", "ports/Cargo.toml", "adapters/sqlite/Cargo.toml", "verification/rcdc/Cargo.toml", "verification/verify/Cargo.toml"];
/// The folders of hand-written Rust and SQL. verification/w3c-scxml is W3C's and is not here.
const SOURCE_DIRS: [&str; 6] = ["core", "ports", "adapters", "verification/rcdc", "verification/verify", "examples"];

fn source_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let p = entry.map_err(|e| e.to_string())?.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|x| x != "target") {
                source_files(&p, out)?;
            }
        } else if p.extension().is_some_and(|x| x == "rs" || x == "sql") {
            out.push(p);
        }
    }
    Ok(())
}

/// LICENSE is the AGPL version 3 text, every manifest says AGPL-3.0-only, and every
/// hand-written Rust and SQL file starts with the SPDX line.
fn step_licence() -> Result<usize, String> {
    use sha2::{Digest, Sha256};
    let mut hits = Vec::new();
    let text = fs::read("LICENSE").map_err(|e| format!("LICENSE: {e}"))?;
    let sum: String = Sha256::digest(&text).iter().map(|b| format!("{b:02x}")).collect();
    if sum != LICENSE_SHA256 {
        hits.push(format!("LICENSE has SHA-256 {sum}, not the AGPL version 3 text ({LICENSE_SHA256})"));
    }
    for m in MANIFESTS {
        let t = fs::read_to_string(m).map_err(|e| format!("{m}: {e}"))?;
        if !t.lines().any(|l| l.trim() == "license = \"AGPL-3.0-only\"") {
            hits.push(format!("{m}: no license = \"AGPL-3.0-only\""));
        }
    }
    let mut files = Vec::new();
    for d in SOURCE_DIRS {
        source_files(Path::new(d), &mut files)?;
    }
    for f in &files {
        let t = fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let want = if f.extension().is_some_and(|x| x == "sql") { "-- SPDX-License-Identifier: AGPL-3.0-only" } else { "// SPDX-License-Identifier: AGPL-3.0-only" };
        if t.lines().next() != Some(want) {
            hits.push(format!("{}: the first line is not `{want}`", f.display()));
        }
    }
    if hits.is_empty() {
        Ok(files.len())
    } else {
        Err(hits.join("\n"))
    }
}

/// Runs Verus in `dir` (a folder holding `lib.rs`) and returns (verified, errors) from its
/// summary line, or None when there is no summary line (a syntax or type error).
fn run_verus(verus: &Path, dir: &Path) -> Result<(Option<(u64, u64)>, String), String> {
    let out = Command::new(verus)
        .current_dir(dir)
        .args(["--crate-type=lib", "lib.rs", "--no-cheating", "--triggers-mode", "silent"])
        .output()
        .map_err(|e| format!("cannot run {}: {e}", verus.display()))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let summary = text.lines().find_map(|l| {
        let rest = l.trim().strip_prefix("verification results::")?;
        let mut nums = rest.split(',').map(|part| part.split_whitespace().next().and_then(|n| n.parse::<u64>().ok()));
        Some((nums.next()??, nums.next()??))
    });
    Ok((summary, text))
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in fs::read_dir(from).map_err(|e| e.to_string())? {
        let p = entry.map_err(|e| e.to_string())?.path();
        let dest = to.join(p.file_name().ok_or("bad file name")?);
        if p.is_dir() {
            copy_dir(&p, &dest)?;
        } else {
            fs::copy(&p, &dest).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    Ok(())
}

fn prepare_mutant(m: &Mutant) -> Result<PathBuf, String> {
    let dir = Path::new(MUTANTS).join(m.name).join("src");
    copy_dir(Path::new(PROOFS), &dir)?;
    let file = dir.join(m.file);
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let count = text.matches(m.from).count();
    if count != 1 {
        return Err(format!("mutant {}: the text to replace occurs {count} times in {}, not once", m.name, m.file));
    }
    fs::write(&file, text.replacen(m.from, m.to, 1)).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn step_mutants(verus: &Path) -> Result<usize, String> {
    let mut dirs = Vec::new();
    for m in MUTANTS_LIST {
        dirs.push((m.name, prepare_mutant(m)?));
    }
    // Four Verus runs at a time.
    let mut failures = Vec::new();
    for chunk in dirs.chunks(4) {
        let handles: Vec<_> = chunk
            .iter()
            .map(|(name, dir)| {
                let (name, dir, verus) = (*name, dir.clone(), verus.to_path_buf());
                thread::spawn(move || (name, run_verus(&verus, &dir)))
            })
            .collect();
        for h in handles {
            let (name, r) = h.join().map_err(|_| "a mutant thread panicked".to_string())?;
            match r? {
                (Some((_, errors)), _) if errors >= 1 => println!("  mutant {name}: refused ({errors} proof errors)"),
                (Some((verified, _)), _) => {
                    failures.push(format!("mutant {name} still verifies ({verified} verified, 0 errors): strengthen the theorem"))
                }
                (None, text) => {
                    let tail: Vec<&str> = text.lines().rev().take(8).collect();
                    failures.push(format!(
                        "mutant {name}: Verus printed no results line (a syntax or type error does not count):\n{}",
                        tail.into_iter().rev().collect::<Vec<_>>().join("\n")
                    ))
                }
            }
        }
    }
    if failures.is_empty() {
        Ok(MUTANTS_LIST.len())
    } else {
        Err(failures.join("\n"))
    }
}

/// Every item of a core file sits inside `verus! { }`. Outside it, a file may hold only comments,
/// `use` lines, and in `lib.rs` the crate attributes and `pub mod` lines.
fn step_inside_verus() -> Result<usize, String> {
    let files = rs_files(Path::new(PROOFS))?;
    let mut problems = Vec::new();
    for f in &files {
        let text = fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let mut depth: i64 = 0;
        let mut inside = false;
        for (n, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if !inside {
                if line.is_empty() || line.starts_with("//") || line.starts_with("use ") || line.starts_with("pub use ") {
                    continue;
                }
                if line == "verus! {" {
                    inside = true;
                    depth = 1;
                    continue;
                }
                let is_lib = f.file_name().is_some_and(|x| x == "lib.rs");
                if is_lib && (line.starts_with("#![") || (line.starts_with("pub mod ") && line.ends_with(';'))) {
                    continue;
                }
                problems.push(format!("{}:{}: outside verus! {{ }}: {line}", f.display(), n + 1));
            } else {
                let code = line.split("//").next().unwrap_or("");
                depth += code.matches('{').count() as i64 - code.matches('}').count() as i64;
                if depth == 0 {
                    inside = false;
                }
            }
        }
        if inside {
            problems.push(format!("{}: verus! {{ }} is not closed", f.display()));
        }
    }
    if problems.is_empty() {
        Ok(files.len())
    } else {
        Err(problems.join("\n"))
    }
}

/// The dependency rule: neither the core nor the ports depends on an engine crate.
fn step_dependencies() -> Result<String, String> {
    let mut summary = Vec::new();
    for krate in ["masjiduna_core", "masjiduna_ports"] {
        let out = Command::new("cargo")
            .args(["tree", "--locked", "-p", krate, "-e", "normal", "--prefix", "none", "--format", "{p}"])
            .output()
            .map_err(|e| format!("cannot run cargo tree: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).to_string());
        }
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let mut names: Vec<String> = text.lines().filter_map(|l| l.split_whitespace().next().map(str::to_string)).collect();
        names.sort();
        names.dedup();
        for bad in ENGINE_CRATES {
            if names.iter().any(|n| n == bad) {
                return Err(format!("{krate} depends on {bad}"));
            }
        }
        summary.push(format!("{krate}: {}", names.join(", ")));
    }
    Ok(summary.join("; "))
}

/// A fresh generation of every statechart equals the committed file, and no other file is there.
fn step_statecharts() -> Result<usize, String> {
    use masjiduna_core::lifecycles::Lifecycle;
    let dir = Path::new(masjiduna_verify::STATECHARTS);
    let mut expected = Vec::new();
    for lc in Lifecycle::all() {
        let name = masjiduna_verify::file_name(lc);
        let fresh = masjiduna_verify::generate(lc)?;
        let committed = fs::read(dir.join(&name)).map_err(|e| format!("{name}: {e}"))?;
        if committed != fresh.as_bytes() {
            return Err(format!("{name} differs from a fresh generation: run the statecharts program and commit the result"));
        }
        expected.push(name);
    }
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let name = entry.map_err(|e| e.to_string())?.file_name().to_string_lossy().to_string();
        if !expected.contains(&name) {
            return Err(format!("statecharts/{name} is not generated from the core"));
        }
    }
    Ok(expected.len())
}

/// xmllint against the W3C SCXML 1.0 schema, with no network.
fn step_xmllint() -> Result<String, String> {
    let mut files: Vec<String> = fs::read_dir(masjiduna_verify::STATECHARTS)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path().to_string_lossy().to_string()))
        .collect();
    files.sort();
    let out = Command::new("xmllint")
        .env("XML_CATALOG_FILES", format!("{W3C}/catalog.xml"))
        .args(["--nonet", "--noout", "--schema", &format!("{W3C}/scxml.xsd")])
        .args(&files)
        .output()
        .map_err(|e| format!("cannot run xmllint (it must be installed): {e}"))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let valid = text.lines().filter(|l| l.ends_with(" validates")).count();
    if !out.status.success() || valid != files.len() {
        return Err(text);
    }
    Ok(format!("{valid} of {} files validate", files.len()))
}

fn run(step: &str, cmd: &mut Command) -> String {
    let out = cmd.output().unwrap_or_else(|e| fail(step, &format!("cannot start: {e}")));
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if !out.status.success() {
        fail(step, &text);
    }
    text
}

fn main() {
    if std::env::args().len() > 1 {
        fail("arguments", "verify takes no arguments");
    }
    for p in ["Cargo.toml", MIGRATIONS, PROOFS, masjiduna_verify::STATECHARTS, W3C] {
        if !Path::new(p).exists() {
            fail("start", &format!("run verify from the database-design folder: `{p}` was not found"));
        }
    }
    let home = std::env::var("VERUS_HOME").unwrap_or_else(|_| fail("start", "VERUS_HOME is not set: set it to the folder that holds the verus binary"));
    let verus = PathBuf::from(home).join("verus");
    if !verus.is_file() {
        fail("start", &format!("no verus binary in VERUS_HOME ({})", verus.display()));
    }

    match step_scan() {
        Ok(n) => println!("1. scan: {n} core files, no escape hatch; every crate root forbids unsafe code"),
        Err(e) => fail("1. scan", &e),
    }
    match step_inside_verus() {
        Ok(n) => println!("1. every item of the {n} core files sits inside verus! {{ }}"),
        Err(e) => fail("1. inside verus!", &e),
    }
    match step_licence() {
        Ok(n) => println!("1. licence: LICENSE is the AGPL version 3 text, 5 manifests say AGPL-3.0-only, {n} Rust and SQL files start with the SPDX line"),
        Err(e) => fail("1. licence", &e),
    }

    match run_verus(&verus, Path::new(PROOFS)) {
        Ok((Some((n, 0)), _)) => println!("2. Verus: {n} verified, 0 errors"),
        Ok((_, text)) => fail("2. Verus", &text),
        Err(e) => fail("2. Verus", &e),
    }

    println!("3. mutation checks:");
    match step_mutants(&verus) {
        Ok(n) => println!("   {n} mutants, every one refused"),
        Err(e) => fail("3. mutation checks", &e),
    }

    match step_dependencies() {
        Ok(s) => println!("4. dependencies, no SQLite crate: {s}"),
        Err(e) => fail("4. dependencies", &e),
    }

    run(
        "5. build",
        Command::new("cargo").args(["build", "--release", "--locked", "--workspace"]).env("CARGO_TARGET_DIR", BUILD).env("RUSTFLAGS", "-D warnings"),
    );
    println!("5. build: the whole workspace, release, warnings as errors");

    match step_statecharts() {
        Ok(n) => println!("6. statecharts: {n} files equal a fresh generation from the core"),
        Err(e) => fail("6. statecharts", &e),
    }
    match step_xmllint() {
        Ok(s) => println!("6. W3C SCXML 1.0 schema (xmllint --nonet): {s}"),
        Err(e) => fail("6. xmllint", &e),
    }

    let bin = Path::new(BUILD).join("release");
    let out = run("7. migrate --check", Command::new(bin.join("migrate")).args(["--check", MIGRATIONS]));
    println!("7. migrate --check {MIGRATIONS}: {}", out.trim());

    let out = run(
        "8. rcdc",
        Command::new(bin.join("rcdc")).args([MIGRATIONS, "examples/later_features.sql", masjiduna_verify::STATECHARTS, "verification/RESULTS.md"]),
    );
    for line in out.lines().filter(|l| l.starts_with("- ") || l.starts_with("| Condition") || l.starts_with("models:")) {
        println!("8. rcdc: {line}");
    }

    let out = run("9. README diagrams", Command::new(bin.join("rcdc")).args(["--diagrams", MIGRATIONS, "README.md"]));
    println!("9. README diagrams: {}", out.trim());
    println!("verify: PASS");
}
