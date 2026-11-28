// SPDX-License-Identifier: AGPL-3.0-only
//! The lifecycle source port: the status machines as an adapter stores them.
use masjiduna_core::lifecycle::Machine;

pub struct LoadedLifecycle {
    pub code: String,
    pub table: String,
    pub column: String,
    /// State codes; index `i` is state `i` of `machine`.
    pub states: Vec<String>,
    /// Event names; index `e` is event `e` of `machine`.
    pub events: Vec<String>,
    /// The stored `is_final` flag of each state, by index.
    pub finals: Vec<bool>,
    pub machine: Machine,
}

pub trait LifecycleSource {
    fn lifecycles(&mut self) -> Result<Vec<LoadedLifecycle>, String>;
}

/// A shortest list of states from the initial state to `target`, by the moves of `m`
/// (breadth-first). None when no path exists.
pub fn path(m: &Machine, target: usize) -> Option<Vec<usize>> {
    if m.initial >= m.states || target >= m.states {
        return None;
    }
    let mut prev: Vec<Option<usize>> = vec![None; m.states];
    let mut seen = vec![false; m.states];
    let mut queue = std::collections::VecDeque::new();
    seen[m.initial] = true;
    queue.push_back(m.initial);
    while let Some(s) = queue.pop_front() {
        if s == target {
            let mut p = vec![s];
            let mut c = s;
            while let Some(q) = prev[c] {
                p.push(q);
                c = q;
            }
            p.reverse();
            return Some(p);
        }
        for mv in &m.moves {
            if mv.from == s && mv.to < m.states && !seen[mv.to] {
                seen[mv.to] = true;
                prev[mv.to] = Some(s);
                queue.push_back(mv.to);
            }
        }
    }
    None
}
