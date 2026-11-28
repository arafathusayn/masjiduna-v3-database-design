-- SPDX-License-Identifier: AGPL-3.0-only
-- Masjiduna database design: migration 0002, the launch access policies
-- INSERT statements only. Each policy is traced to the clause of the rewrite spec that grants
-- or forbids the action. They all need the owner's confirmation (database-design.md, section 13).
--
-- With no policy the decision is deny, so an action that no policy names is refused:
-- stewardship.request.create, community.event.create and community.event.update are named by
-- the spec but not permitted by its section 7.2 matrix. They stay denied until the owner decides.
--
-- The decision rule: deny if any deny policy applies; otherwise permit if any permit policy
-- applies; otherwise deny. A permit applies when all its conditions are TRUE. A deny applies
-- when none of its conditions is FALSE, so an unknown attribute makes a deny apply.

-- 1. Spec 7.2: "Read published public data | No account".
INSERT INTO access_policy (id, code, version, effect, description, created_at, created_by) VALUES
  (X'00000000000070008000000000010001', 'public.read', 1, 'permit', 'Anyone may read published public data.', 1764288000000, X'00000000000070008000000000000002');
INSERT INTO access_policy_action (policy_id, action) VALUES (X'00000000000070008000000000010001', 'directory.mosque.read_public');

-- 2. Spec 7.2: "Change a profile | Profile owner".
INSERT INTO access_policy (id, code, version, effect, description, created_at, created_by) VALUES
  (X'00000000000070008000000000010002', 'profile.owner', 1, 'permit', 'The owner of a profile may change it.', 1764288000000, X'00000000000070008000000000000002');
INSERT INTO access_policy_action (policy_id, action) VALUES (X'00000000000070008000000000010002', 'identity.profile.update');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_attribute) VALUES
  (X'00000000000070008000000000010002', 0, 'actor_id', 'eq', 'owner_actor_id');

-- 3. Spec 7.2: "Follow a mosque | Account owner".
INSERT INTO access_policy (id, code, version, effect, description, created_at, created_by) VALUES
  (X'00000000000070008000000000010003', 'follow.owner', 1, 'permit', 'An account owner may follow and unfollow mosques for that account.', 1764288000000, X'00000000000070008000000000000002');
INSERT INTO access_policy_action (policy_id, action) VALUES (X'00000000000070008000000000010003', 'community.follow.create'), (X'00000000000070008000000000010003', 'community.follow.delete');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_attribute) VALUES
  (X'00000000000070008000000000010003', 0, 'actor_id', 'eq', 'owner_actor_id');

-- 4. Spec 7.2: "Create or edit a review | Review owner".
INSERT INTO access_policy (id, code, version, effect, description, created_at, created_by) VALUES
  (X'00000000000070008000000000010004', 'review.owner', 1, 'permit', 'The owner of a review may create and edit it.', 1764288000000, X'00000000000070008000000000000002');
INSERT INTO access_policy_action (policy_id, action) VALUES (X'00000000000070008000000000010004', 'community.review.create'), (X'00000000000070008000000000010004', 'community.review.update');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_attribute) VALUES
  (X'00000000000070008000000000010004', 0, 'actor_id', 'eq', 'owner_actor_id');

-- 5. Spec 7.2: "Create a pending mosque | Verified user".
INSERT INTO access_policy (id, code, version, effect, description, created_at, created_by) VALUES
  (X'00000000000070008000000000010005', 'mosque.create.verified', 1, 'permit', 'A verified user may create a pending mosque.', 1764288000000, X'00000000000070008000000000000002');
INSERT INTO access_policy_action (policy_id, action) VALUES (X'00000000000070008000000000010005', 'directory.mosque.create');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_value) VALUES
  (X'00000000000070008000000000010005', 0, 'verified', 'eq', 1);

-- 6. Spec 7.2: "Edit an owned pending mosque | Submission owner or super admin" (owner part)
--    and "Upload draft media | Submission owner, assigned steward, or super admin" (owner part).
INSERT INTO access_policy (id, code, version, effect, description, created_at, created_by) VALUES
  (X'00000000000070008000000000010006', 'mosque.pending.owner', 1, 'permit', 'The submitter of a pending mosque may edit it and upload draft media for it.', 1764288000000, X'00000000000070008000000000000002');
INSERT INTO access_policy_action (policy_id, action) VALUES (X'00000000000070008000000000010006', 'directory.mosque.update_pending'), (X'00000000000070008000000000010006', 'media.asset.upload_draft');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_attribute) VALUES
  (X'00000000000070008000000000010006', 0, 'actor_id', 'eq', 'owner_actor_id');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_value) VALUES
  (X'00000000000070008000000000010006', 1, 'status', 'eq', 'pending');

-- 7. Spec 7.2: "Upload draft media", "Edit an approved mosque or schedule" and "Read private
--    mosque contacts", each "Assigned steward" (steward part).
INSERT INTO access_policy (id, code, version, effect, description, created_at, created_by) VALUES
  (X'00000000000070008000000000010007', 'mosque.steward', 1, 'permit', 'An assigned steward may edit the mosque and its schedule, upload draft media and read private contacts.', 1764288000000, X'00000000000070008000000000000002');
INSERT INTO access_policy_action (policy_id, action) VALUES
  (X'00000000000070008000000000010007', 'media.asset.upload_draft'), (X'00000000000070008000000000010007', 'directory.mosque.update'),
  (X'00000000000070008000000000010007', 'schedule.mosque_schedule.update'), (X'00000000000070008000000000010007', 'directory.mosque.read_private_contact');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_attribute) VALUES
  (X'00000000000070008000000000010007', 0, 'steward_of_mosque', 'eq', 'mosque_id');

-- 8. Spec 7.2: every "super admin" row. Spec 7.1: global roles are 'user' and 'super_admin'.
INSERT INTO access_policy (id, code, version, effect, description, created_at, created_by) VALUES
  (X'00000000000070008000000000010008', 'super_admin', 1, 'permit', 'A super admin may do what the permission matrix gives to super admins.', 1764288000000, X'00000000000070008000000000000002');
INSERT INTO access_policy_action (policy_id, action) VALUES
  (X'00000000000070008000000000010008', 'directory.mosque.update_pending'), (X'00000000000070008000000000010008', 'media.asset.upload_draft'), (X'00000000000070008000000000010008', 'directory.mosque.update'),
  (X'00000000000070008000000000010008', 'schedule.mosque_schedule.update'), (X'00000000000070008000000000010008', 'directory.mosque.read_private_contact'),
  (X'00000000000070008000000000010008', 'directory.mosque.approve'), (X'00000000000070008000000000010008', 'community.review.approve'),
  (X'00000000000070008000000000010008', 'stewardship.grant.create'), (X'00000000000070008000000000010008', 'stewardship.grant.revoke'), (X'00000000000070008000000000010008', 'season.season.update');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_value) VALUES
  (X'00000000000070008000000000010008', 0, 'platform_role', 'eq', 'super_admin');

-- 9. Spec 7.2: "A banned user cannot perform authenticated actions." It covers every action,
--    so an action added later is covered without a change here. It stays out of the way only
--    when the action's account_required is known to be 0 (the public read). An unknown
--    suspended attribute or an unknown account_required makes this deny apply.
INSERT INTO access_policy (id, code, version, effect, all_actions, description, created_at, created_by) VALUES
  (X'00000000000070008000000000010009', 'suspended.deny', 1, 'deny', 1, 'A suspended actor cannot perform actions that need an account.', 1764288000000, X'00000000000070008000000000000002');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator) VALUES
  (X'00000000000070008000000000010009', 0, 'suspended', 'present');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_value) VALUES
  (X'00000000000070008000000000010009', 1, 'account_required', 'eq', 1);

-- 10. Spec 13.3: "The effective permission is the token scope intersected with current domain
--     permission." On the authenticated MCP channel, deny an action that no token scope covers.
--     The anonymous endpoint /mcp/public uses the channel 'mcp_public', so this deny does not
--     apply there. An unknown token_scope makes this deny apply.
INSERT INTO access_policy (id, code, version, effect, all_actions, description, created_at, created_by) VALUES
  (X'0000000000007000800000000001000a', 'mcp.token_scope', 1, 'deny', 1, 'On the MCP channel, the token scope must cover the action.', 1764288000000, X'00000000000070008000000000000002');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_value) VALUES
  (X'0000000000007000800000000001000a', 0, 'channel', 'eq', 'mcp');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_attribute) VALUES
  (X'0000000000007000800000000001000a', 1, 'token_scope', 'ne', 'required_scope');

-- 11. An erased actor may do nothing, in any cell. actor_erased is derived from
--     identity_actor.erased_at; it is known for every actor row and unknown when the actor row
--     is missing, so the deny then applies (fail closed). A guest has no actor, and the decision
--     treats a guest's actor_erased as known and empty, so this deny does not reach the public
--     read. A stub's erased_at is set when the erasure reaches its cell (database-design.md).
INSERT INTO access_policy (id, code, version, effect, all_actions, description, created_at, created_by) VALUES
  (X'0000000000007000800000000001000b', 'erased.deny', 1, 'deny', 1, 'An erased actor cannot perform any action.', 1764288000000, X'00000000000070008000000000000002');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_value) VALUES
  (X'0000000000007000800000000001000b', 0, 'actor_erased', 'eq', 1);

-- 12. Not from the product spec: it needs the owner's confirmation (database-design.md, section
--     13). A stub starts blocked until its home cell confirms the person. When the home cell is
--     asked to let the person act here (it writes its presence row first), this cell writes an
--     assigned good_standing attribute with a valid_until that the application picks; the row
--     lapses unless it is renewed. Deny an action that needs an account to an actor whose home
--     region is not this cell's region and who has no good standing in force. home_region is
--     known and empty for an actor with no current residency row, and unknown with no actor
--     row; both make the deny apply. A home actor is not touched (home_region equals
--     cell_region), nor is the public read (account_required is 0). A suspension set at home is
--     seen here at the latest when the standing lapses, and at once when the application carries
--     it along the presence rows.
INSERT INTO access_policy (id, code, version, effect, all_actions, description, created_at, created_by) VALUES
  (X'0000000000007000800000000001000c', 'stub.standing', 1, 'deny', 1, 'An actor from another cell needs a current good standing from its home cell for actions that need an account.', 1764288000000, X'00000000000070008000000000000002');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_attribute) VALUES
  (X'0000000000007000800000000001000c', 0, 'home_region', 'ne', 'cell_region');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator) VALUES
  (X'0000000000007000800000000001000c', 1, 'good_standing', 'absent');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_value) VALUES
  (X'0000000000007000800000000001000c', 2, 'account_required', 'eq', 1);
