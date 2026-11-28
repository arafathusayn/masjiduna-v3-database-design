// SPDX-License-Identifier: AGPL-3.0-only
//! Reads one statechart file in the subset of W3C SCXML 1.0 that this design uses, and refuses
//! anything outside it. This reader shares no code with the generator of the files.
//!
//! The subset: an `<?xml ...?>` declaration and comments; the root `<scxml>` with exactly the
//! attributes `xmlns="http://www.w3.org/2005/07/scxml"`, `version="1.0"` and `initial`; children
//! `<state id>` and `<final id>`; inside a `<state>`, `<transition event target/>`. No data model,
//! no executable content, no guards, no nested or parallel states, no text.

pub struct Chart {
    /// State ids in file order, `state` and `final` alike.
    pub states: Vec<String>,
    pub initial: String,
    /// (source, event, target).
    pub transitions: Vec<(String, String, String)>,
    pub finals: Vec<String>,
}

#[derive(Debug)]
enum Tok {
    Open { name: String, attrs: Vec<(String, String)>, empty: bool },
    Close(String),
}

fn tokens(text: &str) -> Result<Vec<Tok>, String> {
    let b = text.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b[i] != b'<' {
            return Err(format!("text outside a tag at byte {i}"));
        }
        let rest = &text[i..];
        if rest.starts_with("<?xml") {
            let end = rest.find("?>").ok_or("unclosed XML declaration")?;
            if i != 0 {
                return Err("the XML declaration must come first".to_string());
            }
            i += end + 2;
            continue;
        }
        if rest.starts_with("<!--") {
            let end = rest.find("-->").ok_or("unclosed comment")?;
            i += end + 3;
            continue;
        }
        let end = rest.find('>').ok_or("unclosed tag")?;
        let inner = &rest[1..end];
        i += end + 1;
        if let Some(name) = inner.strip_prefix('/') {
            out.push(Tok::Close(name.trim().to_string()));
            continue;
        }
        let (inner, empty) = match inner.strip_suffix('/') {
            Some(x) => (x, true),
            None => (inner, false),
        };
        let mut parts = inner.trim();
        let name_end = parts.find(|c: char| c.is_ascii_whitespace()).unwrap_or(parts.len());
        let name = parts[..name_end].to_string();
        parts = parts[name_end..].trim_start();
        let mut attrs = Vec::new();
        while !parts.is_empty() {
            let eq = parts.find('=').ok_or_else(|| format!("attribute without value in <{name}>"))?;
            let key = parts[..eq].trim().to_string();
            let after = parts[eq + 1..].trim_start();
            let q = after.chars().next().ok_or("missing attribute value")?;
            if q != '"' {
                return Err(format!("attribute {key} of <{name}> is not in double quotes"));
            }
            let close = after[1..].find('"').ok_or("unclosed attribute value")?;
            let val = after[1..1 + close].to_string();
            if val.contains('&') || val.contains('<') {
                return Err(format!("attribute {key} holds an entity or '<'"));
            }
            if attrs.iter().any(|(k, _): &(String, String)| *k == key) {
                return Err(format!("attribute {key} twice in <{name}>"));
            }
            attrs.push((key, val));
            parts = after[1 + close + 1..].trim_start();
        }
        out.push(Tok::Open { name, attrs, empty });
    }
    Ok(out)
}

fn only(attrs: &[(String, String)], allowed: &[&str], tag: &str) -> Result<(), String> {
    for (k, _) in attrs {
        if !allowed.contains(&k.as_str()) {
            return Err(format!("attribute {k} is not allowed on <{tag}>"));
        }
    }
    for a in allowed {
        if !attrs.iter().any(|(k, _)| k == a) {
            return Err(format!("<{tag}> needs the attribute {a}"));
        }
    }
    Ok(())
}

fn attr<'a>(attrs: &'a [(String, String)], key: &str) -> &'a str {
    attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()).unwrap_or("")
}

pub fn read(text: &str) -> Result<Chart, String> {
    let toks = tokens(text)?;
    let mut it = toks.into_iter();
    let (initial, root_empty) = match it.next() {
        Some(Tok::Open { name, attrs, empty }) if name == "scxml" => {
            only(&attrs, &["xmlns", "version", "initial"], "scxml")?;
            if attr(&attrs, "xmlns") != "http://www.w3.org/2005/07/scxml" {
                return Err("the scxml namespace is wrong".to_string());
            }
            if attr(&attrs, "version") != "1.0" {
                return Err("version must be 1.0".to_string());
            }
            (attr(&attrs, "initial").to_string(), empty)
        }
        other => return Err(format!("the root element must be <scxml>, found {other:?}")),
    };
    if root_empty {
        return Err("an empty statechart".to_string());
    }
    let mut chart = Chart { states: Vec::new(), initial, transitions: Vec::new(), finals: Vec::new() };
    loop {
        match it.next() {
            Some(Tok::Close(n)) if n == "scxml" => break,
            Some(Tok::Open { name, attrs, empty }) if name == "final" => {
                only(&attrs, &["id"], "final")?;
                if !empty {
                    return Err("a <final> holds nothing in this subset".to_string());
                }
                let id = attr(&attrs, "id").to_string();
                chart.states.push(id.clone());
                chart.finals.push(id);
            }
            Some(Tok::Open { name, attrs, empty }) if name == "state" => {
                only(&attrs, &["id"], "state")?;
                let id = attr(&attrs, "id").to_string();
                chart.states.push(id.clone());
                if empty {
                    return Err(format!("state {id} has no transition: write it as <final>"));
                }
                let mut any = false;
                loop {
                    match it.next() {
                        Some(Tok::Close(n)) if n == "state" => break,
                        Some(Tok::Open { name, attrs, empty }) if name == "transition" => {
                            only(&attrs, &["event", "target"], "transition")?;
                            if !empty {
                                return Err("a <transition> holds nothing in this subset".to_string());
                            }
                            chart.transitions.push((id.clone(), attr(&attrs, "event").to_string(), attr(&attrs, "target").to_string()));
                            any = true;
                        }
                        other => return Err(format!("inside state {id}: unexpected {other:?}")),
                    }
                }
                if !any {
                    return Err(format!("state {id} has no transition: write it as <final>"));
                }
            }
            other => return Err(format!("unexpected {other:?}")),
        }
    }
    if it.next().is_some() {
        return Err("content after </scxml>".to_string());
    }
    // Ids are unique, the initial state and every target exist.
    for (k, s) in chart.states.iter().enumerate() {
        if chart.states[..k].contains(s) {
            return Err(format!("state id {s} twice"));
        }
    }
    if !chart.states.contains(&chart.initial) {
        return Err(format!("the initial state {} does not exist", chart.initial));
    }
    for (_, _, t) in &chart.transitions {
        if !chart.states.contains(t) {
            return Err(format!("a transition targets {t}, which does not exist"));
        }
    }
    Ok(chart)
}
