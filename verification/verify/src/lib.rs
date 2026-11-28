// SPDX-License-Identifier: AGPL-3.0-only
//! The SCXML generator. It writes each lifecycle of `masjiduna_core::lifecycles` as a W3C SCXML
//! 1.0 file in this design's subset: `scxml`, `state`, `final`, `transition`. A state with no
//! move out is a `<final>`; the core decides that with the verified `is_final_exec`.
#![forbid(unsafe_code)]

use masjiduna_core::lifecycle::is_final_exec;
use masjiduna_core::lifecycles::Lifecycle;

pub const STATECHARTS: &str = "statecharts";

/// The file name of a lifecycle's statechart.
pub fn file_name(lc: Lifecycle) -> String {
    format!("{}.scxml", lc.code())
}

/// The full text of a lifecycle's statechart.
pub fn generate(lc: Lifecycle) -> Result<String, String> {
    let m = lc.machine();
    let state = |i: usize| lc.state_code(i).ok_or_else(|| format!("{}: state {i} has no code", lc.code()));
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<!-- Generated from core/src/lifecycles.rs by the statecharts program. Do not edit by hand. -->\n");
    out.push_str(&format!("<!-- Governs {}.{}. Moves: {}. -->\n", lc.table(), lc.column(), lc.source()));
    out.push_str(&format!("<scxml xmlns=\"http://www.w3.org/2005/07/scxml\" version=\"1.0\" initial=\"{}\">\n", state(m.initial)?));
    for s in 0..m.states {
        if is_final_exec(&m, s) {
            out.push_str(&format!("  <final id=\"{}\"/>\n", state(s)?));
            continue;
        }
        out.push_str(&format!("  <state id=\"{}\">\n", state(s)?));
        for mv in m.moves.iter().filter(|mv| mv.from == s) {
            let event = lc.event_code(mv.event).ok_or_else(|| format!("{}: event {} has no code", lc.code(), mv.event))?;
            out.push_str(&format!("    <transition event=\"{event}\" target=\"{}\"/>\n", state(mv.to)?));
        }
        out.push_str("  </state>\n");
    }
    out.push_str("</scxml>\n");
    Ok(out)
}
