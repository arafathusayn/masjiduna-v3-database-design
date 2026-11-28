// SPDX-License-Identifier: AGPL-3.0-only
//! The access decision, against the policy source port.
//!
//! `decide` builds the verified request from the policies and the facts and asks the verified
//! `masjiduna_core::abac::decide_exec`. It decides nothing itself. The application must call it
//! for every command and protected read, and must give it honest attributes; no proof covers that.
use crate::ids::{ActorId, MosqueId, PolicyId, Uuid};
use masjiduna_core::abac::{decide_exec, Attr, Outcome, Policy, Reason, Request, Val};
use std::collections::HashMap;

/// A value as the application supplies it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Int(i64),
    Text(String),
    /// One of our identifiers. It never equals a text, even the text of the same identifier.
    Id(Uuid),
}

impl From<&ActorId> for Value {
    fn from(a: &ActorId) -> Self {
        Value::Id(a.0)
    }
}

impl From<MosqueId> for Value {
    fn from(m: MosqueId) -> Self {
        Value::Id(m.0)
    }
}

/// The policies in force, and the numbering of attributes, actions and texts that they use.
pub struct PolicySet {
    pub policies: Vec<Policy>,
    pub policy_ids: Vec<PolicyId>,
    /// Attribute code to its index in a request.
    pub attrs: HashMap<String, usize>,
    /// Action code to its number in a policy.
    pub actions: HashMap<String, u64>,
    texts: HashMap<String, u64>,
    ids: HashMap<Uuid, u64>,
}

impl PolicySet {
    pub fn new(attrs: HashMap<String, usize>, actions: HashMap<String, u64>) -> Self {
        PolicySet { policies: Vec::new(), policy_ids: Vec::new(), attrs, actions, texts: HashMap::new(), ids: HashMap::new() }
    }

    fn next_number(&self) -> u64 {
        (self.texts.len() + self.ids.len()) as u64 + 1
    }

    fn text(&mut self, s: &str) -> u64 {
        let next = self.next_number();
        *self.texts.entry(s.to_string()).or_insert(next)
    }

    fn id(&mut self, u: Uuid) -> u64 {
        let next = self.next_number();
        *self.ids.entry(u).or_insert(next)
    }

    /// The verified form of a value. Texts are numbered; the same text always gets one number.
    pub fn val(&mut self, v: &Value) -> Val {
        match v {
            Value::Int(i) => Val::Int(*i),
            Value::Text(t) => Val::Text(self.text(t)),
            Value::Id(u) => Val::Text(self.id(*u)),
        }
    }

    pub fn attribute_count(&self) -> usize {
        self.attrs.len()
    }
}

/// The subject attributes of a request with no actor (a guest). A guest is not an erased actor,
/// so actor_erased is known and empty; every other subject attribute stays unknown.
pub fn guest(facts: &mut Facts) {
    facts.set("actor_erased", Vec::new());
}

/// The attributes of one request, by code. An attribute that is not set is unknown.
#[derive(Default, Clone)]
pub struct Facts {
    known: HashMap<String, Vec<Value>>,
}

impl Facts {
    pub fn new() -> Self {
        Self::default()
    }
    /// Sets an attribute to a known list of values. An empty list is known and empty.
    pub fn set(&mut self, code: &str, values: Vec<Value>) -> &mut Self {
        self.known.insert(code.to_string(), values);
        self
    }
    pub fn get(&self, code: &str) -> Option<&Vec<Value>> {
        self.known.get(code)
    }
}

/// Where the policies and the stored attributes come from.
pub trait PolicySource {
    /// Every policy, with its actions, its conditions and whether it is retired.
    fn policies(&mut self) -> Result<PolicySet, String>;
    /// The assigned subject attributes of an actor that are in force at `now`. Every assigned
    /// subject attribute becomes known: an actor with no row for it gets a known empty list.
    /// It also sets actor_erased, derived from identity_actor.erased_at; with no actor row in
    /// this cell actor_erased stays unknown, so the erased-actor deny applies.
    fn assigned_subject(&mut self, actor: &ActorId, now: i64, facts: &mut Facts) -> Result<(), String>;
    /// steward_of_mosque: the mosques of the actor's grants that are not revoked.
    fn steward_of(&mut self, actor: &ActorId, facts: &mut Facts) -> Result<(), String>;
    /// The derived attributes of the action: required_scope (the token scopes that cover it)
    /// and account_required (left unknown when the action does not say).
    fn action_attributes(&mut self, action: &str, facts: &mut Facts) -> Result<(), String>;
}

/// The decision, with the id of the deciding policy.
pub struct Decision {
    pub permit: bool,
    pub reason: &'static str,
    pub policy_id: Option<PolicyId>,
}

/// Builds the verified request and asks the verified `decide_exec`.
pub fn decide(set: &mut PolicySet, action: &str, now: i64, facts: &Facts) -> Result<Decision, String> {
    let action_n = *set.actions.get(action).ok_or_else(|| format!("unknown action {action}"))?;
    for code in facts.known.keys() {
        if !set.attrs.contains_key(code) {
            return Err(format!("unknown attribute {code}"));
        }
    }
    let mut by_index: Vec<(usize, String)> = set.attrs.iter().map(|(c, i)| (*i, c.clone())).collect();
    by_index.sort();
    let mut attrs = Vec::new();
    for (_, code) in by_index {
        match facts.get(&code) {
            None => attrs.push(Attr::Unknown),
            Some(vals) => {
                let vals = vals.clone();
                let v: Vec<Val> = vals.iter().map(|x| set.val(x)).collect();
                attrs.push(Attr::Known(v));
            }
        }
    }
    let req = Request { action: action_n, now, attrs };
    let out: Outcome = decide_exec(&set.policies, &req);
    let reason = match out.reason {
        Reason::PermitPolicy => "permit_policy",
        Reason::DenyPolicy => "deny_policy",
        Reason::NoPolicy => "no_policy",
    };
    Ok(Decision { permit: out.permit, reason, policy_id: out.policy.map(|i| set.policy_ids[i]) })
}
