// SPDX-License-Identifier: AGPL-3.0-only
//! Reads decisions out of the SQL text that the engine stores in `sqlite_schema`.
//!
//! This file is ordinary Rust. Verus does not check it. Its output is checked three ways
//! against the engine for every test row (see `decisions.rs`), so a parsing mistake shows up
//! as a failed run and never as a false "covered".
use masjiduna_core::tri::Expr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum K {
    Word,
    Str,
    Num,
    Punct,
}

#[derive(Clone, Debug)]
pub struct Tok {
    pub k: K,
    pub s: usize,
    pub e: usize,
    pub text: String,
}

pub fn lex(sql: &str) -> Result<Vec<Tok>, String> {
    let b = sql.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'-' && i + 1 < b.len() && b[i + 1] == b'-' {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if c == b'\'' {
            let s = i;
            i += 1;
            loop {
                if i >= b.len() {
                    return Err(format!("unterminated string at byte {s}"));
                }
                if b[i] == b'\'' {
                    if i + 1 < b.len() && b[i + 1] == b'\'' {
                        i += 2;
                    } else {
                        i += 1;
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            out.push(Tok { k: K::Str, s, e: i, text: sql[s..i].to_string() });
        } else if c.is_ascii_digit() {
            let s = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
            out.push(Tok { k: K::Num, s, e: i, text: sql[s..i].to_string() });
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let s = i;
            while i < b.len()
                && (b[i].is_ascii_alphanumeric()
                    || b[i] == b'_'
                    || (b[i] == b'.' && i + 1 < b.len() && (b[i + 1].is_ascii_alphabetic() || b[i + 1] == b'_')))
            {
                i += 1;
            }
            out.push(Tok { k: K::Word, s, e: i, text: sql[s..i].to_string() });
        } else {
            let s = i;
            let two = if i + 1 < b.len() { &sql[i..i + 2] } else { "" };
            if matches!(two, "<=" | ">=" | "<>" | "!=" | "==" | "||") {
                i += 2;
            } else {
                i += 1;
            }
            out.push(Tok { k: K::Punct, s, e: i, text: sql[s..i].to_string() });
        }
    }
    Ok(out)
}

pub fn is_word(t: &Tok, w: &str) -> bool {
    t.k == K::Word && t.text.eq_ignore_ascii_case(w)
}

pub fn is_punct(t: &Tok, p: &str) -> bool {
    t.k == K::Punct && t.text == p
}

/// The index of the `)` that closes the `(` at `open`.
pub fn matching(toks: &[Tok], open: usize) -> Result<usize, String> {
    let mut depth = 0i32;
    for (i, t) in toks.iter().enumerate().skip(open) {
        if is_punct(t, "(") {
            depth += 1;
        } else if is_punct(t, ")") {
            depth -= 1;
            if depth == 0 {
                return Ok(i);
            }
        }
    }
    Err("unbalanced parentheses".to_string())
}

pub fn text_of(sql: &str, toks: &[Tok], a: usize, b: usize) -> String {
    if a >= b {
        String::new()
    } else {
        sql[toks[a].s..toks[b - 1].e].to_string()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DKind {
    Check,
    IndexWhere,
    TriggerWhen,
}

#[derive(Clone, Debug)]
pub struct RawDecision {
    pub table: String,
    pub name: String,
    pub kind: DKind,
    pub expr: String,
}

/// Every named CHECK of one CREATE TABLE statement. Fails when a CHECK has no name, or when
/// the number found differs from the number of CHECK keywords in the statement.
pub fn checks_of_table(table: &str, sql: &str) -> Result<Vec<RawDecision>, String> {
    let toks = lex(sql)?;
    let keyword_count = toks.iter().filter(|t| is_word(t, "CHECK")).count();
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if is_word(&toks[i], "CHECK") {
            if i < 2 || !is_word(&toks[i - 2], "CONSTRAINT") {
                return Err(format!("{table}: a CHECK has no name"));
            }
            let name = toks[i - 1].text.clone();
            if i + 1 >= toks.len() || !is_punct(&toks[i + 1], "(") {
                return Err(format!("{table}.{name}: CHECK is not followed by '('"));
            }
            let close = matching(&toks, i + 1)?;
            out.push(RawDecision {
                table: table.to_string(),
                name,
                kind: DKind::Check,
                expr: text_of(sql, &toks, i + 2, close),
            });
            i = close;
        }
        i += 1;
    }
    if out.len() != keyword_count {
        return Err(format!("{table}: {} CHECK keywords but {} constraints read", keyword_count, out.len()));
    }
    Ok(out)
}

/// The WHERE of a CREATE INDEX statement, when it has one.
pub fn where_of_index(table: &str, name: &str, sql: &str) -> Result<Option<RawDecision>, String> {
    let toks = lex(sql)?;
    let mut depth = 0i32;
    for (i, t) in toks.iter().enumerate() {
        if is_punct(t, "(") {
            depth += 1;
        } else if is_punct(t, ")") {
            depth -= 1;
        } else if depth == 0 && is_word(t, "WHERE") {
            return Ok(Some(RawDecision {
                table: table.to_string(),
                name: name.to_string(),
                kind: DKind::IndexWhere,
                expr: text_of(sql, &toks, i + 1, toks.len()),
            }));
        }
    }
    Ok(None)
}

/// The WHEN of a CREATE TRIGGER statement, when it has one.
pub fn when_of_trigger(table: &str, name: &str, sql: &str) -> Result<Option<RawDecision>, String> {
    let toks = lex(sql)?;
    let begin = toks.iter().position(|t| is_word(t, "BEGIN")).ok_or("trigger without BEGIN")?;
    match toks[..begin].iter().position(|t| is_word(t, "WHEN")) {
        None => Ok(None),
        Some(w) => Ok(Some(RawDecision {
            table: table.to_string(),
            name: name.to_string(),
            kind: DKind::TriggerWhen,
            expr: text_of(sql, &toks, w + 1, begin),
        })),
    }
}

/// The two conditions that one BETWEEN became, with its bounds.
#[derive(Clone, Debug)]
pub struct BetweenGroup {
    pub lo_cond: usize,
    pub hi_cond: usize,
    pub operand: String,
    pub lo: String,
    pub hi: String,
}

/// The conditions that one IN list became, with its members.
#[derive(Clone, Debug)]
pub struct InGroup {
    pub operand: String,
    pub members: Vec<(usize, String)>,
}

pub struct Parsed {
    pub tree: Expr,
    /// The SQL text of each condition, by condition number.
    pub leaves: Vec<String>,
    pub betweens: Vec<BetweenGroup>,
    pub ins: Vec<InGroup>,
}

struct Parser<'a> {
    sql: &'a str,
    toks: Vec<Tok>,
    leaves: Vec<String>,
    betweens: Vec<BetweenGroup>,
    ins: Vec<InGroup>,
}

pub fn parse(expr: &str) -> Result<Parsed, String> {
    let toks = lex(expr)?;
    if toks.is_empty() {
        return Err("empty expression".to_string());
    }
    let n = toks.len();
    let mut p = Parser { sql: expr, toks, leaves: Vec::new(), betweens: Vec::new(), ins: Vec::new() };
    let tree = p.expr(0, n)?;
    Ok(Parsed { tree, leaves: p.leaves, betweens: p.betweens, ins: p.ins })
}

impl Parser<'_> {
    fn txt(&self, a: usize, b: usize) -> String {
        text_of(self.sql, &self.toks, a, b)
    }

    /// Token positions of a keyword at parenthesis depth 0 inside [a, b).
    /// An AND that belongs to a BETWEEN is not reported for "AND".
    fn top_level(&self, a: usize, b: usize, word: &str) -> Vec<usize> {
        let mut out = Vec::new();
        let mut depth = 0i32;
        let mut between_open = false;
        for i in a..b {
            let t = &self.toks[i];
            if is_punct(t, "(") {
                depth += 1;
            } else if is_punct(t, ")") {
                depth -= 1;
            } else if depth == 0 {
                if is_word(t, "BETWEEN") {
                    between_open = true;
                    if word.eq_ignore_ascii_case("BETWEEN") {
                        out.push(i);
                    }
                } else if is_word(t, "AND") && between_open {
                    between_open = false;
                    if word.eq_ignore_ascii_case("BETWEEN_AND") {
                        out.push(i);
                    }
                } else if is_word(t, word) {
                    out.push(i);
                }
            }
        }
        out
    }

    fn fold(&mut self, a: usize, b: usize, cuts: &[usize], or: bool) -> Result<Expr, String> {
        let mut start = a;
        let mut acc: Option<Expr> = None;
        for &cut in cuts.iter().chain(std::iter::once(&b)) {
            let part = self.expr(start, cut)?;
            acc = Some(match acc {
                None => part,
                Some(left) => {
                    if or {
                        Expr::Or(Box::new(left), Box::new(part))
                    } else {
                        Expr::And(Box::new(left), Box::new(part))
                    }
                }
            });
            start = cut + 1;
        }
        acc.ok_or_else(|| "empty operand".to_string())
    }

    fn expr(&mut self, mut a: usize, mut b: usize) -> Result<Expr, String> {
        if a >= b {
            return Err("empty operand".to_string());
        }
        while is_punct(&self.toks[a], "(") && matching(&self.toks[..b], a)? == b - 1 {
            a += 1;
            b -= 1;
            if a >= b {
                return Err("empty parentheses".to_string());
            }
        }
        let ors = self.top_level(a, b, "OR");
        if !ors.is_empty() {
            return self.fold(a, b, &ors, true);
        }
        let ands = self.top_level(a, b, "AND");
        if !ands.is_empty() {
            return self.fold(a, b, &ands, false);
        }
        if is_word(&self.toks[a], "NOT") {
            return Ok(Expr::Not(Box::new(self.expr(a + 1, b)?)));
        }
        // (A) = (B): equality of two boolean groups.
        if is_punct(&self.toks[a], "(") {
            let m = matching(&self.toks[..b], a)?;
            if m + 2 < b
                && is_punct(&self.toks[m + 1], "=")
                && is_punct(&self.toks[m + 2], "(")
                && matching(&self.toks[..b], m + 2)? == b - 1
            {
                let left = self.expr(a + 1, m)?;
                let right = self.expr(m + 3, b - 1)?;
                return Ok(Expr::Same(Box::new(left), Box::new(right)));
            }
        }
        self.leaf(a, b)
    }

    fn cond(&mut self, text: String) -> usize {
        self.leaves.push(text);
        self.leaves.len() - 1
    }

    fn leaf(&mut self, a: usize, b: usize) -> Result<Expr, String> {
        // X BETWEEN lo AND hi  becomes  (X >= lo) AND (X <= hi).
        let bt = self.top_level(a, b, "BETWEEN");
        if bt.len() == 1 && bt[0] > a && !is_word(&self.toks[bt[0] - 1], "NOT") {
            let and = self.top_level(a, b, "BETWEEN_AND");
            if and.len() == 1 && and[0] > bt[0] {
                let operand = self.txt(a, bt[0]);
                let lo = self.txt(bt[0] + 1, and[0]);
                let hi = self.txt(and[0] + 1, b);
                let lo_cond = self.cond(format!("({operand}) >= ({lo})"));
                let hi_cond = self.cond(format!("({operand}) <= ({hi})"));
                self.betweens.push(BetweenGroup { lo_cond, hi_cond, operand, lo, hi });
                return Ok(Expr::And(Box::new(Expr::Cond(lo_cond)), Box::new(Expr::Cond(hi_cond))));
            }
        }
        // X IN (m1, m2, ...)  becomes  (X = m1) OR (X = m2) OR ...
        let ins = self.top_level(a, b, "IN");
        if ins.len() == 1
            && ins[0] > a
            && !is_word(&self.toks[ins[0] - 1], "NOT")
            && ins[0] + 1 < b
            && is_punct(&self.toks[ins[0] + 1], "(")
            && matching(&self.toks[..b], ins[0] + 1)? == b - 1
            && !(ins[0] + 2..b - 1).any(|i| is_word(&self.toks[i], "SELECT"))
        {
            let operand = self.txt(a, ins[0]);
            let mut members = Vec::new();
            let mut start = ins[0] + 2;
            let mut depth = 0i32;
            for i in ins[0] + 2..b {
                let t = &self.toks[i];
                let at_end = i == b - 1;
                if !at_end && is_punct(t, "(") {
                    depth += 1;
                } else if !at_end && is_punct(t, ")") {
                    depth -= 1;
                } else if at_end || (depth == 0 && is_punct(t, ",")) {
                    members.push(self.txt(start, i));
                    start = i + 1;
                }
            }
            if members.len() < 2 {
                return Err(format!("IN list with fewer than two members: {}", self.txt(a, b)));
            }
            let mut group = Vec::new();
            let mut acc: Option<Expr> = None;
            for m in members {
                let c = self.cond(format!("({operand}) = ({m})"));
                group.push((c, m));
                acc = Some(match acc {
                    None => Expr::Cond(c),
                    Some(left) => Expr::Or(Box::new(left), Box::new(Expr::Cond(c))),
                });
            }
            self.ins.push(InGroup { operand, members: group });
            return acc.ok_or_else(|| "empty IN".to_string());
        }
        let text = self.txt(a, b);
        let c = self.cond(text);
        Ok(Expr::Cond(c))
    }
}

/// Column names of `columns` that the expression mentions. `NEW.` prefixes are ignored.
pub fn referenced_columns(expr: &str, columns: &[String]) -> Result<Vec<String>, String> {
    let toks = lex(expr)?;
    let mut out: Vec<String> = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        if t.k != K::Word {
            continue;
        }
        if i + 1 < toks.len() && is_punct(&toks[i + 1], "(") {
            continue;
        }
        let bare = t.text.strip_prefix("NEW.").unwrap_or(&t.text);
        if columns.iter().any(|c| c == bare) && !out.iter().any(|c| c == bare) {
            out.push(bare.to_string());
        }
    }
    Ok(out)
}
