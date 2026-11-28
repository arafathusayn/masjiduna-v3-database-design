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

fn rs_count(dir: &Path) -> usize {
    let Ok(rd) = fs::read_dir(dir) else { return 0 };
    rd.flatten().map(|d| d.path()).map(|p| if p.is_dir() { rs_count(&p) } else { usize::from(p.extension().is_some_and(|x| x == "rs")) }).sum()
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

/// The crates of the workspace, each with its number of Rust files, and an arrow to every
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
        out.push_str(&format!("  {name}[\"{name}<br>{what}, {} Rust files\"]:::{class}\n", rs_count(&root.join(dir).join("src"))));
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
    for (c, n) in &count {
        let most = residency[c].iter().max_by_key(|(r, k)| (**k, std::cmp::Reverse((*r).clone()))).map(|(r, _)| r.as_str()).unwrap_or("local");
        // A context with any home-only table is blue: it holds people's own data, which stays
        // in their home cell, even when most of its tables are shared lists.
        let home = residency[c].get("home_only").copied().unwrap_or(0);
        let class = if home > 0 { "blue" } else { colour(most) };
        used.insert(class);
        let home_text = if home > 0 { format!(", {home} home-only") } else { String::new() };
        out.push_str(&format!("  {c}[\"{c}<br>{n} tables{home_text}\"]:::{class}\n"));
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

/// The generated part of the README, between its markers.
pub fn generated(root: &Path, conn: &Connection) -> Result<String, String> {
    Ok(format!(
        "{BEGIN}\n\n**The crates.**\n\n{}\n**The schema's contexts.**\n\n{}\n{END}",
        crates(root)?,
        contexts(conn)?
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
