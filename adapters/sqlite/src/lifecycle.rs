// SPDX-License-Identifier: AGPL-3.0-only
//! Reads the lifecycles from `platform_lifecycle`, `platform_lifecycle_state` and
//! `platform_lifecycle_transition`, and builds the core's `Machine` for each.
//!
//! State index `i` is the `i`-th state of the lifecycle in id order. Event index `e` is the
//! `e`-th distinct event name in transition id order. A row that names an unknown state is an
//! error, not a skipped row.
use masjiduna_core::lifecycle::{Machine, Move};
use rusqlite::Connection;

pub use masjiduna_ports::lifecycle::{path, LoadedLifecycle};
use masjiduna_ports::lifecycle::LifecycleSource;

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

pub fn load(conn: &Connection) -> Result<Vec<LoadedLifecycle>, String> {
    let mut stmt = conn.prepare("SELECT code, table_name, column_name FROM platform_lifecycle ORDER BY code").map_err(e)?;
    let heads: Vec<(String, String, String)> =
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let mut out = Vec::new();
    for (code, table, column) in heads {
        let mut st = conn.prepare("SELECT state, is_initial, is_final FROM platform_lifecycle_state WHERE lifecycle = ?1 ORDER BY id").map_err(e)?;
        let rows: Vec<(String, i64, i64)> =
            st.query_map([&code], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        let states: Vec<String> = rows.iter().map(|(s, _, _)| s.clone()).collect();
        let finals: Vec<bool> = rows.iter().map(|(_, _, f)| *f == 1).collect();
        let initials: Vec<usize> = rows.iter().enumerate().filter(|(_, (_, i, _))| *i == 1).map(|(k, _)| k).collect();
        let initial = match initials.as_slice() {
            [one] => *one,
            _ => return Err(format!("lifecycle {code} has {} initial states, not one", initials.len())),
        };
        let mut tr = conn
            .prepare("SELECT from_state, event, to_state FROM platform_lifecycle_transition WHERE lifecycle = ?1 ORDER BY id")
            .map_err(e)?;
        let moves: Vec<(String, String, String)> =
            tr.query_map([&code], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        let mut events: Vec<String> = Vec::new();
        let mut list = Vec::new();
        let index = |s: &str| states.iter().position(|x| x == s).ok_or_else(|| format!("lifecycle {code}: unknown state {s}"));
        for (f, ev, t) in &moves {
            let ei = match events.iter().position(|x| x == ev) {
                Some(i) => i,
                None => {
                    events.push(ev.clone());
                    events.len() - 1
                }
            };
            list.push(Move { from: index(f)?, event: ei, to: index(t)? });
        }
        out.push(LoadedLifecycle {
            code,
            table,
            column,
            machine: Machine { states: states.len(), initial, moves: list },
            states,
            events,
            finals,
        });
    }
    Ok(out)
}

/// The lifecycle source port over one connection.
pub struct SqliteLifecycleSource<'c> {
    pub conn: &'c Connection,
}

impl LifecycleSource for SqliteLifecycleSource<'_> {
    fn lifecycles(&mut self) -> Result<Vec<LoadedLifecycle>, String> {
        load(self.conn)
    }
}
