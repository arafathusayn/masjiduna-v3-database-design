//! The access decision: policies and attributes inserted through SQL, read by the policy loader,
//! decided by the verified `decide_exec`, and compared with a fixed scenario table. A scenario
//! table with expected decisions is an ordinary test. The status machines are tested in
//! `lifecycle_check.rs`.
use masjiduna_ports::access::{decide, Facts, PolicySource, Value};
use masjiduna_ports::ids::{ActorId, MosqueId};
use masjiduna_sqlite::access::SqlitePolicySource;
use rusqlite::Connection;

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

// ---------------------------------------------------------------------------------------
// Access decisions.
// ---------------------------------------------------------------------------------------
const NOW: i64 = 1_800_000_000_000;

struct Ask {
    actor: Option<&'static str>,
    verified: bool,
    mosque: Option<i64>,
    owner: Option<&'static str>,
    status: Option<&'static str>,
    channel: Option<&'static str>,
    token: Option<&'static [&'static str]>,
}

fn ask() -> Ask {
    Ask { actor: None, verified: false, mosque: None, owner: None, status: None, channel: Some("web"), token: None }
}

fn facts(source: &mut SqlitePolicySource<'_>, action: &str, a: &Ask) -> Result<Facts, String> {
    let mut f = Facts::new();
    if let Some(actor) = a.actor {
        let actor = ActorId(actor.to_string());
        f.set("actor_id", vec![Value::from(&actor)]);
        f.set("verified", if a.verified { vec![Value::Int(1)] } else { vec![] });
        source.assigned_subject(&actor, NOW, &mut f)?;
        source.steward_of(&actor, &mut f)?;
    }
    if let Some(m) = a.mosque {
        f.set("mosque_id", vec![Value::from(MosqueId(m))]);
    }
    if let Some(o) = a.owner {
        f.set("owner_actor_id", vec![Value::Text(o.to_string())]);
    }
    if let Some(s) = a.status {
        f.set("status", vec![Value::Text(s.to_string())]);
    }
    if let Some(c) = a.channel {
        f.set("channel", vec![Value::Text(c.to_string())]);
    }
    if let Some(t) = a.token {
        f.set("token_scope", t.iter().map(|s| Value::Text(s.to_string())).collect());
    }
    source.action_attributes(action, &mut f)?;
    Ok(f)
}

pub fn run_access(conn: &Connection) -> Result<usize, String> {
    conn.execute_batch(
        "SAVEPOINT access;
         INSERT INTO identity_actor (id, kind, created_at) VALUES
           ('user-1', 'user', 1000), ('user-2', 'user', 1000), ('steward-1', 'user', 1000),
           ('admin-1', 'user', 1000), ('susp-1', 'user', 1000);
         INSERT INTO stewardship_grant (id, actor_id, mosque_id) VALUES
           ('00000000-0000-7000-8000-00000000000a', 'steward-1', 1),
           ('00000000-0000-7000-8000-00000000000b', 'susp-1', 1);
         INSERT INTO access_subject_attribute (actor_id, attribute, value, granted_at, reason) VALUES
           ('admin-1', 'platform_role', 'super_admin', 1000, 'test'),
           ('susp-1', 'suspended', 1, 1000, 'test');
         -- A retired permit and a permit that is not yet valid.
         INSERT INTO access_policy (id, code, version, effect, description, created_at) VALUES
           (9101, 'probe.retired', 1, 'permit', 'retired', 1000);
         INSERT INTO access_policy_action (policy_id, action) VALUES (9101, 'community.event.create');
         INSERT INTO access_policy_retirement (policy_id, retired_at, reason) VALUES (9101, 2000, 'test');
         INSERT INTO access_policy (id, code, version, effect, description, valid_from, created_at) VALUES
           (9102, 'probe.later', 1, 'permit', 'later', 1800000500000, 1000);
         INSERT INTO access_policy_action (policy_id, action) VALUES (9102, 'community.event.update');
         -- Two actions added after launch: one that does not say whether it needs an account
         -- (account_required NULL) and one that does. Policy 9 is not changed for them.
         INSERT INTO access_action (code, resource_type, label) VALUES ('community.event.rsvp', 'community.event', 'Reply to an event');
         INSERT INTO access_action (code, resource_type, label, account_required) VALUES ('community.event.report', 'community.event', 'Report an event', 1);
         INSERT INTO access_policy (id, code, version, effect, description, created_at) VALUES
           (9103, 'probe.new_actions', 1, 'permit', 'new actions', 1000);
         INSERT INTO access_policy_action (policy_id, action) VALUES (9103, 'community.event.rsvp'), (9103, 'community.event.report');",
    )
    .map_err(e)?;
    let result = (|| -> Result<usize, String> {
        let mut source = SqlitePolicySource { conn };
        let mut loaded = source.policies()?;
        let user = |a: &'static str| Ask { actor: Some(a), ..ask() };
        let scenarios: Vec<(&str, &str, Ask, i64, bool)> = vec![
            ("guest reads public data", "directory.mosque.read_public", ask(), NOW, true),
            ("guest changes a profile", "identity.profile.update", Ask { owner: Some("user-1"), ..ask() }, NOW, false),
            ("actor changes own profile", "identity.profile.update", Ask { owner: Some("user-1"), ..user("user-1") }, NOW, true),
            ("actor changes another profile", "identity.profile.update", Ask { owner: Some("user-2"), ..user("user-1") }, NOW, false),
            ("steward edits own mosque", "directory.mosque.update", Ask { mosque: Some(1), ..user("steward-1") }, NOW, true),
            ("steward edits another mosque", "directory.mosque.update", Ask { mosque: Some(2), ..user("steward-1") }, NOW, false),
            ("super admin approves a mosque", "directory.mosque.approve", Ask { mosque: Some(2), ..user("admin-1") }, NOW, true),
            ("plain actor approves a mosque", "directory.mosque.approve", Ask { mosque: Some(2), ..user("user-1") }, NOW, false),
            ("suspended steward edits own mosque", "directory.mosque.update", Ask { mosque: Some(1), ..user("susp-1") }, NOW, false),
            ("retired permit policy", "community.event.create", user("user-1"), NOW, false),
            ("policy before its validity", "community.event.update", user("user-1"), NOW, false),
            ("policy inside its validity", "community.event.update", user("user-1"), 1_800_000_600_000, true),
            ("unknown channel", "directory.mosque.update", Ask { mosque: Some(1), channel: None, ..user("steward-1") }, NOW, false),
            ("verified actor creates a mosque", "directory.mosque.create", Ask { verified: true, ..user("user-1") }, NOW, true),
            ("unverified actor creates a mosque", "directory.mosque.create", user("user-1"), NOW, false),
            (
                "MCP token with the needed scope",
                "community.follow.create",
                Ask { owner: Some("user-1"), channel: Some("mcp"), token: Some(&["community:follow"]), ..user("user-1") },
                NOW,
                true,
            ),
            (
                "MCP token without the needed scope",
                "community.follow.create",
                Ask { owner: Some("user-1"), channel: Some("mcp"), token: Some(&["directory:read"]), ..user("user-1") },
                NOW,
                false,
            ),
            ("MCP with no token", "community.follow.create", Ask { owner: Some("user-1"), channel: Some("mcp"), ..user("user-1") }, NOW, false),
            ("guest on the public MCP endpoint", "directory.mosque.read_public", Ask { channel: Some("mcp_public"), ..ask() }, NOW, true),
            ("action that no policy names", "stewardship.request.create", user("user-1"), NOW, false),
            ("suspended actor reads public data", "directory.mosque.read_public", user("susp-1"), NOW, true),
            ("new action, account need not stated: plain actor", "community.event.rsvp", user("user-1"), NOW, true),
            ("new action, account need not stated: suspended actor", "community.event.rsvp", user("susp-1"), NOW, false),
            ("new action that needs an account: plain actor", "community.event.report", user("user-1"), NOW, true),
            ("new action that needs an account: suspended actor", "community.event.report", user("susp-1"), NOW, false),
        ];
        for (name, action, a, now, want) in &scenarios {
            let f = facts(&mut source, action, a)?;
            let d = decide(&mut loaded, action, *now, &f)?;
            if d.permit != *want {
                return Err(format!(
                    "scenario `{name}`: expected {}, decided {} ({}, policy {:?})",
                    if *want { "permit" } else { "deny" },
                    if d.permit { "permit" } else { "deny" },
                    d.reason,
                    d.policy_id
                ));
            }
        }
        Ok(scenarios.len())
    })();
    conn.execute_batch("ROLLBACK TO access; RELEASE access").map_err(e)?;
    result
}
