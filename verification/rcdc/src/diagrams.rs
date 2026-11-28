// SPDX-License-Identifier: AGPL-3.0-only
//! The README's diagrams, generated from the source: the crates and their dependencies from
//! the workspace manifests, and the contexts of the schema with the foreign keys between them
//! from the built database. `rcdc --diagrams` checks that the README holds exactly this text;
//! `--write` puts it there.
use rusqlite::Connection;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub const BEGIN: &str = "<!-- BEGIN generated diagrams: `rcdc --diagrams` writes this part; do not edit it -->";
pub const END: &str = "<!-- END generated diagrams -->";

const INIT: &str = r##"%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%"##;
const LINKS: &str = "  linkStyle default stroke:#64748b,color:#f8fafc";

/// (class, classDef body, what the colour means in the legend)
const COLOURS: [(&str, &str); 6] = [
    ("purple", "fill:#f3e8ff,stroke:#9333ea,color:#581c87"),
    ("blue", "fill:#dbeafe,stroke:#2563eb,color:#1e3a8a"),
    ("yellow", "fill:#fef9c3,stroke:#ca8a04,color:#713f12"),
    ("green", "fill:#dcfce7,stroke:#16a34a,color:#14532d"),
    ("grey", "fill:#f1f5f9,stroke:#64748b,color:#0f172a"),
    ("indigo", "fill:#e0e7ff,stroke:#4f46e5,color:#312e81,stroke-dasharray: 5 5"),
];

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

fn class_defs(used: &BTreeSet<&str>) -> String {
    COLOURS.iter().filter(|(c, _)| used.contains(c)).map(|(c, d)| format!("  classDef {c} {d}\n")).collect()
}

/// The `[dependencies]` names of a manifest, and its package name.
fn manifest(path: &Path) -> Result<(String, Vec<String>), String> {
    let text = fs::read_to_string(path).map_err(|x| format!("{}: {x}", path.display()))?;
    let mut section = String::new();
    let mut name = None;
    let mut deps = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            section = l.to_string();
        } else if let Some((k, v)) = l.split_once('=') {
            let k = k.trim();
            if section == "[package]" && k == "name" {
                name = Some(v.trim().trim_matches('"').to_string());
            } else if section == "[dependencies]" && !k.is_empty() {
                deps.push(k.to_string());
            }
        }
    }
    Ok((name.ok_or_else(|| format!("{}: no package name", path.display()))?, deps))
}

/// The workspace members, read from the root manifest.
fn members(root: &Path) -> Result<Vec<String>, String> {
    let text = fs::read_to_string(root.join("Cargo.toml")).map_err(|x| format!("Cargo.toml: {x}"))?;
    let line = text.lines().find(|l| l.trim_start().starts_with("members")).ok_or("Cargo.toml: no members")?;
    let list = line.split_once('[').and_then(|(_, r)| r.split_once(']')).map(|(l, _)| l).ok_or("Cargo.toml: members is not one line")?;
    Ok(list.split(',').map(|x| x.trim().trim_matches('"').to_string()).filter(|x| !x.is_empty()).collect())
}

fn crate_role(dir: &str) -> (&'static str, &'static str) {
    if dir == "core" {
        ("purple", "proven by Verus")
    } else if dir == "ports" {
        ("blue", "traits and flows")
    } else if dir.starts_with("adapters/") {
        ("yellow", "the SQLite adapter")
    } else {
        ("grey", "checks")
    }
}

/// The crates of the workspace, each with its role, and an arrow to every
/// crate it depends on. Outside crates are dashed.
pub fn crates(root: &Path) -> Result<String, String> {
    let mut out = format!("```mermaid\n{INIT}\nflowchart LR\n");
    let mut used = BTreeSet::new();
    let mut ours = BTreeMap::new();
    let mut edges = Vec::new();
    for m in members(root)? {
        let (name, deps) = manifest(&root.join(&m).join("Cargo.toml"))?;
        ours.insert(name.clone(), m.clone());
        edges.push((name, deps));
    }
    for (name, dir) in &ours {
        let (class, what) = crate_role(dir);
        used.insert(class);
        out.push_str(&format!("  {name}[\"{name}<br>{what}\"]:::{class}\n"));
    }
    let mut outside = BTreeSet::new();
    for (name, deps) in &edges {
        if deps.is_empty() {
            continue;
        }
        for d in deps {
            if !ours.contains_key(d) {
                outside.insert(d.clone());
            }
        }
        out.push_str(&format!("  {name} --> {}\n", deps.join(" & ")));
    }
    for d in &outside {
        used.insert("indigo");
        out.push_str(&format!("  {d}[\"{d}\"]:::indigo\n"));
    }
    out.push_str(&class_defs(&used));
    out.push_str(LINKS);
    out.push_str("\n```\n\nAn arrow points to a crate that a crate uses. Purple is proven, blue the traits, yellow the SQLite adapter, grey the checks, and dashed boxes are outside crates.\n");
    Ok(out)
}

/// The contexts of the schema (the first word of each table name), each with its number of
/// tables, coloured by where most of its tables live, and an arrow to every context its foreign
/// keys refer to.
pub fn contexts(conn: &Connection) -> Result<String, String> {
    let tables = masjiduna_sqlite::schema::table_names(conn)?;
    let ctx = |t: &str| t.split('_').next().unwrap_or(t).to_string();
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    let mut residency: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    let mut refers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for t in &tables {
        let c = ctx(t);
        *count.entry(c.clone()).or_default() += 1;
        let r: String = conn
            .query_row("SELECT residency FROM platform_data_table WHERE table_name = ?1 AND until IS NULL", [t], |x| x.get(0))
            .map_err(|x| format!("{t}: no data dictionary row: {x}"))?;
        *residency.entry(c.clone()).or_default().entry(r).or_default() += 1;
        let mut st = conn.prepare("SELECT DISTINCT \"table\" FROM pragma_foreign_key_list(?1)").map_err(e)?;
        let parents: Vec<String> = st.query_map([t], |x| x.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        for p in parents {
            let pc = ctx(&p);
            if pc != c {
                refers.entry(c.clone()).or_default().insert(pc);
            }
        }
    }
    let colour = |r: &str| match r {
        "home_only" => "blue",
        "same_everywhere" => "purple",
        "cell_log" => "grey",
        _ => "green",
    };
    let mut out = format!("```mermaid\n{INIT}\nflowchart LR\n");
    let mut used = BTreeSet::new();
    for c in count.keys() {
        let most = residency[c].iter().max_by_key(|(r, k)| (**k, std::cmp::Reverse((*r).clone()))).map(|(r, _)| r.as_str()).unwrap_or("local");
        // A context with any home-only table is blue: it holds people's own data, which stays
        // in their home cell, even when most of its tables are shared lists.
        let home = residency[c].get("home_only").copied().unwrap_or(0);
        let class = if home > 0 { "blue" } else { colour(most) };
        used.insert(class);
        out.push_str(&format!("  {c}[\"{c}\"]:::{class}\n"));
    }
    // A hub is a context that more than half of the others refer to. Arrows into a hub are
    // left out, and the legend names the hubs instead, so the diagram stays readable.
    let others = count.len().saturating_sub(1);
    let hubs: Vec<String> = count.keys().filter(|h| refers.iter().filter(|(c, ps)| c != h && ps.contains(*h)).count() * 2 > others).cloned().collect();
    for (c, ps) in &refers {
        let kept: Vec<String> = ps.iter().filter(|p| !hubs.contains(p)).cloned().collect();
        if !kept.is_empty() {
            out.push_str(&format!("  {c} --> {}\n", kept.join(" & ")));
        }
    }
    out.push_str(&class_defs(&used));
    out.push_str(LINKS);
    let mut legend = vec!["An arrow points to a context whose rows another context refers to. Blue holds people's own data, kept only in their home cell. Otherwise most tables live:".to_string()];
    for (class, words) in [("green", "in each cell for its own region (green)"), ("purple", "the same in every cell (purple)"), ("grey", "as the cell's own log (grey)")] {
        if used.contains(class) {
            legend.push(words.to_string());
        }
    }
    let mut legend = format!("{} {}.", legend[0], legend[1..].join(", "));
    if !hubs.is_empty() {
        legend.push_str(&format!(" Most contexts refer to {}. Those arrows are left out.", hubs.join(" and ")));
    }
    out.push_str(&format!("\n```\n\n{legend}\n"));
    Ok(out)
}

const ER_INIT: &str = r##"%%{init: {"theme":"base","fontFamily":"Arial, Helvetica, sans-serif","themeVariables":{"fontFamily":"Arial, Helvetica, sans-serif","primaryColor":"#dbeafe","primaryBorderColor":"#2563eb","primaryTextColor":"#1e3a8a","lineColor":"#94a3b8","attributeBackgroundColorOdd":"#f8fafc","attributeBackgroundColorEven":"#e0e7ff","tertiaryColor":"#f8fafc"},"themeCSS":".labelBkg { background-color: #f8fafc !important; }"}}%%"##;

fn context_of(t: &str) -> String {
    t.split('_').next().unwrap_or(t).to_string()
}

/// One foreign key: the child's columns, the parent table, and whether every column is NOT NULL.
struct Fk {
    cols: Vec<String>,
    parent: String,
    required: bool,
}

fn foreign_keys(conn: &Connection, t: &str) -> Result<Vec<Fk>, String> {
    let mut st = conn.prepare("SELECT id, \"table\", \"from\" FROM pragma_foreign_key_list(?1) ORDER BY id, seq").map_err(e)?;
    let rows: Vec<(i64, String, String)> = st.query_map([t], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let mut out: Vec<(i64, Fk)> = Vec::new();
    for (id, parent, col) in rows {
        match out.iter_mut().find(|(i, _)| *i == id) {
            Some((_, f)) => f.cols.push(col),
            None => out.push((id, Fk { cols: vec![col], parent, required: true })),
        }
    }
    for (_, f) in out.iter_mut() {
        for c in &f.cols {
            let notnull: i64 = conn.query_row("SELECT \"notnull\" FROM pragma_table_info(?1) WHERE name = ?2", [t, c.as_str()], |r| r.get(0)).map_err(e)?;
            if notnull == 0 {
                f.required = false;
            }
        }
    }
    Ok(out.into_iter().map(|(_, f)| f).collect())
}

/// The column sets that are unique on their own: the primary key and every unique index
/// without a WHERE.
fn unique_sets(conn: &Connection, t: &str) -> Result<Vec<Vec<String>>, String> {
    let mut out = Vec::new();
    let mut pk = conn.prepare("SELECT name FROM pragma_table_info(?1) WHERE pk > 0 ORDER BY pk").map_err(e)?;
    let pk: Vec<String> = pk.query_map([t], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    out.push(pk);
    let mut ix = conn.prepare("SELECT name FROM pragma_index_list(?1) WHERE \"unique\" = 1 AND partial = 0").map_err(e)?;
    let ix: Vec<String> = ix.query_map([t], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    for i in ix {
        let mut c = conn.prepare("SELECT name FROM pragma_index_info(?1) ORDER BY seqno").map_err(e)?;
        let cols: Vec<String> = c.query_map([&i], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        out.push(cols);
    }
    Ok(out)
}

/// One entity-relationship diagram for each context, from the built schema: every table of the
/// context with its primary key and foreign key columns, and every foreign key as a
/// relationship named by its column. The parent side is exactly one when the column is NOT
/// NULL and zero or one when it is nullable; the child side is zero or one when the column is
/// unique on its own, else zero or many. A table of another context shows its name only.
pub fn erds(conn: &Connection) -> Result<String, String> {
    let tables = masjiduna_sqlite::schema::table_names(conn)?;
    let mut by_ctx: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for t in &tables {
        by_ctx.entry(context_of(t)).or_default().push(t.clone());
    }
    let mut out = String::from("## Entity-relationship diagrams\n\n");
    out.push_str("Generated from the database that the migrations build. Each table shows its primary key (PK) and foreign key (FK) columns; ");
    out.push_str("the other columns are in [`0001_baseline.sql`](adapters/sqlite/migrations/0001_baseline.sql). ");
    out.push_str("A table of another context shows its name only. Every foreign key is drawn.\n\n");
    for (ctx, ts) in &by_ctx {
        let mut body = format!("```mermaid\n{ER_INIT}\nerDiagram\n  direction LR\n");
        for t in ts {
            let fks = foreign_keys(conn, t)?;
            let fk_cols: BTreeSet<String> = fks.iter().flat_map(|f| f.cols.clone()).collect();
            let mut st = conn.prepare("SELECT name, type, pk FROM pragma_table_info(?1) ORDER BY cid").map_err(e)?;
            let cols: Vec<(String, String, i64)> = st.query_map([t], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
            body.push_str(&format!("  {t} {{\n"));
            for (name, ty, pk) in cols {
                let keys = match (pk > 0, fk_cols.contains(&name)) {
                    (true, true) => "PK, FK",
                    (true, false) => "PK",
                    (false, true) => "FK",
                    (false, false) => continue,
                };
                let ty = if ty.is_empty() { "ANY".to_string() } else { ty };
                body.push_str(&format!("    {ty} {name} {keys}\n"));
            }
            body.push_str("  }\n");
        }
        for t in ts {
            let unique = unique_sets(conn, t)?;
            for f in foreign_keys(conn, t)? {
                let parent_side = if f.required { "||" } else { "|o" };
                let child_side = if unique.iter().any(|u| *u == f.cols) { "o|" } else { "o{" };
                body.push_str(&format!("  {} {parent_side}--{child_side} {t} : \"{}\"\n", f.parent, f.cols.join(", ")));
            }
        }
        body.push_str("```\n");
        out.push_str(&format!("<details>\n<summary>{ctx}</summary>\n\n{body}\n</details>\n\n"));
    }
    Ok(out)
}

/// The generated part of the README, between its markers.
pub fn generated(root: &Path, conn: &Connection) -> Result<String, String> {
    Ok(format!(
        "{BEGIN}\n\n**The crates.**\n\n{}\n**The schema's contexts.**\n\n{}\n{}{END}",
        crates(root)?,
        contexts(conn)?,
        erds(conn)?
    ))
}

/// Checks the README, or with `write` puts the generated part into it. Returns whether the
/// README held the generated text already.
pub fn check_readme(readme: &Path, text: &str, write: bool) -> Result<bool, String> {
    let old = fs::read_to_string(readme).map_err(|x| format!("{}: {x}", readme.display()))?;
    let a = old.find(BEGIN).ok_or("the README has no BEGIN marker of the generated diagrams")?;
    let b = old.find(END).ok_or("the README has no END marker of the generated diagrams")? + END.len();
    let same = old[a..b] == *text;
    if write && !same {
        fs::write(readme, format!("{}{}{}", &old[..a], text, &old[b..])).map_err(|x| x.to_string())?;
    }
    Ok(same)
}
