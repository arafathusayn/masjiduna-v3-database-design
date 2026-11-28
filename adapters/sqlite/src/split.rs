// SPDX-License-Identifier: AGPL-3.0-only
//! Splits a migration file into statements.
//!
//! A statement ends at a `;` outside strings and parentheses. A `CREATE TRIGGER` statement
//! ends at the `;` after the `END` that closes its body (a `CASE ... END` inside the body does
//! not end it). Every token of the file belongs to exactly one statement; text after the last
//! `;` is an error. The runner executes each statement on its own with a call that fails when
//! the text holds more than one statement, so a splitting mistake cannot hide a statement.
use crate::sqltext::{is_punct, is_word, lex, Tok};

#[derive(Clone, Debug)]
pub struct Statement {
    /// The statement's text, from its first token to its `;`, comments inside included.
    pub text: String,
    /// The tokens of `text`, without the final `;`.
    pub toks: Vec<Tok>,
}

fn is_trigger(toks: &[Tok], start: usize) -> bool {
    if !is_word(&toks[start], "CREATE") {
        return false;
    }
    let mut i = start + 1;
    while i < toks.len() && (is_word(&toks[i], "TEMP") || is_word(&toks[i], "TEMPORARY")) {
        i += 1;
    }
    i < toks.len() && is_word(&toks[i], "TRIGGER")
}

pub fn split(sql: &str) -> Result<Vec<Statement>, String> {
    let toks = lex(sql)?;
    let mut out = Vec::new();
    let mut start = 0usize;
    while start < toks.len() {
        if is_punct(&toks[start], ";") {
            return Err(format!("empty statement at byte {}", toks[start].s));
        }
        let end = if is_trigger(&toks, start) {
            let begin = (start..toks.len())
                .find(|&i| is_word(&toks[i], "BEGIN"))
                .ok_or_else(|| format!("trigger at byte {} has no BEGIN", toks[start].s))?;
            let mut case_depth = 0usize;
            let mut found = None;
            for i in begin + 1..toks.len() {
                if is_word(&toks[i], "CASE") {
                    case_depth += 1;
                } else if is_word(&toks[i], "END") {
                    if case_depth > 0 {
                        case_depth -= 1;
                    } else {
                        found = Some(i);
                        break;
                    }
                }
            }
            let end_word = found.ok_or_else(|| format!("trigger at byte {} has no END", toks[start].s))?;
            if end_word + 1 >= toks.len() || !is_punct(&toks[end_word + 1], ";") {
                return Err(format!("trigger at byte {}: END is not followed by ';'", toks[start].s));
            }
            end_word + 1
        } else {
            let mut depth = 0i32;
            let mut found = None;
            for i in start..toks.len() {
                if is_punct(&toks[i], "(") {
                    depth += 1;
                } else if is_punct(&toks[i], ")") {
                    depth -= 1;
                } else if depth == 0 && is_punct(&toks[i], ";") {
                    found = Some(i);
                    break;
                }
            }
            found.ok_or_else(|| format!("statement at byte {} has no closing ';'", toks[start].s))?
        };
        let text = sql[toks[start].s..toks[end].e].to_string();
        let mut inner = lex(&text)?;
        if inner.last().map(|t| is_punct(t, ";")) != Some(true) {
            return Err(format!("statement at byte {} does not end with ';'", toks[start].s));
        }
        inner.pop();
        out.push(Statement { text, toks: inner });
        start = end + 1;
    }
    Ok(out)
}
