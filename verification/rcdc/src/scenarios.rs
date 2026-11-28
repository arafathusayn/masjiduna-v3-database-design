//! The access decision: policies and attributes inserted through SQL, read by the policy loader,
//! decided by the verified `decide_exec`, and compared with a fixed scenario table. A scenario
//! table with expected decisions is an ordinary test. The status machines are tested in
//! `lifecycle_check.rs`.
use masjiduna_ports::access::{decide, guest, Facts, PolicySource, Value};
use masjiduna_ports::ids::{ActorId, MosqueId, Uuid};
use masjiduna_sqlite::access::SqlitePolicySource;
use rusqlite::Connection;

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

// ---------------------------------------------------------------------------------------
// Access decisions.
// ---------------------------------------------------------------------------------------
const NOW: i64 = 1_800_000_000_000;

/// A test identifier: kind 5 for actors, 6 for mosques, 7 for the rows of this test.
fn id(kind: u8, n: u8) -> Uuid {
    Uuid([0, 0, 0, 0, 0, 0, 0x70, 0, 0x80, 0, 0, kind, 0, 0, 0, n])
}
fn hex(u: Uuid) -> String {
    format!("X'{}'", u.0.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

// The actors of the scenarios.
const USER1: u8 = 1;
const USER2: u8 = 2;
const STEWARD: u8 = 3;
const ADMIN: u8 = 4;
const SUSPENDED: u8 = 5;
/// An actor whose erasure has run: erased_at is set and the rows are released.
const GONE: u8 = 6;
/// An actor that has no row in this cell.
const ABSENT: u8 = 7;
/// A stub: a person whose home is the other cell, with an actor row and a residency row here.
/// The home cell holds the person's roles, suspension and tokens.
const STUB: u8 = 8;

struct Ask {
    actor: Option<u8>,
    verified: bool,
    mosque: Option<u8>,
    owner: Option<u8>,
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
        let actor = ActorId(id(5, actor));
        f.set("actor_id", vec![Value::from(&actor)]);
        f.set("verified", if a.verified { vec![Value::Int(1)] } else { vec![] });
        source.assigned_subject(&actor, NOW, &mut f)?;
        source.steward_of(&actor, &mut f)?;
    } else {
        guest(&mut f);
    }
    if let Some(m) = a.mosque {
        f.set("mosque_id", vec![Value::from(MosqueId(id(6, m)))]);
    }
    if let Some(o) = a.owner {
        f.set("owner_actor_id", vec![Value::from(&ActorId(id(5, o)))]);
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
    let (u1, u2, st, ad, su, gone) = (hex(id(5, 1)), hex(id(5, 2)), hex(id(5, 3)), hex(id(5, 4)), hex(id(5, 5)), hex(id(5, 6)));
    let stub = hex(id(5, STUB));
    let (m1, sys) = (hex(id(6, 1)), "X'00000000000070008000000000000002'");
    let (p1, p2, p3) = (hex(id(7, 1)), hex(id(7, 2)), hex(id(7, 3)));
    let (g1, g2, g3) = (hex(id(7, 11)), hex(id(7, 12)), hex(id(7, 13)));
    let (a1, a2) = (hex(id(7, 21)), hex(id(7, 22)));
    conn.execute_batch(&format!(
        "SAVEPOINT access;
         INSERT INTO identity_actor (id, kind) VALUES ({u1}, 'user'), ({u2}, 'user'), ({st}, 'user'), ({ad}, 'user'), ({su}, 'user');
         INSERT INTO identity_actor (id, kind, erased_at) VALUES ({gone}, 'user', 1000);
         INSERT INTO identity_actor (id, kind) VALUES ({stub}, 'user');
         INSERT INTO identity_actor_residency (actor_id, region, since) VALUES ({stub}, 'eu', 1000);
         INSERT INTO identity_actor_residency (actor_id, region, since) VALUES
           ({u1}, 'bd', 1000), ({u2}, 'bd', 1000), ({st}, 'bd', 1000), ({ad}, 'bd', 1000), ({su}, 'bd', 1000);
         INSERT INTO stewardship_grant (id, actor_id, mosque_id) VALUES ({g1}, {st}, {m1}), ({g2}, {su}, {m1});
         -- The erased actor's grant was revoked first, as the order of an erasure requires.
         INSERT INTO stewardship_grant (id, actor_id, mosque_id, revoked_at, revoked_by) VALUES ({g3}, {gone}, {m1}, 900, {sys});
         INSERT INTO access_subject_attribute (id, actor_id, attribute, value, granted_at) VALUES
           ({a1}, {ad}, 'platform_role', 'super_admin', 1000),
           ({a2}, {su}, 'suspended', 1, 1000);
         -- A retired permit and a permit that is not yet valid.
         INSERT INTO access_policy (id, code, version, effect, description, created_at, created_by) VALUES
           ({p1}, 'probe.retired', 1, 'permit', 'retired', 1000, {sys});
         INSERT INTO access_policy_action (policy_id, action) VALUES ({p1}, 'community.event.create');
         INSERT INTO access_policy_retirement (policy_id, retired_at, reason, retired_by) VALUES ({p1}, 2000, 'test', {sys});
         INSERT INTO access_policy (id, code, version, effect, description, valid_from, created_at, created_by) VALUES
           ({p2}, 'probe.later', 1, 'permit', 'later', 1800000500000, 1000, {sys});
         INSERT INTO access_policy_action (policy_id, action) VALUES ({p2}, 'community.event.update');
         -- Two actions added after launch: one that does not say whether it needs an account
         -- (account_required NULL) and one that does. Policy 9 is not changed for them.
         INSERT INTO access_action (code, resource_type, label) VALUES ('community.event.rsvp', 'community.event', 'Reply to an event');
         INSERT INTO access_action (code, resource_type, label, account_required) VALUES ('community.event.report', 'community.event', 'Report an event', 1);
         INSERT INTO access_policy (id, code, version, effect, description, created_at, created_by) VALUES
           ({p3}, 'probe.new_actions', 1, 'permit', 'new actions', 1000, {sys});
         INSERT INTO access_policy_action (policy_id, action) VALUES ({p3}, 'community.event.rsvp'), ({p3}, 'community.event.report');"
    ))
    .map_err(e)?;
    let result = (|| -> Result<usize, String> {
        let mut source = SqlitePolicySource { conn };
        let mut loaded = source.policies()?;
        let user = |a: u8| Ask { actor: Some(a), ..ask() };
        let scenarios: Vec<(&str, &str, Ask, i64, bool)> = vec![
            ("guest reads public data", "directory.mosque.read_public", ask(), NOW, true),
            ("guest changes a profile", "identity.profile.update", Ask { owner: Some(USER1), ..ask() }, NOW, false),
            ("actor changes own profile", "identity.profile.update", Ask { owner: Some(USER1), ..user(USER1) }, NOW, true),
            ("actor changes another profile", "identity.profile.update", Ask { owner: Some(USER2), ..user(USER1) }, NOW, false),
            ("steward edits own mosque", "directory.mosque.update", Ask { mosque: Some(1), ..user(STEWARD) }, NOW, true),
            ("steward edits another mosque", "directory.mosque.update", Ask { mosque: Some(2), ..user(STEWARD) }, NOW, false),
            ("super admin approves a mosque", "directory.mosque.approve", Ask { mosque: Some(2), ..user(ADMIN) }, NOW, true),
            ("plain actor approves a mosque", "directory.mosque.approve", Ask { mosque: Some(2), ..user(USER1) }, NOW, false),
            ("suspended steward edits own mosque", "directory.mosque.update", Ask { mosque: Some(1), ..user(SUSPENDED) }, NOW, false),
            ("retired permit policy", "community.event.create", user(USER1), NOW, false),
            ("policy before its validity", "community.event.update", user(USER1), NOW, false),
            ("policy inside its validity", "community.event.update", user(USER1), 1_800_000_600_000, true),
            ("unknown channel", "directory.mosque.update", Ask { mosque: Some(1), channel: None, ..user(STEWARD) }, NOW, false),
            ("verified actor creates a mosque", "directory.mosque.create", Ask { verified: true, ..user(USER1) }, NOW, true),
            ("unverified actor creates a mosque", "directory.mosque.create", user(USER1), NOW, false),
            (
                "MCP token with the needed scope",
                "community.follow.create",
                Ask { owner: Some(USER1), channel: Some("mcp"), token: Some(&["community:follow"]), ..user(USER1) },
                NOW,
                true,
            ),
            (
                "MCP token without the needed scope",
                "community.follow.create",
                Ask { owner: Some(USER1), channel: Some("mcp"), token: Some(&["directory:read"]), ..user(USER1) },
                NOW,
                false,
            ),
            ("MCP with no token", "community.follow.create", Ask { owner: Some(USER1), channel: Some("mcp"), ..user(USER1) }, NOW, false),
            ("guest on the public MCP endpoint", "directory.mosque.read_public", Ask { channel: Some("mcp_public"), ..ask() }, NOW, true),
            ("action that no policy names", "stewardship.request.create", user(USER1), NOW, false),
            ("suspended actor reads public data", "directory.mosque.read_public", user(SUSPENDED), NOW, true),
            ("new action, account need not stated: plain actor", "community.event.rsvp", user(USER1), NOW, true),
            ("new action, account need not stated: suspended actor", "community.event.rsvp", user(SUSPENDED), NOW, false),
            ("new action that needs an account: plain actor", "community.event.report", user(USER1), NOW, true),
            ("new action that needs an account: suspended actor", "community.event.report", user(SUSPENDED), NOW, false),
            // The erased-actor deny (policy 11), and an actor this cell does not hold.
            ("erased actor reads public data", "directory.mosque.read_public", user(GONE), NOW, false),
            ("erased actor changes the profile it owned", "identity.profile.update", Ask { owner: Some(GONE), ..user(GONE) }, NOW, false),
            ("erased actor follows a mosque", "community.follow.create", Ask { owner: Some(GONE), ..user(GONE) }, NOW, false),
            ("erased actor edits the mosque it stewarded", "directory.mosque.update", Ask { mosque: Some(1), ..user(GONE) }, NOW, false),
            ("actor with no row in this cell reads public data", "directory.mosque.read_public", user(ABSENT), NOW, false),
            // Regions. A public read abroad goes as a guest; a write, or a read that needs to
            // know who asks, needs a stub here first (and the home cell's presence row before it).
            ("visitor from another cell reads public data as a guest", "directory.mosque.read_public", ask(), NOW, true),
            ("visitor with no stub here follows a mosque", "community.follow.create", Ask { owner: Some(ABSENT), ..user(ABSENT) }, NOW, false),
            ("visitor as a guest follows a mosque", "community.follow.create", Ask { owner: Some(ABSENT), ..ask() }, NOW, false),
            ("stub follows a mosque of this cell", "community.follow.create", Ask { owner: Some(STUB), ..user(STUB) }, NOW, true),
            ("stub reads public data", "directory.mosque.read_public", user(STUB), NOW, true),
            // The MCP guest keeps its channel and scopes, so policy 10 applies to it.
            ("MCP guest with the scope reads public data", "directory.mosque.read_public", Ask { channel: Some("mcp"), token: Some(&["directory:read"]), ..ask() }, NOW, true),
            ("MCP guest without the scope reads public data", "directory.mosque.read_public", Ask { channel: Some("mcp"), token: Some(&["community:follow"]), ..ask() }, NOW, false),
            ("MCP guest with no token reads public data", "directory.mosque.read_public", Ask { channel: Some("mcp"), ..ask() }, NOW, false),
            // A token is checked in the home cell; this cell gets its scopes from the front door.
            (
                "stub with a home-cell token that has the scope",
                "community.follow.create",
                Ask { owner: Some(STUB), channel: Some("mcp"), token: Some(&["community:follow"]), ..user(STUB) },
                NOW,
                true,
            ),
            (
                "stub with a home-cell token that lacks the scope",
                "community.follow.create",
                Ask { owner: Some(STUB), channel: Some("mcp"), token: Some(&["directory:read"]), ..user(STUB) },
                NOW,
                false,
            ),
            // A role given in the home cell does not reach this cell.
            ("stub with a home-cell super admin role approves a mosque here", "directory.mosque.approve", Ask { mosque: Some(2), ..user(STUB) }, NOW, false),
            // A known limit, recorded as it is: a suspension set in the home cell is not here,
            // so the stub's write is permitted. Open decision in database-design.md.
            ("stub suspended in its home cell follows a mosque here (fails open)", "community.follow.create", Ask { owner: Some(STUB), ..user(STUB) }, NOW, true),
        ];
        // The derived home region: the other cell for the stub, here for a resident, known
        // empty for an erased actor (no residency), unknown for an actor this cell does not hold.
        let homes: [(u8, Option<Vec<Value>>); 4] = [
            (STUB, Some(vec![Value::Text("eu".into())])),
            (USER1, Some(vec![Value::Text("bd".into())])),
            (GONE, Some(vec![])),
            (ABSENT, None),
        ];
        for (who, want) in &homes {
            let f = facts(&mut source, "directory.mosque.read_public", &user(*who))?;
            if f.get("home_region") != want.as_ref() {
                return Err(format!("home_region of actor {who}: expected {want:?}, got {:?}", f.get("home_region")));
            }
        }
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
