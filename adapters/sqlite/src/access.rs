// SPDX-License-Identifier: AGPL-3.0-only
//! The policy source port for SQLite: reads the access policies and the stored attributes.
//!
//! This is ordinary Rust. Verus does not check it. It decides nothing: the decision is
//! `masjiduna_ports::access::decide`, which hands the policies and the request to the verified
//! `masjiduna_core::abac::decide_exec`.
use masjiduna_core::abac::{Cond, Effect, Op, Policy, Right};
use masjiduna_ports::access::PolicySource;
pub use masjiduna_ports::access::{decide, Decision, Facts, PolicySet, Value};
use masjiduna_ports::ids::{ActorId, PolicyId, Uuid};
use rusqlite::types::ValueRef;
use rusqlite::Connection;
use std::collections::HashMap;

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

fn sql_value(v: ValueRef<'_>, what: &str) -> Result<Value, String> {
    match v {
        ValueRef::Integer(i) => Ok(Value::Int(i)),
        ValueRef::Text(t) => Ok(Value::Text(String::from_utf8_lossy(t).to_string())),
        ValueRef::Blob(b) => Uuid::from_slice(b).map(Value::Id).ok_or_else(|| format!("{what}: a blob value must be a 16-byte identifier")),
        other => Err(format!("{what}: a value must be an integer or a text, found {other:?}")),
    }
}

/// Reads every policy, with its actions, its conditions and whether it is retired.
pub fn load(conn: &Connection) -> Result<PolicySet, String> {
    let mut attrs = HashMap::new();
    let mut st = conn.prepare("SELECT code FROM access_attribute ORDER BY code").map_err(e)?;
    let codes: Vec<String> = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    for (i, c) in codes.into_iter().enumerate() {
        attrs.insert(c, i);
    }
    let mut actions = HashMap::new();
    let mut st = conn.prepare("SELECT code FROM access_action ORDER BY code").map_err(e)?;
    let codes: Vec<String> = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    for (i, c) in codes.into_iter().enumerate() {
        actions.insert(c, i as u64 + 1);
    }
    let mut l = PolicySet::new(attrs, actions);
    let mut st = conn
        .prepare(
            "SELECT p.id, p.effect, p.all_actions, p.valid_from, p.valid_until, \
                    EXISTS (SELECT 1 FROM access_policy_retirement r WHERE r.policy_id = p.id) \
             FROM access_policy p ORDER BY p.id",
        )
        .map_err(e)?;
    let rows: Vec<(Vec<u8>, String, i64, Option<i64>, Option<i64>, i64)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
        .map_err(e)?
        .collect::<Result<_, _>>()
        .map_err(e)?;
    for (number, (id_bytes, effect, all, from, until, retired)) in rows.into_iter().enumerate() {
        let id = Uuid::from_slice(&id_bytes).ok_or("a policy id is not 16 bytes")?;
        let id_text = id.to_text();
        let effect = match effect.as_str() {
            "permit" => Effect::Permit,
            "deny" => Effect::Deny,
            other => return Err(format!("policy {id_text}: unknown effect {other}")),
        };
        let mut st = conn.prepare("SELECT action FROM access_policy_action WHERE policy_id = ?1 ORDER BY action").map_err(e)?;
        let names: Vec<String> = st.query_map([&id.0[..]], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
        let mut actions = Vec::new();
        for n in names {
            actions.push(*l.actions.get(&n).ok_or_else(|| format!("policy {id_text}: unknown action {n}"))?);
        }
        let mut st = conn
            .prepare("SELECT left_attribute, operator, right_attribute, right_value FROM access_policy_condition WHERE policy_id = ?1 ORDER BY position")
            .map_err(e)?;
        let mut q = st.query([&id.0[..]]).map_err(e)?;
        let mut conds = Vec::new();
        while let Some(r) = q.next().map_err(e)? {
            let left: String = r.get(0).map_err(e)?;
            let op: String = r.get(1).map_err(e)?;
            let right_attr: Option<String> = r.get(2).map_err(e)?;
            let right_value = r.get_ref(3).map_err(e)?;
            let op = match op.as_str() {
                "eq" => Op::Eq,
                "ne" => Op::Ne,
                "lt" => Op::Lt,
                "le" => Op::Le,
                "gt" => Op::Gt,
                "ge" => Op::Ge,
                "present" => Op::Present,
                "absent" => Op::Absent,
                other => return Err(format!("policy {id_text}: unknown operator {other}")),
            };
            let right = match (right_attr, right_value) {
                (Some(a), _) => Right::Attr(*l.attrs.get(&a).ok_or_else(|| format!("policy {id_text}: unknown attribute {a}"))?),
                (None, ValueRef::Null) => Right::Nothing,
                (None, v) => {
                    let v = sql_value(v, &format!("policy {id_text}"))?;
                    Right::Value(l.val(&v))
                }
            };
            let left = *l.attrs.get(&left).ok_or_else(|| format!("policy {id_text}: unknown attribute {left}"))?;
            conds.push(Cond { left, op, right });
        }
        l.policies.push(Policy {
            id: number as u64,
            effect,
            all_actions: all == 1,
            actions,
            conds,
            valid_from: from,
            valid_until: until,
            retired: retired == 1,
        });
        l.policy_ids.push(PolicyId(id));
    }
    Ok(l)
}

/// The assigned subject attributes of an actor that are in force at `now`. Every assigned
/// subject attribute becomes known: an actor with no row for it has a known empty list.
pub fn assigned_subject(conn: &Connection, actor: &ActorId, now: i64, facts: &mut Facts) -> Result<(), String> {
    let mut st = conn.prepare("SELECT code FROM access_attribute WHERE holder = 'subject' AND source = 'assigned' ORDER BY code").map_err(e)?;
    let codes: Vec<String> = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    for c in codes {
        let mut st = conn
            .prepare(
                "SELECT value FROM access_subject_attribute WHERE actor_id = ?1 AND attribute = ?2 AND revoked_at IS NULL \
                 AND (valid_from IS NULL OR valid_from <= ?3) AND (valid_until IS NULL OR ?3 < valid_until) ORDER BY id",
            )
            .map_err(e)?;
        let mut q = st.query(rusqlite::params![&actor.0 .0[..], c, now]).map_err(e)?;
        let mut vals = Vec::new();
        while let Some(r) = q.next().map_err(e)? {
            vals.push(sql_value(r.get_ref(0).map_err(e)?, &c)?);
        }
        facts.set(&c, vals);
    }
    Ok(())
}

/// actor_erased: [1] when the actor's erased_at is set, a known empty list when the actor row
/// exists and is not erased. With no actor row it stays unknown, so the erased-actor deny applies
/// (fail closed): a cell never decides for an actor it does not hold.
pub fn derived_erased(conn: &Connection, actor: &ActorId, facts: &mut Facts) -> Result<(), String> {
    let mut st = conn.prepare("SELECT erased_at IS NOT NULL FROM identity_actor WHERE id = ?1").map_err(e)?;
    let mut q = st.query([&actor.0 .0[..]]).map_err(e)?;
    if let Some(r) = q.next().map_err(e)? {
        let erased: i64 = r.get(0).map_err(e)?;
        facts.set("actor_erased", if erased == 1 { vec![Value::Int(1)] } else { vec![] });
    }
    Ok(())
}

/// home_region: the region of the actor's current residency row. A known empty list when the
/// actor row exists with no current residency (an erased actor); unknown with no actor row.
pub fn derived_home(conn: &Connection, actor: &ActorId, facts: &mut Facts) -> Result<(), String> {
    let held: i64 = conn.query_row("SELECT count(*) FROM identity_actor WHERE id = ?1", [&actor.0 .0[..]], |r| r.get(0)).map_err(e)?;
    if held == 0 {
        return Ok(());
    }
    let mut st = conn.prepare("SELECT region FROM identity_actor_residency WHERE actor_id = ?1 AND until IS NULL").map_err(e)?;
    let regions: Vec<String> = st.query_map([&actor.0 .0[..]], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    facts.set("home_region", regions.into_iter().map(Value::Text).collect());
    Ok(())
}

/// steward_of_mosque: the mosques of the actor's grants that are not revoked.
pub fn derived_steward(conn: &Connection, actor: &ActorId, facts: &mut Facts) -> Result<(), String> {
    let mut st = conn.prepare("SELECT mosque_id FROM stewardship_grant WHERE actor_id = ?1 AND revoked_at IS NULL ORDER BY mosque_id").map_err(e)?;
    let ids: Vec<Vec<u8>> = st.query_map([&actor.0 .0[..]], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    let ids: Vec<Value> = ids.iter().map(|b| Uuid::from_slice(b).map(Value::Id).ok_or("a mosque id is not 16 bytes")).collect::<Result<_, _>>()?;
    facts.set("steward_of_mosque", ids);
    Ok(())
}

/// cell_region: the region of this cell's one `platform_cell` row; unknown with no row.
pub fn derived_cell(conn: &Connection, facts: &mut Facts) -> Result<(), String> {
    let mut st = conn.prepare("SELECT region FROM platform_cell").map_err(e)?;
    let regions: Vec<String> = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    if !regions.is_empty() {
        facts.set("cell_region", regions.into_iter().map(Value::Text).collect());
    }
    Ok(())
}

/// required_scope: the scopes whose mapping to the action is not retired.
/// account_required: `access_action.account_required`; a NULL leaves it unknown.
pub fn derived_action(conn: &Connection, action: &str, facts: &mut Facts) -> Result<(), String> {
    let mut st = conn.prepare("SELECT scope FROM mcp_scope_action WHERE action = ?1 AND retired_at IS NULL ORDER BY scope").map_err(e)?;
    let scopes: Vec<String> = st.query_map([action], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)?;
    facts.set("required_scope", scopes.into_iter().map(Value::Text).collect());
    let mut st = conn.prepare("SELECT account_required FROM access_action WHERE code = ?1").map_err(e)?;
    let flag: Option<Option<i64>> = st.query_map([action], |r| r.get(0)).map_err(e)?.next().transpose().map_err(e)?;
    if let Some(Some(v)) = flag {
        facts.set("account_required", vec![Value::Int(v)]);
    }
    Ok(())
}

/// The policy source port over one connection.
pub struct SqlitePolicySource<'c> {
    pub conn: &'c Connection,
}

impl PolicySource for SqlitePolicySource<'_> {
    fn policies(&mut self) -> Result<PolicySet, String> {
        load(self.conn)
    }
    fn assigned_subject(&mut self, actor: &ActorId, now: i64, facts: &mut Facts) -> Result<(), String> {
        assigned_subject(self.conn, actor, now, facts)?;
        derived_erased(self.conn, actor, facts)?;
        derived_home(self.conn, actor, facts)
    }
    fn steward_of(&mut self, actor: &ActorId, facts: &mut Facts) -> Result<(), String> {
        derived_steward(self.conn, actor, facts)
    }
    fn action_attributes(&mut self, action: &str, facts: &mut Facts) -> Result<(), String> {
        derived_action(self.conn, action, facts)?;
        derived_cell(self.conn, facts)
    }
}
