# Legacy map: old schema to new schema

Old: the tables and columns of the legacy application, by name only. New:
`adapters/sqlite/migrations/0001_baseline.sql` and `adapters/sqlite/projections.sql`.

A row marked "unclear" has no settled target. Each is an open decision for the owner
(`database-design.md`, section 13); nothing here guesses one.

General notes that apply to every table:

- Old timestamps become INTEGER Unix milliseconds.
- Old booleans become INTEGER 0 or 1.
- New prayer times are INTEGER minutes 0..1439 plus a day offset of 0 or 1.
- Every new id is a UUIDv7 in a 16-byte BLOB. `platform_legacy_id_map` (source_table, source_id, target_table, target_id) pairs each old id with its new id. A user's old id is personal data: its map row is deleted when the user is erased, and the old id is how the erasure finds rows of `platform_etl_quarantine`.
- Each mosque is loaded into the cell of its country's region (an old mosque outside Bangladesh goes to the cell of its country, not to `bd`; the import sets `subdivision` where the old data gives the district or division), and each user into the cell of their home region (`database-design.md`, section 18). Which region an old user belongs to is an open decision.
- `platform_etl_quarantine` can hold a row that cannot be converted.
- The new schema has no CASCADE.

#### sessions

| Old column | New table.column | Note |
|---|---|---|
| sid | not migrated | Sessions are held by the auth provider (Better Auth generates its own tables). |
| sess | not migrated | Held by the auth provider. |
| expire | not migrated | Held by the auth provider. |

#### users

| Old column | New table.column | Note |
|---|---|---|
| id | identity_actor.id | Row with kind = 'user' and a new UUIDv7. The Better Auth user id goes to identity_actor_login. platform_legacy_id_map pairs old and new ids. |
| email | not migrated | Held by the auth provider. No email column in the identity context. |
| password | not migrated | Held by the auth provider. The new schema stores no password. |
| first_name | unclear: no first-name column | Nearest is identity_profile.display_name. The auth provider may hold a name. |
| last_name | unclear: no last-name column | Nearest is identity_profile.display_name. The auth provider may hold a name. |
| profile_image_url | unclear: no profile image column | media_asset has uploaded_by but no link to a profile. The auth provider may hold it. |
| created_at | identity_actor_account | identity_actor has no created_at: a home-only, deletable account row keeps it. |
| updated_at | unclear: identity_actor has no updated_at | Nearest is identity_profile.updated_at. |

#### profiles

| Old column | New table.column | Note |
|---|---|---|
| user_id | identity_profile.actor_id | Also the key of identity_profile_private.actor_id and identity_notification_preference.actor_id. |
| display_name | identity_profile.display_name | Blank values are refused by a CHECK; store NULL instead. |
| role | access_subject_attribute.value | Row with attribute = 'platform_role'. Role values are not seeded in 0001. A mosque admin is also expressed by stewardship_grant, which feeds the derived attribute steward_of_mosque. |
| whatsapp_number | identity_profile_private.whatsapp_number | Must start with '+' and hold only digits, at most 16 characters. |
| email_notifications | identity_notification_preference.enabled | Row with channel = 'email'. |
| whatsapp_notifications | identity_notification_preference.enabled | Row with channel = 'whatsapp'. |
| created_at | identity_profile.created_at | |
| updated_at | identity_profile.updated_at | Also usable for identity_profile_private.updated_at and identity_notification_preference.updated_at. |

#### mosques

| Old column | New table.column | Note |
|---|---|---|
| id | directory_mosque.id | New id is a UUID. platform_legacy_id_map can pair old and new ids. |
| name | directory_mosque.name | |
| address | directory_mosque.address | Nullable in the new table. |
| city | directory_mosque.legacy_city | Free text. directory_mosque.admin_area_id (references directory_admin_area) is the structured place. |
| timezone | directory_mosque.timezone | No default in the new table. |
| latitude | directory_mosque.lat | Text becomes REAL, range -90..90. lat and lng must both be set or both NULL. |
| longitude | directory_mosque.lng | Text becomes REAL, range -180..180. |
| fajr_time | schedule_revision_time.minute | Row with kind = 'fajr', under a schedule_slot and schedule_revision (origin = 'import') of schedule_mosque_schedule. |
| dhuhr_time | schedule_revision_time.minute | Row with kind = 'dhuhr'. Same path as fajr_time. |
| asr_time | schedule_revision_time.minute | Row with kind = 'asr'. Same path as fajr_time. |
| maghrib_time | schedule_revision_time.minute | Row with kind = 'maghrib'. Same path as fajr_time. |
| isha_time | schedule_revision_time.minute | Row with kind = 'isha'. Same path as fajr_time. |
| jummah_khatib_name | directory_mosque_staff.name | Row with role = 'jummah_khatib'. |
| jummah_time | schedule_revision_time.minute | Row with kind = 'jummah'. |
| khutbah_bangla_start_time | schedule_revision_time.minute | Row with kind = 'jummah_talk' (talk in the local language). |
| khutbah_arabic_start_time | schedule_revision_time.minute | Row with kind = 'jummah_khutbah'. |
| taraweeh_imams | season_session_person.name, season_session_person.details | One row per array item, ordered by ordinal, under a season_program_session with kind = 'taraweeh' in a season_program with kind = 'ramadan'. |
| taraweeh_rakats | season_program_session.rakats | Session with kind = 'taraweeh'. Range 1..100. |
| taraweeh_khatam_night | season_program_session.khatam_night | Session with kind = 'taraweeh'. Range 1..30. |
| is_qiyamul_layl_observed | season_program_session.kind | No flag column. Observed means a session row with kind = 'qiyamul_layl' exists. |
| qiyamul_layl_rakats | season_program_session.rakats | Session with kind = 'qiyamul_layl'. |
| qiyamul_layl_time | season_program_session.minute, season_program_session.day_offset | Session with kind = 'qiyamul_layl'. |
| qiyamul_layl_start_from | season_program_session.start_night | Session with kind = 'qiyamul_layl'. Range 1..30. |
| eid_fitr_jamaats | season_program_session.minute, season_program_session.day_offset, season_program_session.location, season_session_person.name | Program kind = 'eid_fitr'. One session with kind = 'eid_jamaat' per array item (ordinal). Each item's time, place and imam name go to these columns. |
| eid_adha_jamaats | season_program_session.minute, season_program_session.day_offset, season_program_session.location, season_session_person.name | Program kind = 'eid_adha'. Same layout as eid_fitr_jamaats. |
| muazzin_name | directory_mosque_staff.name | Row with role = 'muazzin'. |
| muazzin_phone | directory_staff_contact_private.phone | Keyed by the muazzin staff row. |
| imam_name | directory_mosque_staff.name | Row with role = 'imam'. |
| imam_phone | directory_staff_contact_private.phone | Keyed by the imam staff row. |
| khatib_name | directory_mosque_staff.name | Row with role = 'khatib'. |
| khatib_phone | directory_staff_contact_private.phone | Keyed by the khatib staff row. |
| contact_phone | directory_mosque_contact_private.phone | |
| contact_email | directory_mosque_contact_private.email | |
| volunteer_name | directory_mosque_contact_private.volunteer_name | |
| image_urls | media_asset.original_key, directory_mosque_media.asset_id, directory_mosque_media.position | One media_asset per path, linked to the mosque by directory_mosque_media. position keeps the order. |
| has_female_prayer_facility | directory_mosque_facility.kind | Row with kind = 'female_prayer_area' when true. |
| has_learn_tajweed_facility | directory_mosque_facility.kind | Row with kind = 'tajweed_classes' when true. |
| toilet_facility | directory_mosque_facility.audience | Row with kind = 'toilet'. New CHECK allows 'male', 'female', 'both'. |
| wudhu_facility | directory_mosque_facility.audience | Row with kind = 'wudhu'. New CHECK allows 'male', 'female', 'both'. |
| facility_details | directory_mosque.facility_note | Mosque-wide free text. directory_mosque_facility.note is per facility. |
| last_updated_at | directory_mosque.content_updated_at | NOT NULL in the new table. |
| last_updated_by | directory_mosque.content_updated_by | Target must be an identity_actor id. |
| approved | directory_mosque.status | true becomes 'published', false becomes 'pending'. |
| created_at | directory_mosque.created_at | |
| updated_at | directory_mosque.updated_at | |

#### mosque_admins

| Old column | New table.column | Note |
|---|---|---|
| id | stewardship_grant.id | New id is a UUID. platform_legacy_id_map can pair old and new ids. |
| user_id | stewardship_grant.actor_id | |
| mosque_id | stewardship_grant.mosque_id | |
| assigned_at | stewardship_grant.granted_at | |

#### events

| Old column | New table.column | Note |
|---|---|---|
| id | community_event.id | New id is a UUID. platform_legacy_id_map can pair old and new ids. |
| mosque_id | community_event.mosque_id | |
| title | community_event.title | |
| description | community_event.description | |
| event_datetime | community_event.starts_at | |
| created_by | community_event.created_by | |
| created_at | community_event.created_at | |
| updated_at | community_event.updated_at | |

#### follows

| Old column | New table.column | Note |
|---|---|---|
| id | community_follow.id | New id is a UUID. platform_legacy_id_map can pair old and new ids. The follow is loaded into the mosque's cell. |
| user_id | community_follow.actor_id | |
| mosque_id | community_follow.mosque_id | |
| created_at | community_follow.created_at | |

#### mosque_reviews

| Old column | New table.column | Note |
|---|---|---|
| id | community_review.id | New id is a UUID. platform_legacy_id_map can pair old and new ids. |
| mosque_id | community_review.mosque_id | |
| user_id | community_review.actor_id | One review per actor and mosque (unique index). |
| benefited_by_jamaat | community_review.benefited_by_jamaat | |
| comment | community_review.comment | |
| approved | community_review.status | true becomes 'published', false becomes 'pending'. |
| created_at | community_review.created_at | |
| updated_at | community_review.updated_at | |

#### admin_requests

| Old column | New table.column | Note |
|---|---|---|
| id | stewardship_request.id | New id is a UUID. platform_legacy_id_map can pair old and new ids. |
| mosque_id | stewardship_request.mosque_id | |
| user_id | stewardship_request.actor_id | |
| reason | stewardship_request.reason | |
| involvement | stewardship_request.involvement | |
| status | stewardship_request.status | New CHECK allows 'pending', 'approved', 'rejected', 'withdrawn'. |
| reviewed_by | stewardship_request.decided_by | |
| reviewed_at | stewardship_request.decided_at | |
| reviewer_note | stewardship_request.decision_note | |
| created_at | stewardship_request.created_at | |
| updated_at | stewardship_request.updated_at | |

#### notifications

| Old column | New table.column | Note |
|---|---|---|
| id | unclear: no notification table | Nearest is platform_domain_event.position. |
| mosque_id | unclear: no notification table | Nearest is platform_domain_event.aggregate_id. |
| message | unclear: no notification table | Nearest is platform_domain_event.payload. |
| type | unclear: no notification table | Nearest is platform_domain_event.type. |
| created_at | unclear: no notification table | Nearest is platform_domain_event.occurred_at. |

#### admin_settings

| Old column | New table.column | Note |
|---|---|---|
| id | not migrated | Replaced by season_season rows, one per program kind and Hijri year. |
| show_ramadan_section | season_season.is_visible | Row with kind = 'ramadan'. The new row needs a hijri_year, which the old table does not have. |
| show_eid_fitr_section | season_season.is_visible | Row with kind = 'eid_fitr'. Same hijri_year gap. |
| show_eid_adha_section | season_season.is_visible | Row with kind = 'eid_adha'. Same hijri_year gap. |
| updated_at | season_season.updated_at | |

#### prayer_time_history

| Old column | New table.column | Note |
|---|---|---|
| id | unclear: schedule_revision rows are permanent and allow origin = 'import' with a NULL recorded_at, but the SQL does not say old history is imported | Nearest is schedule_revision.id. |
| mosque_id | unclear: same as id | Nearest is schedule_slot.mosque_id. |
| changed_at | unclear: same as id | Nearest is schedule_slot.end_date or schedule_revision.recorded_at of the next revision. |
| changed_by | unclear: same as id | Nearest is schedule_revision.author_actor_id of the next revision. Target must be an identity_actor id. |
| fajr_time | unclear: same as id | Nearest is schedule_revision_time.minute with kind = 'fajr'. |
| dhuhr_time | unclear: same as id | Nearest is schedule_revision_time.minute with kind = 'dhuhr'. |
| asr_time | unclear: same as id | Nearest is schedule_revision_time.minute with kind = 'asr'. |
| maghrib_time | unclear: same as id | Nearest is schedule_revision_time.minute with kind = 'maghrib'. |
| isha_time | unclear: same as id | Nearest is schedule_revision_time.minute with kind = 'isha'. |
| jummah_time | unclear: same as id | Nearest is schedule_revision_time.minute with kind = 'jummah'. |

## New tables with no legacy source

Lookup tables. Their rows are seeded by the migration, not copied from legacy rows:

- platform_locale
- identity_notification_channel
- directory_admin_level
- directory_facility_kind
- directory_staff_role
- schedule_time_kind
- season_program_kind
- season_session_kind
- platform_event_consumer
- access_resource_type, access_action, access_attribute
- mcp_protocol_version, mcp_input_kind, mcp_scope, mcp_scope_action
- every `*_label` table (identity_notification_channel_label, directory_admin_level_label, directory_facility_kind_label, directory_staff_role_label, schedule_time_kind_label, season_program_kind_label, season_session_kind_label, platform_event_consumer_label, access_resource_type_label, access_action_label, access_attribute_label, mcp_scope_label)

Tables with no legacy data at all:

- directory_admin_area, directory_admin_area_name (each area row carries a dataset_version)
- directory_mosque_translation, directory_mosque_staff_translation, community_event_translation
- directory_mosque_slug
- media_variant, media_job
- schedule_policy, schedule_validation_state, schedule_validation_issue, schedule_exception, schedule_publication
- platform_audit_log, platform_domain_event, platform_event_delivery, platform_consumer_position
- platform_idempotency_record, platform_feed_epoch, platform_public_change
- platform_etl_quarantine, platform_schema_migration, platform_schema_deprecation
- access_resource_attribute, access_policy, access_policy_action, access_policy_condition, access_policy_retirement, access_decision_log
- mcp_client, mcp_grant, mcp_grant_scope, mcp_token, mcp_primitive, mcp_primitive_translation, mcp_call, mcp_input_request, mcp_task

Support and derived tables:

- platform_legacy_id_map holds old ids during the import. It has no old table of its own.
- schedule_mosque_schedule gets one row per imported mosque. It holds no old column.
- search_mosque_fts (in `adapters/sqlite/projections.sql`) is rebuilt from the directory tables. It has no legacy source.
