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
INSERT INTO access_policy (id, code, version, effect, description, created_at) VALUES
  (1, 'public.read', 1, 'permit', 'Anyone may read published public data.', 1764288000000);
INSERT INTO access_policy_action (policy_id, action) VALUES (1, 'directory.mosque.read_public');

-- 2. Spec 7.2: "Change a profile | Profile owner".
INSERT INTO access_policy (id, code, version, effect, description, created_at) VALUES
  (2, 'profile.owner', 1, 'permit', 'The owner of a profile may change it.', 1764288000000);
INSERT INTO access_policy_action (policy_id, action) VALUES (2, 'identity.profile.update');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_attribute) VALUES
  (2, 0, 'actor_id', 'eq', 'owner_actor_id');

-- 3. Spec 7.2: "Follow a mosque | Account owner".
INSERT INTO access_policy (id, code, version, effect, description, created_at) VALUES
  (3, 'follow.owner', 1, 'permit', 'An account owner may follow and unfollow mosques for that account.', 1764288000000);
INSERT INTO access_policy_action (policy_id, action) VALUES (3, 'community.follow.create'), (3, 'community.follow.delete');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_attribute) VALUES
  (3, 0, 'actor_id', 'eq', 'owner_actor_id');

-- 4. Spec 7.2: "Create or edit a review | Review owner".
INSERT INTO access_policy (id, code, version, effect, description, created_at) VALUES
  (4, 'review.owner', 1, 'permit', 'The owner of a review may create and edit it.', 1764288000000);
INSERT INTO access_policy_action (policy_id, action) VALUES (4, 'community.review.create'), (4, 'community.review.update');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_attribute) VALUES
  (4, 0, 'actor_id', 'eq', 'owner_actor_id');

-- 5. Spec 7.2: "Create a pending mosque | Verified user".
INSERT INTO access_policy (id, code, version, effect, description, created_at) VALUES
  (5, 'mosque.create.verified', 1, 'permit', 'A verified user may create a pending mosque.', 1764288000000);
INSERT INTO access_policy_action (policy_id, action) VALUES (5, 'directory.mosque.create');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_value) VALUES
  (5, 0, 'verified', 'eq', 1);

-- 6. Spec 7.2: "Edit an owned pending mosque | Submission owner or super admin" (owner part)
--    and "Upload draft media | Submission owner, assigned steward, or super admin" (owner part).
INSERT INTO access_policy (id, code, version, effect, description, created_at) VALUES
  (6, 'mosque.pending.owner', 1, 'permit', 'The submitter of a pending mosque may edit it and upload draft media for it.', 1764288000000);
INSERT INTO access_policy_action (policy_id, action) VALUES (6, 'directory.mosque.update_pending'), (6, 'media.asset.upload_draft');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_attribute) VALUES
  (6, 0, 'actor_id', 'eq', 'owner_actor_id');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_value) VALUES
  (6, 1, 'status', 'eq', 'pending');

-- 7. Spec 7.2: "Upload draft media", "Edit an approved mosque or schedule" and "Read private
--    mosque contacts", each "Assigned steward" (steward part).
INSERT INTO access_policy (id, code, version, effect, description, created_at) VALUES
  (7, 'mosque.steward', 1, 'permit', 'An assigned steward may edit the mosque and its schedule, upload draft media and read private contacts.', 1764288000000);
INSERT INTO access_policy_action (policy_id, action) VALUES
  (7, 'media.asset.upload_draft'), (7, 'directory.mosque.update'),
  (7, 'schedule.mosque_schedule.update'), (7, 'directory.mosque.read_private_contact');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_attribute) VALUES
  (7, 0, 'steward_of_mosque', 'eq', 'mosque_id');

-- 8. Spec 7.2: every "super admin" row. Spec 7.1: global roles are 'user' and 'super_admin'.
INSERT INTO access_policy (id, code, version, effect, description, created_at) VALUES
  (8, 'super_admin', 1, 'permit', 'A super admin may do what the permission matrix gives to super admins.', 1764288000000);
INSERT INTO access_policy_action (policy_id, action) VALUES
  (8, 'directory.mosque.update_pending'), (8, 'media.asset.upload_draft'), (8, 'directory.mosque.update'),
  (8, 'schedule.mosque_schedule.update'), (8, 'directory.mosque.read_private_contact'),
  (8, 'directory.mosque.approve'), (8, 'community.review.approve'),
  (8, 'stewardship.grant.create'), (8, 'stewardship.grant.revoke'), (8, 'season.season.update');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_value) VALUES
  (8, 0, 'platform_role', 'eq', 'super_admin');

-- 9. Spec 7.2: "A banned user cannot perform authenticated actions." Every action except the
--    public read. An unknown suspended attribute makes this deny apply.
INSERT INTO access_policy (id, code, version, effect, description, created_at) VALUES
  (9, 'suspended.deny', 1, 'deny', 'A suspended actor cannot perform authenticated actions.', 1764288000000);
INSERT INTO access_policy_action (policy_id, action) VALUES
  (9, 'identity.profile.update'), (9, 'community.follow.create'), (9, 'community.follow.delete'),
  (9, 'community.review.create'), (9, 'community.review.update'), (9, 'directory.mosque.create'),
  (9, 'directory.mosque.update_pending'), (9, 'media.asset.upload_draft'), (9, 'directory.mosque.update'),
  (9, 'schedule.mosque_schedule.update'), (9, 'directory.mosque.read_private_contact'),
  (9, 'directory.mosque.approve'), (9, 'community.review.approve'), (9, 'stewardship.grant.create'),
  (9, 'stewardship.grant.revoke'), (9, 'season.season.update'), (9, 'stewardship.request.create'),
  (9, 'community.event.create'), (9, 'community.event.update');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator) VALUES
  (9, 0, 'suspended', 'present');

-- 10. Spec 13.3: "The effective permission is the token scope intersected with current domain
--     permission." On the authenticated MCP channel, deny an action that no token scope covers.
--     The anonymous endpoint /mcp/public uses the channel 'mcp_public', so this deny does not
--     apply there. An unknown token_scope makes this deny apply.
INSERT INTO access_policy (id, code, version, effect, all_actions, description, created_at) VALUES
  (10, 'mcp.token_scope', 1, 'deny', 1, 'On the MCP channel, the token scope must cover the action.', 1764288000000);
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_value) VALUES
  (10, 0, 'channel', 'eq', 'mcp');
INSERT INTO access_policy_condition (policy_id, position, left_attribute, operator, right_attribute) VALUES
  (10, 1, 'token_scope', 'ne', 'required_scope');
