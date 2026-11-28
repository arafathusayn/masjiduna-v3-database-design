# RC/DC and model comparison results

This file is written by the `rcdc` program. Do not edit it by hand.

- Engine: SQLite 3.54.1, the build bundled with the `rusqlite` crate 0.43.0. The application uses the same crate with its bundled build. The migrator and `rcdc` are one Cargo workspace with one `Cargo.lock`, so they link the same build.
- The database was built by the migrator from the migrations folder, then the example file as the next version.
- Schema objects read from `sqlite_schema`: 100 tables, 184 indexes, 100 triggers.
- Decisions: 421 (361 CHECK, 26 partial-index WHERE, 34 trigger WHEN).
- Conditions: 553. Test rows run on the engine: 1313.
- Result: **PASS**

| Requirement | Covered by two rows | Impossible, proven | Missing |
|---|---|---|---|
| Condition changes the outcome (MC/DC) | 553 | 0 | 0 |
| Condition varies, outcome stays 1 (RC/DC) | 18 | 535 | 0 |
| Condition varies, outcome stays 0 (RC/DC) | 6 | 547 | 0 |

Conditions that were also seen with the value NULL: 93 of 553.

## Failures

None.


## Model comparison with the engine

Each line runs statements on SQLite and compares every result with the prediction of a function that Verus verified.

| Model | Schema objects | Statements compared | Result |
|---|---|---|---|
| one active grant | stewardship_grant_one_active_uq, stewardship_grant_no_delete | 600 | agree |
| one pending request | stewardship_request_one_pending_uq, stewardship_request_status_start, stewardship_request_status_move | 600 | agree |
| one canonical slug | directory_mosque_slug_one_canonical_uq | 600 | agree |
| one program for each Hijri year | season_program_known_year_uq, season_program_unknown_year_uq | 600 | agree |
| one season for each country | season_season_country_uq, season_season_default_uq | 600 | agree |
| one change for each activation key | platform_public_change_activation_key_uq | 600 | agree |
| one active value of a subject attribute | access_subject_attribute_one_active_uq, access_subject_attribute_no_delete, access_subject_attribute_fixed | 600 | agree |
| one active MCP grant | mcp_grant_one_active_uq, mcp_grant_no_delete, mcp_grant_fixed | 600 | agree |
| schedule history | schedule_revision, its no_update and no_delete triggers, schedule_slot_revision_belongs(_insert) | 912 | agree |
| identifiers are never reused | AUTOINCREMENT on platform_public_change; plain key on community_follow as the contrast | 601 | agree |
| aggregate revision check | directory_mosque.revision | 500 | agree |
| access decisions | the access tables, the launch policies of 0002, the policy loader and abac::decide_exec | 25 | agree |
| migrations through the migrator | allow-list, verified gate (admitted_exec), verified ledger (plan_exec), examples/later_features.sql | 135 | agree |

## Lifecycles

For each lifecycle, every (from, to) pair of states was attempted on a fresh row that accepted moves had walked to `from`, and an insert was attempted in every state. The verdict is the verified `conforms_exec` and `insert_conforms_exec`. Path coverage is not claimed: a machine with a loop has infinitely many paths.

| Lifecycle | States | Transitions | Pairs attempted | Inserts attempted | Result |
|---|---|---|---|---|---|
| `community_event` | 3 | 3 | 9 | 3 | conforms |
| `community_review` | 4 | 5 | 16 | 4 | conforms |
| `directory_mosque` | 5 | 6 | 25 | 5 | conforms |
| `directory_mosque_media` | 3 | 3 | 9 | 3 | conforms |
| `giving_campaign` | 3 | 2 | 9 | 3 | conforms |
| `mcp_input_request` | 5 | 4 | 25 | 5 | conforms |
| `mcp_task` | 5 | 7 | 25 | 5 | conforms |
| `media_asset` | 4 | 4 | 16 | 4 | conforms |
| `media_job` | 4 | 4 | 16 | 4 | conforms |
| `platform_event_delivery` | 4 | 5 | 16 | 4 | conforms |
| `schedule_slot` | 2 | 1 | 4 | 2 | conforms |
| `season_program` | 3 | 3 | 9 | 3 | conforms |
| `stewardship_request` | 4 | 3 | 16 | 4 | conforms |

Equality of each launch lifecycle across the committed SCXML file, the core's enum and machine, the database rows, the column's status CHECK and its DEFAULT (database built from the migrations only):

| Lifecycle | Result |
|---|---|
| `directory_mosque` | equal in all six places |
| `media_asset` | equal in all six places |
| `media_job` | equal in all six places |
| `directory_mosque_media` | equal in all six places |
| `schedule_slot` | equal in all six places |
| `season_program` | equal in all six places |
| `stewardship_request` | equal in all six places |
| `community_review` | equal in all six places |
| `community_event` | equal in all six places |
| `platform_event_delivery` | equal in all six places |
| `mcp_input_request` | equal in all six places |
| `mcp_task` | equal in all six places |

Type rules (STRICT tables, ANY columns, status columns, 0/1 columns, JSON columns): no problem found.

## REPLACE over kept rows

Every connection is opened by the adapter with `recursive_triggers = ON`. For each of the 40 tables with a refusing BEFORE DELETE trigger, `INSERT OR REPLACE` of an existing key and `UPDATE OR REPLACE` onto another row's unique values were both run.

| Table | Result |
|---|---|
| `access_action` | both statements were refused |
| `access_attribute` | both statements were refused |
| `access_policy` | both statements were refused |
| `access_policy_action` | both statements were refused |
| `access_policy_condition` | both statements were refused |
| `access_policy_retirement` | both statements were refused |
| `access_resource_attribute` | both statements were refused |
| `access_resource_type` | both statements were refused |
| `access_subject_attribute` | both statements were refused |
| `directory_admin_level` | both statements were refused |
| `directory_facility_kind` | both statements were refused |
| `directory_mosque` | both statements were refused |
| `directory_staff_role` | both statements were refused |
| `identity_actor` | both statements were refused |
| `identity_notification_channel` | both statements were refused |
| `mcp_client` | both statements were refused |
| `mcp_grant` | both statements were refused |
| `mcp_grant_scope` | both statements were refused |
| `mcp_input_kind` | both statements were refused |
| `mcp_primitive` | both statements were refused |
| `mcp_protocol_version` | both statements were refused |
| `mcp_scope` | both statements were refused |
| `mcp_scope_action` | both statements were refused |
| `platform_audit_log` | both statements were refused |
| `platform_domain_event` | both statements were refused |
| `platform_event_consumer` | both statements were refused |
| `platform_feed_epoch` | both statements were refused |
| `platform_lifecycle` | both statements were refused |
| `platform_lifecycle_state` | both statements were refused |
| `platform_lifecycle_transition` | both statements were refused |
| `platform_locale` | both statements were refused |
| `platform_schema_migration` | both statements were refused |
| `schedule_mosque_schedule` | both statements were refused |
| `schedule_policy` | both statements were refused |
| `schedule_revision` | both statements were refused |
| `schedule_revision_time` | both statements were refused |
| `schedule_time_kind` | both statements were refused |
| `season_program_kind` | both statements were refused |
| `season_session_kind` | both statements were refused |
| `stewardship_grant` | both statements were refused |

Contrast, expected to succeed: with recursive_triggers OFF, INSERT OR REPLACE changed ledger version 1 from `baseline` to `tampered`. This is why the setting is part of the one connection opener.

These 15 tables refuse an UPDATE but allow a DELETE (retention), so a REPLACE there is a DELETE plus an INSERT, both allowed: `access_decision_log`, `community_event`, `community_review`, `directory_mosque_media`, `giving_campaign`, `mcp_call`, `mcp_input_request`, `mcp_task`, `mcp_token`, `media_asset`, `media_job`, `platform_event_delivery`, `schedule_slot`, `season_program`, `stewardship_request`.

## Fixed columns

For each table with a `BEFORE UPDATE OF` trigger without WHEN, `UPDATE t SET c = c` was run for every column: refused exactly for the listed columns (or for all, when another trigger refuses every UPDATE).

| Table | Columns tried | Result |
|---|---|---|
| `access_action` | 5 | as listed |
| `access_attribute` | 6 | as listed |
| `access_resource_attribute` | 12 | as listed |
| `access_subject_attribute` | 11 | as listed |
| `mcp_grant` | 7 | as listed |
| `mcp_input_request` | 19 | as listed |
| `mcp_primitive` | 5 | as listed |
| `mcp_task` | 16 | as listed |
| `mcp_token` | 8 | as listed |

## Triggers without a condition

These 66 triggers have no WHEN, so they hold no decision. Each was fired once with a real statement.

| Trigger | Result |
|---|---|
| `access_resource_type_no_delete` | the statement was refused |
| `access_action_no_delete` | the statement was refused |
| `access_attribute_no_delete` | the statement was refused |
| `access_attribute_fixed` | the statement was refused |
| `access_action_fixed` | the statement was refused |
| `access_subject_attribute_no_delete` | the statement was refused |
| `access_subject_attribute_fixed` | the statement was refused |
| `access_resource_attribute_no_delete` | the statement was refused |
| `access_resource_attribute_fixed` | the statement was refused |
| `access_policy_no_update` | the statement was refused |
| `access_policy_no_delete` | the statement was refused |
| `access_policy_action_no_update` | the statement was refused |
| `access_policy_action_no_delete` | the statement was refused |
| `access_policy_condition_no_update` | the statement was refused |
| `access_policy_condition_no_delete` | the statement was refused |
| `access_policy_retirement_no_update` | the statement was refused |
| `access_policy_retirement_no_delete` | the statement was refused |
| `access_decision_log_no_update` | the statement was refused |
| `mcp_protocol_version_no_delete` | the statement was refused |
| `mcp_client_no_delete` | the statement was refused |
| `mcp_scope_no_delete` | the statement was refused |
| `mcp_scope_action_no_delete` | the statement was refused |
| `mcp_grant_no_delete` | the statement was refused |
| `mcp_grant_fixed` | the statement was refused |
| `mcp_grant_scope_no_update` | the statement was refused |
| `mcp_grant_scope_no_delete` | the statement was refused |
| `mcp_token_fixed` | the statement was refused |
| `mcp_primitive_no_delete` | the statement was refused |
| `mcp_primitive_fixed` | the statement was refused |
| `mcp_input_kind_no_delete` | the statement was refused |
| `mcp_call_no_update` | the statement was refused |
| `mcp_input_request_bound` | the statement was refused |
| `mcp_task_bound` | the statement was refused |
| `platform_lifecycle_no_update` | the statement was refused |
| `platform_lifecycle_no_delete` | the statement was refused |
| `platform_lifecycle_state_no_update` | the statement was refused |
| `platform_lifecycle_state_no_delete` | the statement was refused |
| `platform_lifecycle_transition_no_update` | the statement was refused |
| `platform_lifecycle_transition_no_delete` | the statement was refused |
| `directory_mosque_no_delete` | the statement was refused |
| `identity_actor_no_delete` | the statement was refused |
| `schedule_mosque_schedule_no_delete` | the statement was refused |
| `stewardship_grant_no_delete` | the statement was refused |
| `schedule_revision_no_update` | the statement was refused |
| `schedule_revision_no_delete` | the statement was refused |
| `schedule_revision_time_no_update` | the statement was refused |
| `schedule_revision_time_no_delete` | the statement was refused |
| `schedule_policy_no_update` | the statement was refused |
| `schedule_policy_no_delete` | the statement was refused |
| `platform_audit_log_no_update` | the statement was refused |
| `platform_audit_log_no_delete` | the statement was refused |
| `platform_domain_event_no_update` | the statement was refused |
| `platform_domain_event_no_delete` | the statement was refused |
| `platform_feed_epoch_no_update` | the statement was refused |
| `platform_feed_epoch_no_delete` | the statement was refused |
| `platform_schema_migration_no_update` | the statement was refused |
| `platform_schema_migration_no_delete` | the statement was refused |
| `identity_notification_channel_no_delete` | the statement was refused |
| `directory_admin_level_no_delete` | the statement was refused |
| `directory_facility_kind_no_delete` | the statement was refused |
| `directory_staff_role_no_delete` | the statement was refused |
| `schedule_time_kind_no_delete` | the statement was refused |
| `season_program_kind_no_delete` | the statement was refused |
| `season_session_kind_no_delete` | the statement was refused |
| `platform_event_consumer_no_delete` | the statement was refused |
| `platform_locale_no_delete` | the statement was refused |

## Every decision

T, F and N are the values TRUE, FALSE and NULL that a condition took in the test rows.

| Table | Decision | Kind | Rows | Condition | Seen | Changes outcome | Keeps 1 | Keeps 0 |
|---|---|---|---|---|---|---|---|---|
| platform_locale | `platform_locale_tag_start` | CHECK | 2 | `code GLOB '[a-z][a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_locale | `platform_locale_tag_chars` | CHECK | 2 | `code NOT GLOB '*[^A-Za-z0-9-]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_locale | `platform_locale_direction_closed` | CHECK | 3 | `(direction) = ('ltr')` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| platform_locale | `platform_locale_direction_closed` | CHECK | 3 | `(direction) = ('rtl')` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| platform_lifecycle | `platform_lifecycle_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_lifecycle | `platform_lifecycle_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_lifecycle_state | `platform_lifecycle_state_state_start` | CHECK | 2 | `state GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_lifecycle_state | `platform_lifecycle_state_state_chars` | CHECK | 2 | `state NOT GLOB '*[^a-z0-9_]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_lifecycle_state | `platform_lifecycle_state_initial_bool` | CHECK | 3 | `(is_initial) = (0)` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| platform_lifecycle_state | `platform_lifecycle_state_initial_bool` | CHECK | 3 | `(is_initial) = (1)` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| platform_lifecycle_state | `platform_lifecycle_state_final_bool` | CHECK | 3 | `(is_final) = (0)` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| platform_lifecycle_state | `platform_lifecycle_state_final_bool` | CHECK | 3 | `(is_final) = (1)` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| platform_lifecycle_state | `platform_lifecycle_state_label_not_blank` | CHECK | 2 | `length(trim(label)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_lifecycle_state | `platform_lifecycle_state_one_initial_uq` | index WHERE | 2 | `is_initial = 1` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_lifecycle_state_label | `platform_lifecycle_state_label_label_not_blank` | CHECK | 2 | `length(trim(label)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_lifecycle_transition | `platform_lifecycle_transition_event_start` | CHECK | 2 | `event GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_lifecycle_transition | `platform_lifecycle_transition_event_chars` | CHECK | 2 | `event NOT GLOB '*[^a-z0-9_]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_lifecycle_transition | `platform_lifecycle_transition_moves` | CHECK | 2 | `from_state IS NOT to_state` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| identity_actor | `identity_actor_id_length` | CHECK | 4 | `(length(id)) >= (1)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| identity_actor | `identity_actor_id_length` | CHECK | 4 | `(length(id)) <= (255)` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| identity_actor | `identity_actor_kind_closed` | CHECK | 3 | `(kind) = ('user')` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| identity_actor | `identity_actor_kind_closed` | CHECK | 3 | `(kind) = ('service')` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| identity_actor | `identity_actor_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| identity_actor | `identity_actor_erased_ms` | CHECK | 4 | `erased_at >= created_at` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| identity_profile | `identity_profile_name_not_blank` | CHECK | 3 | `length(trim(display_name)) > 0` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| identity_profile | `identity_profile_revision_min` | CHECK | 3 | `revision >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| identity_profile | `identity_profile_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| identity_profile | `identity_profile_updated_ms` | CHECK | 3 | `updated_at >= created_at` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| identity_profile_private | `identity_profile_private_whatsapp_prefix` | CHECK | 3 | `whatsapp_number GLOB '+[1-9]*'` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| identity_profile_private | `identity_profile_private_whatsapp_digits` | CHECK | 3 | `substr(whatsapp_number, 2) NOT GLOB '*[^0-9]*'` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| identity_profile_private | `identity_profile_private_whatsapp_length` | CHECK | 3 | `length(whatsapp_number) <= 16` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| identity_profile_private | `identity_profile_private_updated_ms` | CHECK | 3 | `updated_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| identity_notification_channel | `identity_notification_channel_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| identity_notification_channel | `identity_notification_channel_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| identity_notification_preference | `identity_notification_preference_enabled_bool` | CHECK | 3 | `(enabled) = (0)` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| identity_notification_preference | `identity_notification_preference_enabled_bool` | CHECK | 3 | `(enabled) = (1)` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| identity_notification_preference | `identity_notification_preference_updated_ms` | CHECK | 3 | `updated_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| directory_admin_level | `directory_admin_level_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_admin_level | `directory_admin_level_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_admin_area | `directory_admin_area_country_length` | CHECK | 2 | `length(country_code) = 2` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_admin_area | `directory_admin_area_country_upper` | CHECK | 2 | `country_code = upper(country_code)` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_admin_area | `directory_admin_area_name_not_blank` | CHECK | 2 | `length(trim(name)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_admin_area | `directory_admin_area_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| directory_admin_area_name | `directory_admin_area_name_name_not_blank` | CHECK | 2 | `length(trim(name)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_name_not_blank` | CHECK | 2 | `length(trim(name)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_country_length` | CHECK | 2 | `length(country_code) = 2` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_country_upper` | CHECK | 2 | `country_code = upper(country_code)` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_timezone_not_blank` | CHECK | 2 | `length(trim(timezone)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_lat_range` | CHECK | 5 | `(lat) >= (-90)` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_lat_range` | CHECK | 5 | `(lat) <= (90)` | TFN | rows 2 and 4 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_lng_range` | CHECK | 5 | `(lng) >= (-180)` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_lng_range` | CHECK | 5 | `(lng) <= (180)` | TFN | rows 2 and 4 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_coordinate_pair` | CHECK | 4 | `lat IS NULL` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_coordinate_pair` | CHECK | 4 | `lng IS NULL` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_status_closed` | CHECK | 6 | `(status) = ('pending')` | TF | rows 1 and 6 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_status_closed` | CHECK | 6 | `(status) = ('published')` | TF | rows 2 and 6 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_status_closed` | CHECK | 6 | `(status) = ('rejected')` | TF | rows 3 and 6 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_status_closed` | CHECK | 6 | `(status) = ('suppressed')` | TF | rows 4 and 6 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_status_closed` | CHECK | 6 | `(status) = ('removed')` | TF | rows 5 and 6 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_pending_undecided` | CHECK | 4 | `status <> 'pending'` | TF | rows 4 and 2 | rows 3 and 1 | impossible (proven) |
| directory_mosque | `directory_mosque_pending_undecided` | CHECK | 4 | `decided_at IS NULL` | TF | rows 1 and 2 | rows 3 and 4 | impossible (proven) |
| directory_mosque | `directory_mosque_revision_min` | CHECK | 3 | `revision >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_updated_ms` | CHECK | 3 | `updated_at >= created_at` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_content_ms` | CHECK | 3 | `content_updated_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_pending_ix` | index WHERE | 2 | `status = 'pending'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_stale_ix` | index WHERE | 2 | `status = 'published'` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque_translation | `directory_mosque_translation_name_not_blank` | CHECK | 2 | `length(trim(name)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque_translation | `directory_mosque_translation_updated_ms` | CHECK | 3 | `updated_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque_slug | `directory_mosque_slug_length` | CHECK | 4 | `(length(slug)) >= (1)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque_slug | `directory_mosque_slug_length` | CHECK | 4 | `(length(slug)) <= (255)` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| directory_mosque_slug | `directory_mosque_slug_lowercase` | CHECK | 2 | `slug = lower(slug)` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque_slug | `directory_mosque_slug_chars` | CHECK | 2 | `slug NOT GLOB '*[ /?#]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque_slug | `directory_mosque_slug_canonical_bool` | CHECK | 3 | `(is_canonical) = (0)` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| directory_mosque_slug | `directory_mosque_slug_canonical_bool` | CHECK | 3 | `(is_canonical) = (1)` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| directory_mosque_slug | `directory_mosque_slug_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque_slug | `directory_mosque_slug_one_canonical_uq` | index WHERE | 2 | `is_canonical = 1` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque_contact_private | `directory_mosque_contact_private_phone_length` | CHECK | 5 | `(length(phone)) >= (1)` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque_contact_private | `directory_mosque_contact_private_phone_length` | CHECK | 5 | `(length(phone)) <= (64)` | TFN | rows 2 and 4 | impossible (proven) | impossible (proven) |
| directory_mosque_contact_private | `directory_mosque_contact_private_email_format` | CHECK | 3 | `email GLOB '?*@?*'` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque_contact_private | `directory_mosque_contact_private_updated_ms` | CHECK | 3 | `updated_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| directory_facility_kind | `directory_facility_kind_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_facility_kind | `directory_facility_kind_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque_facility | `directory_mosque_facility_audience_closed` | CHECK | 5 | `(audience) = ('male')` | TFN | rows 1 and 4 | impossible (proven) | impossible (proven) |
| directory_mosque_facility | `directory_mosque_facility_audience_closed` | CHECK | 5 | `(audience) = ('female')` | TFN | rows 2 and 4 | impossible (proven) | impossible (proven) |
| directory_mosque_facility | `directory_mosque_facility_audience_closed` | CHECK | 5 | `(audience) = ('both')` | TFN | rows 3 and 4 | impossible (proven) | impossible (proven) |
| directory_staff_role | `directory_staff_role_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_staff_role | `directory_staff_role_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque_staff | `directory_mosque_staff_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque_staff | `directory_mosque_staff_name_not_blank` | CHECK | 2 | `length(trim(name)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque_staff | `directory_mosque_staff_position_min` | CHECK | 3 | `position >= 0` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque_staff | `directory_mosque_staff_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque_staff | `directory_mosque_staff_updated_ms` | CHECK | 3 | `updated_at >= created_at` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque_staff_translation | `directory_mosque_staff_translation_name_not_blank` | CHECK | 2 | `length(trim(name)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_staff_contact_private | `directory_staff_contact_private_phone_length` | CHECK | 4 | `(length(phone)) >= (1)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_staff_contact_private | `directory_staff_contact_private_phone_length` | CHECK | 4 | `(length(phone)) <= (64)` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| directory_staff_contact_private | `directory_staff_contact_private_updated_ms` | CHECK | 3 | `updated_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_state_closed` | CHECK | 5 | `(state) = ('pending')` | TF | rows 1 and 4 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_state_closed` | CHECK | 5 | `(state) = ('processing')` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_state_closed` | CHECK | 5 | `(state) = ('ready')` | TF | rows 5 and 4 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_state_closed` | CHECK | 5 | `(state) = ('failed')` | TF | rows 3 and 4 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_mime_closed` | CHECK | 5 | `(mime) = ('image/jpeg')` | TFN | rows 1 and 4 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_mime_closed` | CHECK | 5 | `(mime) = ('image/png')` | TFN | rows 2 and 4 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_mime_closed` | CHECK | 5 | `(mime) = ('image/webp')` | TFN | rows 3 and 4 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_sha256_length` | CHECK | 4 | `length(original_sha256) = 64` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_sha256_hex` | CHECK | 3 | `original_sha256 NOT GLOB '*[^0-9a-f]*'` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_bytes_limit` | CHECK | 5 | `(original_bytes) >= (1)` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_bytes_limit` | CHECK | 5 | `(original_bytes) <= (10485760)` | TFN | rows 2 and 4 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_width_limit` | CHECK | 5 | `(width) >= (1)` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_width_limit` | CHECK | 5 | `(width) <= (12000)` | TFN | rows 2 and 4 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_height_limit` | CHECK | 5 | `(height) >= (1)` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_height_limit` | CHECK | 5 | `(height) <= (12000)` | TFN | rows 2 and 4 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_ready_complete` | CHECK | 16 | `state <> 'ready'` | TF | rows 1 and 9 | rows 8 and 16 | impossible (proven) |
| media_asset | `media_asset_ready_complete` | CHECK | 16 | `ready_at IS NOT NULL` | TF | rows 16 and 12 | rows 5 and 1 | rows 13 and 9 |
| media_asset | `media_asset_ready_complete` | CHECK | 16 | `offsite_verified_at IS NOT NULL` | TF | rows 16 and 14 | rows 3 and 1 | rows 11 and 9 |
| media_asset | `media_asset_ready_complete` | CHECK | 16 | `original_sha256 IS NOT NULL` | TF | rows 16 and 15 | rows 2 and 1 | rows 10 and 9 |
| media_asset | `media_asset_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_expiry_ix` | index WHERE | 2 | `state = 'pending'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| media_variant | `media_variant_width_min` | CHECK | 4 | `(width) >= (1)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| media_variant | `media_variant_width_min` | CHECK | 4 | `(width) <= (12000)` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| media_variant | `media_variant_format_closed` | CHECK | 4 | `(format) = ('webp')` | TF | rows 1 and 4 | impossible (proven) | impossible (proven) |
| media_variant | `media_variant_format_closed` | CHECK | 4 | `(format) = ('jpeg')` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| media_variant | `media_variant_format_closed` | CHECK | 4 | `(format) = ('png')` | TF | rows 3 and 4 | impossible (proven) | impossible (proven) |
| media_variant | `media_variant_sha256_length` | CHECK | 3 | `length(sha256) = 64` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| media_variant | `media_variant_sha256_hex` | CHECK | 2 | `sha256 NOT GLOB '*[^0-9a-f]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| media_variant | `media_variant_bytes_min` | CHECK | 3 | `bytes > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| media_job | `media_job_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| media_job | `media_job_status_closed` | CHECK | 5 | `(status) = ('queued')` | TF | rows 1 and 5 | impossible (proven) | impossible (proven) |
| media_job | `media_job_status_closed` | CHECK | 5 | `(status) = ('leased')` | TF | rows 2 and 5 | impossible (proven) | impossible (proven) |
| media_job | `media_job_status_closed` | CHECK | 5 | `(status) = ('done')` | TF | rows 3 and 5 | impossible (proven) | impossible (proven) |
| media_job | `media_job_status_closed` | CHECK | 5 | `(status) = ('failed')` | TF | rows 4 and 5 | impossible (proven) | impossible (proven) |
| media_job | `media_job_attempts_min` | CHECK | 3 | `attempts >= 0` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| media_job | `media_job_settings_json` | CHECK | 3 | `json_valid(settings)` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| media_job | `media_job_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| media_job | `media_job_claim_ix` | index WHERE | 3 | `(status) = ('queued')` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| media_job | `media_job_claim_ix` | index WHERE | 3 | `(status) = ('leased')` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| directory_mosque_media | `directory_mosque_media_position_min` | CHECK | 3 | `position >= 0` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque_media | `directory_mosque_media_status_closed` | CHECK | 4 | `(status) = ('draft')` | TF | rows 1 and 4 | impossible (proven) | impossible (proven) |
| directory_mosque_media | `directory_mosque_media_status_closed` | CHECK | 4 | `(status) = ('published')` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| directory_mosque_media | `directory_mosque_media_status_closed` | CHECK | 4 | `(status) = ('removed')` | TF | rows 3 and 4 | impossible (proven) | impossible (proven) |
| directory_mosque_media | `directory_mosque_media_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| schedule_time_kind | `schedule_time_kind_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_time_kind | `schedule_time_kind_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_policy | `schedule_policy_parameters_json` | CHECK | 2 | `json_valid(parameters)` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_policy | `schedule_policy_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| schedule_mosque_schedule | `schedule_mosque_schedule_revision_min` | CHECK | 3 | `revision >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| schedule_mosque_schedule | `schedule_mosque_schedule_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| schedule_mosque_schedule | `schedule_mosque_schedule_updated_ms` | CHECK | 3 | `updated_at >= created_at` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_effective_date_format` | CHECK | 2 | `effective_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_effective_date_valid` | CHECK | 2 | `date(effective_date) IS effective_date` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_end_date_format` | CHECK | 3 | `end_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_end_date_valid` | CHECK | 3 | `date(end_date) IS end_date` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_end_after_start` | CHECK | 4 | `end_date >= effective_date` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_estimate_bool` | CHECK | 3 | `(effective_date_is_estimate) = (0)` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_estimate_bool` | CHECK | 3 | `(effective_date_is_estimate) = (1)` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_status_closed` | CHECK | 3 | `(status) = ('active')` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_status_closed` | CHECK | 3 | `(status) = ('cancelled')` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_updated_ms` | CHECK | 3 | `updated_at >= created_at` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| schedule_revision | `schedule_revision_kind_closed` | CHECK | 3 | `(kind) = ('times')` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| schedule_revision | `schedule_revision_kind_closed` | CHECK | 3 | `(kind) = ('cancellation')` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| schedule_revision | `schedule_revision_origin_closed` | CHECK | 3 | `(origin) = ('command')` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| schedule_revision | `schedule_revision_origin_closed` | CHECK | 3 | `(origin) = ('import')` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| schedule_revision | `schedule_revision_end_date_format` | CHECK | 3 | `end_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_revision | `schedule_revision_end_date_valid` | CHECK | 3 | `date(end_date) IS end_date` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_revision | `schedule_revision_recorded_known` | CHECK | 4 | `origin = 'import'` | TF | rows 3 and 1 | rows 4 and 2 | impossible (proven) |
| schedule_revision | `schedule_revision_recorded_known` | CHECK | 4 | `recorded_at IS NOT NULL` | TF | rows 2 and 1 | rows 4 and 3 | impossible (proven) |
| schedule_revision | `schedule_revision_recorded_ms` | CHECK | 3 | `recorded_at > 0` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_revision_time | `schedule_revision_time_ordinal_min` | CHECK | 3 | `ordinal >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| schedule_revision_time | `schedule_revision_time_minute_range` | CHECK | 4 | `(minute) >= (0)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| schedule_revision_time | `schedule_revision_time_minute_range` | CHECK | 4 | `(minute) <= (1439)` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| schedule_revision_time | `schedule_revision_time_day_offset` | CHECK | 3 | `(day_offset) = (0)` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| schedule_revision_time | `schedule_revision_time_day_offset` | CHECK | 3 | `(day_offset) = (1)` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| schedule_validation_state | `schedule_validation_state_through_format` | CHECK | 3 | `validated_through GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_validation_state | `schedule_validation_state_through_valid` | CHECK | 3 | `date(validated_through) IS validated_through` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_validation_issue | `schedule_validation_issue_date_format` | CHECK | 2 | `local_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_validation_issue | `schedule_validation_issue_date_valid` | CHECK | 2 | `date(local_date) IS local_date` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_validation_issue | `schedule_validation_issue_result_closed` | CHECK | 3 | `(result) = ('invalid')` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| schedule_validation_issue | `schedule_validation_issue_result_closed` | CHECK | 3 | `(result) = ('unknown')` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| schedule_validation_issue | `schedule_validation_issue_found_ms` | CHECK | 3 | `found_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| schedule_validation_issue | `schedule_validation_issue_open_ix` | index WHERE | 2 | `resolved_at IS NULL` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_exception | `schedule_exception_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| schedule_exception | `schedule_exception_starts_format` | CHECK | 2 | `starts_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_exception | `schedule_exception_starts_valid` | CHECK | 2 | `date(starts_on) IS starts_on` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_exception | `schedule_exception_ends_format` | CHECK | 2 | `ends_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_exception | `schedule_exception_ends_valid` | CHECK | 2 | `date(ends_on) IS ends_on` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_exception | `schedule_exception_ends_after_start` | CHECK | 3 | `ends_on >= starts_on` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| schedule_exception | `schedule_exception_max_14_days` | CHECK | 2 | `julianday(ends_on) - julianday(starts_on) <= 13` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_exception | `schedule_exception_reason_not_blank` | CHECK | 2 | `length(trim(reason)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_exception | `schedule_exception_approved_ms` | CHECK | 3 | `approved_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| schedule_publication | `schedule_publication_published_ms` | CHECK | 3 | `published_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| season_program_kind | `season_program_kind_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_program_kind | `season_program_kind_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_season | `season_season_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_season | `season_season_hijri_range` | CHECK | 4 | `(hijri_year) >= (1300)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_season | `season_season_hijri_range` | CHECK | 4 | `(hijri_year) <= (1999)` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| season_season | `season_season_country_length` | CHECK | 3 | `length(country_code) = 2` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_season | `season_season_country_upper` | CHECK | 3 | `country_code = upper(country_code)` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_season | `season_season_starts_format` | CHECK | 3 | `starts_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_season | `season_season_starts_valid` | CHECK | 3 | `date(starts_on) IS starts_on` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_season | `season_season_ends_format` | CHECK | 3 | `ends_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_season | `season_season_ends_valid` | CHECK | 3 | `date(ends_on) IS ends_on` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_season | `season_season_ends_after_start` | CHECK | 8 | `ends_on >= starts_on` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_season | `season_season_visible_bool` | CHECK | 3 | `(is_visible) = (0)` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| season_season | `season_season_visible_bool` | CHECK | 3 | `(is_visible) = (1)` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| season_season | `season_season_revision_min` | CHECK | 3 | `revision >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_season | `season_season_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| season_season | `season_season_updated_ms` | CHECK | 3 | `updated_at >= created_at` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_season | `season_season_default_uq` | index WHERE | 2 | `country_code IS NULL` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_season | `season_season_country_uq` | index WHERE | 2 | `country_code IS NOT NULL` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_program | `season_program_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_program | `season_program_hijri_range` | CHECK | 5 | `(hijri_year) >= (1300)` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_program | `season_program_hijri_range` | CHECK | 5 | `(hijri_year) <= (1999)` | TFN | rows 2 and 4 | impossible (proven) | impossible (proven) |
| season_program | `season_program_starts_format` | CHECK | 3 | `starts_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_program | `season_program_starts_valid` | CHECK | 3 | `date(starts_on) IS starts_on` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_program | `season_program_ends_format` | CHECK | 3 | `ends_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_program | `season_program_ends_valid` | CHECK | 3 | `date(ends_on) IS ends_on` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_program | `season_program_ends_after_start` | CHECK | 8 | `ends_on >= starts_on` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_program | `season_program_status_closed` | CHECK | 4 | `(status) = ('unconfirmed')` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| season_program | `season_program_status_closed` | CHECK | 4 | `(status) = ('confirmed')` | TF | rows 4 and 3 | impossible (proven) | impossible (proven) |
| season_program | `season_program_status_closed` | CHECK | 4 | `(status) = ('withdrawn')` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| season_program | `season_program_confirmed_complete` | CHECK | 16 | `status <> 'confirmed'` | TF | rows 1 and 9 | rows 8 and 16 | impossible (proven) |
| season_program | `season_program_confirmed_complete` | CHECK | 16 | `hijri_year IS NOT NULL` | TF | rows 16 and 12 | rows 5 and 1 | rows 13 and 9 |
| season_program | `season_program_confirmed_complete` | CHECK | 16 | `starts_on IS NOT NULL` | TF | rows 16 and 14 | rows 3 and 1 | rows 11 and 9 |
| season_program | `season_program_confirmed_complete` | CHECK | 16 | `confirmed_at IS NOT NULL` | TF | rows 16 and 15 | rows 2 and 1 | rows 10 and 9 |
| season_program | `season_program_revision_min` | CHECK | 3 | `revision >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_program | `season_program_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| season_program | `season_program_updated_ms` | CHECK | 3 | `updated_at >= created_at` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_program | `season_program_known_year_uq` | index WHERE | 2 | `hijri_year IS NOT NULL` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_program | `season_program_unknown_year_uq` | index WHERE | 2 | `hijri_year IS NULL` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_session_kind | `season_session_kind_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_session_kind | `season_session_kind_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_program_session | `season_program_session_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_program_session | `season_program_session_ordinal_min` | CHECK | 3 | `ordinal >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_program_session | `season_program_session_minute_range` | CHECK | 5 | `(minute) >= (0)` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_program_session | `season_program_session_minute_range` | CHECK | 5 | `(minute) <= (1439)` | TFN | rows 2 and 4 | impossible (proven) | impossible (proven) |
| season_program_session | `season_program_session_day_offset` | CHECK | 3 | `(day_offset) = (0)` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| season_program_session | `season_program_session_day_offset` | CHECK | 3 | `(day_offset) = (1)` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| season_program_session | `season_program_session_rakats_min` | CHECK | 5 | `(rakats) >= (1)` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_program_session | `season_program_session_rakats_min` | CHECK | 5 | `(rakats) <= (100)` | TFN | rows 2 and 4 | impossible (proven) | impossible (proven) |
| season_program_session | `season_program_session_khatam_range` | CHECK | 5 | `(khatam_night) >= (1)` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_program_session | `season_program_session_khatam_range` | CHECK | 5 | `(khatam_night) <= (30)` | TFN | rows 2 and 4 | impossible (proven) | impossible (proven) |
| season_program_session | `season_program_session_start_range` | CHECK | 5 | `(start_night) >= (1)` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_program_session | `season_program_session_start_range` | CHECK | 5 | `(start_night) <= (30)` | TFN | rows 2 and 4 | impossible (proven) | impossible (proven) |
| season_session_person | `season_session_person_ordinal_min` | CHECK | 3 | `ordinal >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_session_person | `season_session_person_name_not_blank` | CHECK | 2 | `length(trim(name)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| stewardship_request | `stewardship_request_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| stewardship_request | `stewardship_request_reason_not_blank` | CHECK | 2 | `length(trim(reason)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| stewardship_request | `stewardship_request_status_closed` | CHECK | 5 | `(status) = ('pending')` | TF | rows 1 and 5 | impossible (proven) | impossible (proven) |
| stewardship_request | `stewardship_request_status_closed` | CHECK | 5 | `(status) = ('approved')` | TF | rows 2 and 5 | impossible (proven) | impossible (proven) |
| stewardship_request | `stewardship_request_status_closed` | CHECK | 5 | `(status) = ('rejected')` | TF | rows 3 and 5 | impossible (proven) | impossible (proven) |
| stewardship_request | `stewardship_request_status_closed` | CHECK | 5 | `(status) = ('withdrawn')` | TF | rows 4 and 5 | impossible (proven) | impossible (proven) |
| stewardship_request | `stewardship_request_pending_undecided` | CHECK | 4 | `status <> 'pending'` | TF | rows 4 and 2 | rows 3 and 1 | impossible (proven) |
| stewardship_request | `stewardship_request_pending_undecided` | CHECK | 4 | `decided_at IS NULL` | TF | rows 1 and 2 | rows 3 and 4 | impossible (proven) |
| stewardship_request | `stewardship_request_revision_min` | CHECK | 3 | `revision >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| stewardship_request | `stewardship_request_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| stewardship_request | `stewardship_request_updated_ms` | CHECK | 3 | `updated_at >= created_at` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| stewardship_request | `stewardship_request_one_pending_uq` | index WHERE | 2 | `status = 'pending'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| stewardship_request | `stewardship_request_pending_ix` | index WHERE | 2 | `status = 'pending'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| stewardship_grant | `stewardship_grant_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| stewardship_grant | `stewardship_grant_granted_ms` | CHECK | 4 | `granted_at > 0` | TFN | rows 3 and 1 | impossible (proven) | impossible (proven) |
| stewardship_grant | `stewardship_grant_revoked_after` | CHECK | 8 | `revoked_at >= granted_at` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| stewardship_grant | `stewardship_grant_one_active_uq` | index WHERE | 2 | `revoked_at IS NULL` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| stewardship_grant | `stewardship_grant_mosque_active_ix` | index WHERE | 2 | `revoked_at IS NULL` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| community_follow | `community_follow_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| community_review | `community_review_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| community_review | `community_review_benefited_bool` | CHECK | 3 | `(benefited_by_jamaat) = (0)` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| community_review | `community_review_benefited_bool` | CHECK | 3 | `(benefited_by_jamaat) = (1)` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| community_review | `community_review_status_closed` | CHECK | 5 | `(status) = ('pending')` | TF | rows 1 and 5 | impossible (proven) | impossible (proven) |
| community_review | `community_review_status_closed` | CHECK | 5 | `(status) = ('published')` | TF | rows 2 and 5 | impossible (proven) | impossible (proven) |
| community_review | `community_review_status_closed` | CHECK | 5 | `(status) = ('rejected')` | TF | rows 3 and 5 | impossible (proven) | impossible (proven) |
| community_review | `community_review_status_closed` | CHECK | 5 | `(status) = ('removed')` | TF | rows 4 and 5 | impossible (proven) | impossible (proven) |
| community_review | `community_review_revision_min` | CHECK | 3 | `revision >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| community_review | `community_review_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| community_review | `community_review_updated_ms` | CHECK | 3 | `updated_at >= created_at` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| community_review | `community_review_pending_ix` | index WHERE | 2 | `status = 'pending'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| community_event | `community_event_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| community_event | `community_event_title_not_blank` | CHECK | 2 | `length(trim(title)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| community_event | `community_event_starts_ms` | CHECK | 3 | `starts_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| community_event | `community_event_ends_after` | CHECK | 4 | `ends_at >= starts_at` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| community_event | `community_event_status_closed` | CHECK | 4 | `(status) = ('published')` | TF | rows 1 and 4 | impossible (proven) | impossible (proven) |
| community_event | `community_event_status_closed` | CHECK | 4 | `(status) = ('cancelled')` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| community_event | `community_event_status_closed` | CHECK | 4 | `(status) = ('removed')` | TF | rows 3 and 4 | impossible (proven) | impossible (proven) |
| community_event | `community_event_revision_min` | CHECK | 3 | `revision >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| community_event | `community_event_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| community_event | `community_event_updated_ms` | CHECK | 3 | `updated_at >= created_at` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| community_event_translation | `community_event_translation_title_not_blank` | CHECK | 2 | `length(trim(title)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_audit_log | `platform_audit_log_occurred_ms` | CHECK | 3 | `occurred_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| platform_audit_log | `platform_audit_log_channel_closed` | CHECK | 6 | `(channel) = ('web')` | TF | rows 1 and 5 | impossible (proven) | impossible (proven) |
| platform_audit_log | `platform_audit_log_channel_closed` | CHECK | 6 | `(channel) = ('mobile')` | TF | rows 2 and 5 | impossible (proven) | impossible (proven) |
| platform_audit_log | `platform_audit_log_channel_closed` | CHECK | 6 | `(channel) = ('mcp')` | TF | rows 6 and 5 | impossible (proven) | impossible (proven) |
| platform_audit_log | `platform_audit_log_channel_closed` | CHECK | 6 | `(channel) = ('system')` | TF | rows 3 and 5 | impossible (proven) | impossible (proven) |
| platform_audit_log | `platform_audit_log_channel_closed` | CHECK | 6 | `(channel) = ('import')` | TF | rows 4 and 5 | impossible (proven) | impossible (proven) |
| platform_audit_log | `platform_audit_log_mcp_client` | CHECK | 4 | `channel <> 'mcp'` | TF | rows 1 and 3 | rows 2 and 4 | impossible (proven) |
| platform_audit_log | `platform_audit_log_mcp_client` | CHECK | 4 | `client_id IS NOT NULL` | TF | rows 4 and 3 | rows 2 and 1 | impossible (proven) |
| platform_audit_log | `platform_audit_log_action_format` | CHECK | 2 | `action GLOB '[a-z]*.[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_domain_event | `platform_domain_event_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| platform_domain_event | `platform_domain_event_sequence_min` | CHECK | 3 | `sequence >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| platform_domain_event | `platform_domain_event_type_format` | CHECK | 2 | `type GLOB '[a-z]*.[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_domain_event | `platform_domain_event_version_min` | CHECK | 3 | `payload_version >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| platform_domain_event | `platform_domain_event_payload_json` | CHECK | 2 | `json_valid(payload)` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_domain_event | `platform_domain_event_occurred_ms` | CHECK | 3 | `occurred_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| platform_event_consumer | `platform_event_consumer_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_event_consumer | `platform_event_consumer_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_event_delivery | `platform_event_delivery_status_closed` | CHECK | 5 | `(status) = ('pending')` | TF | rows 1 and 5 | impossible (proven) | impossible (proven) |
| platform_event_delivery | `platform_event_delivery_status_closed` | CHECK | 5 | `(status) = ('leased')` | TF | rows 2 and 5 | impossible (proven) | impossible (proven) |
| platform_event_delivery | `platform_event_delivery_status_closed` | CHECK | 5 | `(status) = ('done')` | TF | rows 3 and 5 | impossible (proven) | impossible (proven) |
| platform_event_delivery | `platform_event_delivery_status_closed` | CHECK | 5 | `(status) = ('dead')` | TF | rows 4 and 5 | impossible (proven) | impossible (proven) |
| platform_event_delivery | `platform_event_delivery_attempts_min` | CHECK | 3 | `attempts >= 0` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| platform_event_delivery | `platform_event_delivery_updated_ms` | CHECK | 3 | `updated_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| platform_event_delivery | `platform_event_delivery_claim_ix` | index WHERE | 3 | `(status) = ('pending')` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| platform_event_delivery | `platform_event_delivery_claim_ix` | index WHERE | 3 | `(status) = ('leased')` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| platform_event_delivery | `platform_event_delivery_dead_ix` | index WHERE | 2 | `status = 'dead'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_event_delivery | `platform_event_delivery_done_ix` | index WHERE | 2 | `status = 'done'` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| platform_consumer_position | `platform_consumer_position_sequence_min` | CHECK | 3 | `last_sequence >= 0` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| platform_idempotency_record | `platform_idempotency_record_key_length` | CHECK | 4 | `(length(key)) >= (1)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| platform_idempotency_record | `platform_idempotency_record_key_length` | CHECK | 4 | `(length(key)) <= (255)` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| platform_idempotency_record | `platform_idempotency_record_status_http` | CHECK | 4 | `(response_status) >= (100)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| platform_idempotency_record | `platform_idempotency_record_status_http` | CHECK | 4 | `(response_status) <= (599)` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| platform_idempotency_record | `platform_idempotency_record_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| platform_idempotency_record | `platform_idempotency_record_expires_after` | CHECK | 3 | `expires_at > created_at` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| platform_feed_epoch | `platform_feed_epoch_started_ms` | CHECK | 3 | `started_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| platform_public_change | `platform_public_change_operation_closed` | CHECK | 3 | `(operation) = ('upsert')` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| platform_public_change | `platform_public_change_operation_closed` | CHECK | 3 | `(operation) = ('remove')` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| platform_public_change | `platform_public_change_routes_current_json` | CHECK | 2 | `json_valid(routes_current)` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_public_change | `platform_public_change_routes_previous_json` | CHECK | 2 | `json_valid(routes_previous)` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_public_change | `platform_public_change_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| platform_public_change | `platform_public_change_activation_key_uq` | index WHERE | 2 | `activation_key IS NOT NULL` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_legacy_id_map | `platform_legacy_id_map_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| platform_etl_quarantine | `platform_etl_quarantine_payload_json` | CHECK | 2 | `json_valid(payload)` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_etl_quarantine | `platform_etl_quarantine_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| platform_etl_quarantine | `platform_etl_quarantine_open_ix` | index WHERE | 2 | `resolved_at IS NULL` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_schema_migration | `platform_schema_migration_version_min` | CHECK | 2 | `version >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| platform_schema_migration | `platform_schema_migration_name_not_blank` | CHECK | 2 | `length(trim(name)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_schema_migration | `platform_schema_migration_checksum_length` | CHECK | 3 | `length(checksum) = 64` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| platform_schema_migration | `platform_schema_migration_checksum_hex` | CHECK | 2 | `checksum NOT GLOB '*[^0-9a-f]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_schema_migration | `platform_schema_migration_applied_ms` | CHECK | 3 | `applied_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| platform_schema_deprecation | `platform_schema_deprecation_deprecated_ms` | CHECK | 3 | `deprecated_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| access_resource_type | `access_resource_type_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_resource_type | `access_resource_type_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_.]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_action | `access_action_account_required_bool` | CHECK | 4 | `(account_required) = (0)` | TFN | rows 1 and 3 | impossible (proven) | impossible (proven) |
| access_action | `access_action_account_required_bool` | CHECK | 4 | `(account_required) = (1)` | TFN | rows 2 and 3 | impossible (proven) | impossible (proven) |
| access_action | `access_action_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_action | `access_action_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_.]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_action | `access_action_code_dotted` | CHECK | 2 | `code GLOB '*.*.*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_attribute | `access_attribute_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_attribute | `access_attribute_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_attribute | `access_attribute_holder_closed` | CHECK | 5 | `(holder) = ('subject')` | TF | rows 1 and 5 | impossible (proven) | impossible (proven) |
| access_attribute | `access_attribute_holder_closed` | CHECK | 5 | `(holder) = ('resource')` | TF | rows 2 and 5 | impossible (proven) | impossible (proven) |
| access_attribute | `access_attribute_holder_closed` | CHECK | 5 | `(holder) = ('action')` | TF | rows 3 and 5 | impossible (proven) | impossible (proven) |
| access_attribute | `access_attribute_holder_closed` | CHECK | 5 | `(holder) = ('environment')` | TF | rows 4 and 5 | impossible (proven) | impossible (proven) |
| access_attribute | `access_attribute_value_type_closed` | CHECK | 3 | `(value_type) = ('text')` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| access_attribute | `access_attribute_value_type_closed` | CHECK | 3 | `(value_type) = ('integer')` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| access_attribute | `access_attribute_source_closed` | CHECK | 4 | `(source) = ('assigned')` | TF | rows 1 and 4 | impossible (proven) | impossible (proven) |
| access_attribute | `access_attribute_source_closed` | CHECK | 4 | `(source) = ('derived')` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| access_attribute | `access_attribute_source_closed` | CHECK | 4 | `(source) = ('supplied')` | TF | rows 3 and 4 | impossible (proven) | impossible (proven) |
| access_subject_attribute | `access_subject_attribute_valid_from_ms` | CHECK | 4 | `valid_from > 0` | TFN | rows 3 and 1 | impossible (proven) | impossible (proven) |
| access_subject_attribute | `access_subject_attribute_valid_window` | CHECK | 8 | `valid_until > valid_from` | TFN | rows 3 and 1 | impossible (proven) | impossible (proven) |
| access_subject_attribute | `access_subject_attribute_granted_ms` | CHECK | 3 | `granted_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| access_subject_attribute | `access_subject_attribute_revoked_after` | CHECK | 4 | `revoked_at >= granted_at` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| access_subject_attribute | `access_subject_attribute_revoked_by_pair` | CHECK | 4 | `revoked_at IS NULL` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| access_subject_attribute | `access_subject_attribute_revoked_by_pair` | CHECK | 4 | `revoked_by IS NULL` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_subject_attribute | `access_subject_attribute_reason_not_blank` | CHECK | 2 | `length(trim(reason)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_subject_attribute | `access_subject_attribute_one_active_uq` | index WHERE | 2 | `revoked_at IS NULL` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_resource_attribute | `access_resource_attribute_resource_id_length` | CHECK | 4 | `(length(resource_id)) >= (1)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| access_resource_attribute | `access_resource_attribute_resource_id_length` | CHECK | 4 | `(length(resource_id)) <= (255)` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| access_resource_attribute | `access_resource_attribute_valid_from_ms` | CHECK | 4 | `valid_from > 0` | TFN | rows 3 and 1 | impossible (proven) | impossible (proven) |
| access_resource_attribute | `access_resource_attribute_valid_window` | CHECK | 8 | `valid_until > valid_from` | TFN | rows 3 and 1 | impossible (proven) | impossible (proven) |
| access_resource_attribute | `access_resource_attribute_granted_ms` | CHECK | 3 | `granted_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| access_resource_attribute | `access_resource_attribute_revoked_after` | CHECK | 4 | `revoked_at >= granted_at` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| access_resource_attribute | `access_resource_attribute_revoked_by_pair` | CHECK | 4 | `revoked_at IS NULL` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| access_resource_attribute | `access_resource_attribute_revoked_by_pair` | CHECK | 4 | `revoked_by IS NULL` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_resource_attribute | `access_resource_attribute_reason_not_blank` | CHECK | 2 | `length(trim(reason)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_resource_attribute | `access_resource_attribute_one_active_uq` | index WHERE | 2 | `revoked_at IS NULL` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_policy | `access_policy_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_policy | `access_policy_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_.]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_policy | `access_policy_version_min` | CHECK | 3 | `version >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| access_policy | `access_policy_effect_closed` | CHECK | 3 | `(effect) = ('permit')` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| access_policy | `access_policy_effect_closed` | CHECK | 3 | `(effect) = ('deny')` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| access_policy | `access_policy_all_actions_bool` | CHECK | 3 | `(all_actions) = (0)` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| access_policy | `access_policy_all_actions_bool` | CHECK | 3 | `(all_actions) = (1)` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| access_policy | `access_policy_description_not_blank` | CHECK | 2 | `length(trim(description)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_policy | `access_policy_valid_from_ms` | CHECK | 4 | `valid_from > 0` | TFN | rows 3 and 1 | impossible (proven) | impossible (proven) |
| access_policy | `access_policy_valid_window` | CHECK | 8 | `valid_until > valid_from` | TFN | rows 3 and 1 | impossible (proven) | impossible (proven) |
| access_policy | `access_policy_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| access_policy_condition | `access_policy_condition_position_min` | CHECK | 3 | `position >= 0` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| access_policy_condition | `access_policy_condition_operator_closed` | CHECK | 9 | `(operator) = ('eq')` | TF | rows 3 and 9 | impossible (proven) | impossible (proven) |
| access_policy_condition | `access_policy_condition_operator_closed` | CHECK | 9 | `(operator) = ('ne')` | TF | rows 4 and 9 | impossible (proven) | impossible (proven) |
| access_policy_condition | `access_policy_condition_operator_closed` | CHECK | 9 | `(operator) = ('lt')` | TF | rows 5 and 9 | impossible (proven) | impossible (proven) |
| access_policy_condition | `access_policy_condition_operator_closed` | CHECK | 9 | `(operator) = ('le')` | TF | rows 6 and 9 | impossible (proven) | impossible (proven) |
| access_policy_condition | `access_policy_condition_operator_closed` | CHECK | 9 | `(operator) = ('gt')` | TF | rows 7 and 9 | impossible (proven) | impossible (proven) |
| access_policy_condition | `access_policy_condition_operator_closed` | CHECK | 9 | `(operator) = ('ge')` | TF | rows 8 and 9 | impossible (proven) | impossible (proven) |
| access_policy_condition | `access_policy_condition_operator_closed` | CHECK | 9 | `(operator) = ('present')` | TF | rows 1 and 9 | impossible (proven) | impossible (proven) |
| access_policy_condition | `access_policy_condition_operator_closed` | CHECK | 9 | `(operator) = ('absent')` | TF | rows 2 and 9 | impossible (proven) | impossible (proven) |
| access_policy_condition | `access_policy_condition_right_shape` | CHECK | 7 | `(operator IN ('present', 'absent')) + (right_attribute IS NOT NULL) + (right_value IS NOT NULL) = 1` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| access_policy_retirement | `access_policy_retirement_retired_ms` | CHECK | 3 | `retired_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| access_policy_retirement | `access_policy_retirement_reason_not_blank` | CHECK | 2 | `length(trim(reason)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_decision_log | `access_decision_log_occurred_ms` | CHECK | 3 | `occurred_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| access_decision_log | `access_decision_log_reason_closed` | CHECK | 4 | `(reason) = ('permit_policy')` | TF | rows 1 and 4 | impossible (proven) | impossible (proven) |
| access_decision_log | `access_decision_log_reason_closed` | CHECK | 4 | `(reason) = ('deny_policy')` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| access_decision_log | `access_decision_log_reason_closed` | CHECK | 4 | `(reason) = ('no_policy')` | TF | rows 3 and 4 | impossible (proven) | impossible (proven) |
| access_decision_log | `access_decision_log_policy_named` | CHECK | 4 | `reason IS 'no_policy'` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| access_decision_log | `access_decision_log_policy_named` | CHECK | 4 | `policy_id IS NULL` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_protocol_version | `mcp_protocol_version_code_format` | CHECK | 2 | `code GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_client | `mcp_client_client_id_length` | CHECK | 4 | `(length(client_id)) >= (1)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_client | `mcp_client_client_id_length` | CHECK | 4 | `(length(client_id)) <= (2048)` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| mcp_client | `mcp_client_registration_closed` | CHECK | 4 | `(registration) = ('metadata_document')` | TF | rows 1 and 4 | impossible (proven) | impossible (proven) |
| mcp_client | `mcp_client_registration_closed` | CHECK | 4 | `(registration) = ('pre_registered')` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| mcp_client | `mcp_client_registration_closed` | CHECK | 4 | `(registration) = ('dynamic')` | TF | rows 3 and 4 | impossible (proven) | impossible (proven) |
| mcp_client | `mcp_client_name_not_blank` | CHECK | 3 | `length(trim(name)) > 0` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_client | `mcp_client_metadata_json` | CHECK | 3 | `json_valid(metadata_json)` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_client | `mcp_client_fetched_ms` | CHECK | 4 | `metadata_fetched_at > 0` | TFN | rows 3 and 1 | impossible (proven) | impossible (proven) |
| mcp_client | `mcp_client_first_seen_ms` | CHECK | 3 | `first_seen_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| mcp_client | `mcp_client_blocked_after` | CHECK | 4 | `blocked_at >= first_seen_at` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_scope | `mcp_scope_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_scope | `mcp_scope_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_.:]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_grant | `mcp_grant_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_grant | `mcp_grant_resource_length` | CHECK | 4 | `(length(resource)) >= (1)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_grant | `mcp_grant_resource_length` | CHECK | 4 | `(length(resource)) <= (2048)` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| mcp_grant | `mcp_grant_granted_ms` | CHECK | 3 | `granted_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| mcp_grant | `mcp_grant_revoked_after` | CHECK | 4 | `revoked_at >= granted_at` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_grant | `mcp_grant_one_active_uq` | index WHERE | 2 | `revoked_at IS NULL` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_token | `mcp_token_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_token | `mcp_token_kind_closed` | CHECK | 3 | `(kind) = ('access')` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| mcp_token | `mcp_token_kind_closed` | CHECK | 3 | `(kind) = ('refresh')` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| mcp_token | `mcp_token_sha256_length` | CHECK | 3 | `length(token_sha256) = 64` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_token | `mcp_token_sha256_hex` | CHECK | 2 | `token_sha256 NOT GLOB '*[^0-9a-f]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_token | `mcp_token_issued_ms` | CHECK | 3 | `issued_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| mcp_token | `mcp_token_expires_after` | CHECK | 3 | `expires_at > issued_at` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| mcp_token | `mcp_token_revoked_after` | CHECK | 4 | `revoked_at >= issued_at` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_primitive | `mcp_primitive_kind_closed` | CHECK | 4 | `(kind) = ('tool')` | TF | rows 1 and 4 | impossible (proven) | impossible (proven) |
| mcp_primitive | `mcp_primitive_kind_closed` | CHECK | 4 | `(kind) = ('resource')` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| mcp_primitive | `mcp_primitive_kind_closed` | CHECK | 4 | `(kind) = ('prompt')` | TF | rows 3 and 4 | impossible (proven) | impossible (proven) |
| mcp_primitive | `mcp_primitive_name_length` | CHECK | 4 | `(length(name)) >= (1)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_primitive | `mcp_primitive_name_length` | CHECK | 4 | `(length(name)) <= (255)` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| mcp_primitive_translation | `mcp_primitive_translation_title_not_blank` | CHECK | 2 | `length(trim(title)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_input_kind | `mcp_input_kind_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_input_kind | `mcp_input_kind_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_/]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_call | `mcp_call_occurred_ms` | CHECK | 3 | `occurred_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| mcp_call | `mcp_call_method_start` | CHECK | 2 | `method GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_call | `mcp_call_method_chars` | CHECK | 2 | `method NOT GLOB '*[^A-Za-z0-9_/]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_call | `mcp_call_outcome_closed` | CHECK | 5 | `(outcome) = ('result')` | TF | rows 1 and 5 | impossible (proven) | impossible (proven) |
| mcp_call | `mcp_call_outcome_closed` | CHECK | 5 | `(outcome) = ('error')` | TF | rows 2 and 5 | impossible (proven) | impossible (proven) |
| mcp_call | `mcp_call_outcome_closed` | CHECK | 5 | `(outcome) = ('input_required')` | TF | rows 3 and 5 | impossible (proven) | impossible (proven) |
| mcp_call | `mcp_call_outcome_closed` | CHECK | 5 | `(outcome) = ('task')` | TF | rows 4 and 5 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_key_length` | CHECK | 4 | `(length(input_key)) >= (1)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_key_length` | CHECK | 4 | `(length(input_key)) <= (255)` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_mode_closed` | CHECK | 3 | `(mode) = ('form')` | TF | rows 1 and 3 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_mode_closed` | CHECK | 3 | `(mode) = ('url')` | TF | rows 2 and 3 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_message_not_blank` | CHECK | 2 | `length(trim(message)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_schema_json` | CHECK | 3 | `json_valid(requested_schema)` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_form_has_schema` | CHECK | 4 | `mode IS 'form'` | TF | rows 1 and 4 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_form_has_schema` | CHECK | 4 | `requested_schema IS NOT NULL` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_url_has_url` | CHECK | 4 | `mode IS 'url'` | TF | rows 3 and 2 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_url_has_url` | CHECK | 4 | `url IS NOT NULL` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_url_scheme` | CHECK | 3 | `url GLOB 'http*://*'` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_origin_length` | CHECK | 3 | `length(origin_sha256) = 64` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_origin_sha256_hex` | CHECK | 2 | `origin_sha256 NOT GLOB '*[^0-9a-f]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_status_closed` | CHECK | 6 | `(status) = ('pending')` | TF | rows 1 and 6 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_status_closed` | CHECK | 6 | `(status) = ('accepted')` | TF | rows 2 and 6 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_status_closed` | CHECK | 6 | `(status) = ('declined')` | TF | rows 3 and 6 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_status_closed` | CHECK | 6 | `(status) = ('cancelled')` | TF | rows 4 and 6 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_status_closed` | CHECK | 6 | `(status) = ('expired')` | TF | rows 5 and 6 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_response_json` | CHECK | 3 | `json_valid(response_content)` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_expires_after` | CHECK | 3 | `expires_at > created_at` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_responded_after` | CHECK | 4 | `responded_at >= created_at` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_pending_unanswered` | CHECK | 4 | `status <> 'pending'` | TF | rows 4 and 2 | rows 3 and 1 | impossible (proven) |
| mcp_input_request | `mcp_input_request_pending_unanswered` | CHECK | 4 | `responded_at IS NULL` | TF | rows 1 and 2 | rows 3 and 4 | impossible (proven) |
| mcp_input_request | `mcp_input_request_opened_by_actor` | CHECK | 4 | `url_opened_by = actor_id` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_expiry_ix` | index WHERE | 2 | `status = 'pending'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_id_length` | CHECK | 4 | `(length(id)) >= (1)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_id_length` | CHECK | 4 | `(length(id)) <= (255)` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_status_closed` | CHECK | 6 | `(status) = ('working')` | TF | rows 1 and 6 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_status_closed` | CHECK | 6 | `(status) = ('input_required')` | TF | rows 2 and 6 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_status_closed` | CHECK | 6 | `(status) = ('completed')` | TF | rows 3 and 6 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_status_closed` | CHECK | 6 | `(status) = ('failed')` | TF | rows 4 and 6 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_status_closed` | CHECK | 6 | `(status) = ('cancelled')` | TF | rows 5 and 6 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_ttl_min` | CHECK | 4 | `ttl_ms >= 1` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_poll_min` | CHECK | 4 | `poll_interval_ms >= 1` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_result_json` | CHECK | 3 | `json_valid(result_json)` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_revision_min` | CHECK | 3 | `revision >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_updated_ms` | CHECK | 3 | `updated_at >= created_at` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_expires_after` | CHECK | 4 | `expires_at > created_at` | TFN | rows 3 and 1 | impossible (proven) | impossible (proven) |
| access_resource_type_label | `access_resource_type_label_label_not_blank` | CHECK | 2 | `length(trim(label)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_action_label | `access_action_label_label_not_blank` | CHECK | 2 | `length(trim(label)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_attribute_label | `access_attribute_label_label_not_blank` | CHECK | 2 | `length(trim(label)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| mcp_scope_label | `mcp_scope_label_label_not_blank` | CHECK | 2 | `length(trim(label)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| access_subject_attribute | `access_subject_attribute_kind_check` | trigger WHEN | 2 | `(SELECT holder \|\| '/' \|\| source FROM access_attribute WHERE code = NEW.attribute) IS NOT 'subject/assigned'` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| access_subject_attribute | `access_subject_attribute_type_check` | trigger WHEN | 2 | `(SELECT value_type FROM access_attribute WHERE code = NEW.attribute) IS NOT typeof(NEW.value)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| access_resource_attribute | `access_resource_attribute_kind_check` | trigger WHEN | 2 | `(SELECT holder \|\| '/' \|\| source FROM access_attribute WHERE code = NEW.attribute) IS NOT 'resource/assigned'` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| access_resource_attribute | `access_resource_attribute_type_check` | trigger WHEN | 2 | `(SELECT value_type FROM access_attribute WHERE code = NEW.attribute) IS NOT typeof(NEW.value)` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| access_policy_condition | `access_policy_condition_type_check` | trigger WHEN | 3 | `(SELECT count(*) FROM access_attribute AS a WHERE a.code = NEW.left_attribute
      AND NEW.right_value IS NOT NULL AND a.value_type IS NOT typeof(NEW.right_value)) = 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| platform_lifecycle_transition | `platform_lifecycle_transition_from_final` | trigger WHEN | 3 | `(SELECT is_final FROM platform_lifecycle_state WHERE lifecycle = NEW.lifecycle AND state = NEW.from_state) = 1` | TFN | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_status_start` | trigger WHEN | 3 | `(SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'directory_mosque' AND state = NEW.status) = 0` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque | `directory_mosque_status_move` | trigger WHEN | 4 | `(SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'directory_mosque' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'directory_mosque' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_state_start` | trigger WHEN | 3 | `(SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'media_asset' AND state = NEW.state) = 0` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| media_asset | `media_asset_state_move` | trigger WHEN | 4 | `(SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'media_asset' AND s.state = NEW.state
      AND s.state IS NOT OLD.state AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'media_asset' AND t.from_state = OLD.state AND t.to_state = NEW.state)) = 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| media_job | `media_job_status_start` | trigger WHEN | 3 | `(SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'media_job' AND state = NEW.status) = 0` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| media_job | `media_job_status_move` | trigger WHEN | 4 | `(SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'media_job' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'media_job' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque_media | `directory_mosque_media_status_start` | trigger WHEN | 3 | `(SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'directory_mosque_media' AND state = NEW.status) = 0` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque_media | `directory_mosque_media_status_move` | trigger WHEN | 4 | `(SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'directory_mosque_media' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'directory_mosque_media' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_status_start` | trigger WHEN | 3 | `(SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'schedule_slot' AND state = NEW.status) = 0` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_status_move` | trigger WHEN | 4 | `(SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'schedule_slot' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'schedule_slot' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_program | `season_program_status_start` | trigger WHEN | 3 | `(SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'season_program' AND state = NEW.status) = 0` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| season_program | `season_program_status_move` | trigger WHEN | 4 | `(SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'season_program' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'season_program' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| stewardship_request | `stewardship_request_status_start` | trigger WHEN | 3 | `(SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'stewardship_request' AND state = NEW.status) = 0` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| stewardship_request | `stewardship_request_status_move` | trigger WHEN | 4 | `(SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'stewardship_request' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'stewardship_request' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| community_review | `community_review_status_start` | trigger WHEN | 3 | `(SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'community_review' AND state = NEW.status) = 0` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| community_review | `community_review_status_move` | trigger WHEN | 4 | `(SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'community_review' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'community_review' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| community_event | `community_event_status_start` | trigger WHEN | 3 | `(SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'community_event' AND state = NEW.status) = 0` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| community_event | `community_event_status_move` | trigger WHEN | 4 | `(SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'community_event' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'community_event' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| platform_event_delivery | `platform_event_delivery_status_start` | trigger WHEN | 3 | `(SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'platform_event_delivery' AND state = NEW.status) = 0` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| platform_event_delivery | `platform_event_delivery_status_move` | trigger WHEN | 4 | `(SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'platform_event_delivery' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'platform_event_delivery' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_status_start` | trigger WHEN | 3 | `(SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'mcp_input_request' AND state = NEW.status) = 0` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_input_request | `mcp_input_request_status_move` | trigger WHEN | 4 | `(SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'mcp_input_request' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'mcp_input_request' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_status_start` | trigger WHEN | 3 | `(SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'mcp_task' AND state = NEW.status) = 0` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| mcp_task | `mcp_task_status_move` | trigger WHEN | 4 | `(SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'mcp_task' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'mcp_task' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| identity_notification_channel_label | `identity_notification_channel_label_label_not_blank` | CHECK | 2 | `length(trim(label)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_admin_level_label | `directory_admin_level_label_label_not_blank` | CHECK | 2 | `length(trim(label)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_facility_kind_label | `directory_facility_kind_label_label_not_blank` | CHECK | 2 | `length(trim(label)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_staff_role_label | `directory_staff_role_label_label_not_blank` | CHECK | 2 | `length(trim(label)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_time_kind_label | `schedule_time_kind_label_label_not_blank` | CHECK | 2 | `length(trim(label)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_program_kind_label | `season_program_kind_label_label_not_blank` | CHECK | 2 | `length(trim(label)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| season_session_kind_label | `season_session_kind_label_label_not_blank` | CHECK | 2 | `length(trim(label)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| platform_event_consumer_label | `platform_event_consumer_label_label_not_blank` | CHECK | 2 | `length(trim(label)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_revision_belongs_insert` | trigger WHEN | 3 | `(SELECT slot_id FROM schedule_revision WHERE id = NEW.current_revision_id) IS NOT NEW.id` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| schedule_slot | `schedule_slot_revision_belongs` | trigger WHEN | 3 | `(SELECT slot_id FROM schedule_revision WHERE id = NEW.current_revision_id) IS NOT NEW.id` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque_link | `directory_mosque_link_kind_not_blank` | CHECK | 2 | `length(trim(kind)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque_link | `directory_mosque_link_url_not_blank` | CHECK | 2 | `length(trim(url)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| directory_mosque_link | `directory_mosque_link_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| community_event_category | `community_event_category_code_start` | CHECK | 2 | `code GLOB '[a-z]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| community_event_category | `community_event_category_code_chars` | CHECK | 2 | `code NOT GLOB '*[^a-z0-9_]*'` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| community_event | `community_event_category_ix` | index WHERE | 2 | `category IS NOT NULL` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| giving_campaign | `giving_campaign_id_uuid` | CHECK | 3 | `length(id) = 36` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| giving_campaign | `giving_campaign_title_not_blank` | CHECK | 2 | `length(trim(title)) > 0` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| giving_campaign | `giving_campaign_goal_min` | CHECK | 4 | `goal_minor > 0` | TFN | rows 3 and 1 | impossible (proven) | impossible (proven) |
| giving_campaign | `giving_campaign_currency_length` | CHECK | 2 | `length(currency) = 3` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| giving_campaign | `giving_campaign_currency_upper` | CHECK | 2 | `currency = upper(currency)` | TF | rows 1 and 2 | impossible (proven) | impossible (proven) |
| giving_campaign | `giving_campaign_status_closed` | CHECK | 4 | `(status) = ('draft')` | TF | rows 1 and 4 | impossible (proven) | impossible (proven) |
| giving_campaign | `giving_campaign_status_closed` | CHECK | 4 | `(status) = ('published')` | TF | rows 2 and 4 | impossible (proven) | impossible (proven) |
| giving_campaign | `giving_campaign_status_closed` | CHECK | 4 | `(status) = ('closed')` | TF | rows 3 and 4 | impossible (proven) | impossible (proven) |
| giving_campaign | `giving_campaign_revision_min` | CHECK | 3 | `revision >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| giving_campaign | `giving_campaign_created_ms` | CHECK | 3 | `created_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
| giving_campaign | `giving_campaign_updated_ms` | CHECK | 3 | `updated_at >= created_at` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| giving_campaign | `giving_campaign_status_start` | trigger WHEN | 3 | `(SELECT is_initial FROM platform_lifecycle_state WHERE lifecycle = 'giving_campaign' AND state = NEW.status) = 0` | TFN | rows 2 and 1 | impossible (proven) | impossible (proven) |
| giving_campaign | `giving_campaign_status_move` | trigger WHEN | 4 | `(SELECT count(*) FROM platform_lifecycle_state AS s WHERE s.lifecycle = 'giving_campaign' AND s.state = NEW.status
      AND s.state IS NOT OLD.status AND NOT EXISTS (SELECT 1 FROM platform_lifecycle_transition AS t
      WHERE t.lifecycle = 'giving_campaign' AND t.from_state = OLD.status AND t.to_state = NEW.status)) = 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque_capacity | `directory_mosque_capacity_min` | CHECK | 3 | `capacity >= 1` | TF | rows 2 and 1 | impossible (proven) | impossible (proven) |
| directory_mosque_capacity | `directory_mosque_capacity_updated_ms` | CHECK | 3 | `updated_at > 0` | TF | rows 3 and 1 | impossible (proven) | impossible (proven) |
