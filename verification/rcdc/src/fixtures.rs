// SPDX-License-Identifier: AGPL-3.0-only
//! Test data: one valid row for each table, and the values to try for each decision.
//!
//! Values are SQL literals. `{c*N}` stands for a quoted string of N copies of the character c.
//! A wrong value here cannot produce a false "covered": the engine evaluates every row, and
//! the verified judge only counts pairs that the engine produced.

/// A UUIDv7 literal: kind and n make it distinct and readable. Kind 0 holds the seeded rows.
pub fn uid(kind: u16, n: u32) -> String {
    format!("X'00000000000070008000{kind:04x}{n:08x}'")
}

/// The named identifiers of the test rows. ACTOR and ACTOR2 live in this cell, STUB lives in
/// another region, GONE is a person who was erased, ERASED and SYSTEM are the seeded actors.
pub fn named(name: &str) -> Option<String> {
    Some(match name {
        "ACTOR" => uid(0xa, 1),
        "ACTOR2" => uid(0xa, 2),
        "STUB" => uid(0xa, 3),
        "GONE" => uid(0xa, 4),
        "ERASED" => uid(0, 1),
        "SYSTEM" => uid(0, 2),
        "MOSQUE" => uid(0xb, 1),
        "MOSQUE2" => uid(0xb, 2),
        "UUID" => uid(0xc, 1),
        "UUID2" => uid(0xc, 2),
        "UUID3" => uid(0xc, 3),
        "REV1" => uid(0xd, 1),
        "REV2" => uid(0xd, 2),
        "REV99" => uid(0xd, 0x99),
        "CLIENT" => uid(0xe, 1),
        "CALL" => uid(0xf, 1),
        "GRANT" => uid(0x10, 1),
        "POLICY" => uid(1, 0x9001),
        "POLICY1" => uid(0, 0x10001),
        _ => return None,
    })
}

/// Tables whose tests run on a database whose cell is not provisioned: platform_cell holds one
/// row, and that row is the provisioning.
pub const UNPROVISIONED: &[&str] = &["platform_cell"];

/// Tables that hold at most one row, by a CHECK named `<table>_one_row`.
pub const ONE_ROW: &[&str] = &["platform_cell"];

/// The rows every test database starts with, after the migrations and the provisioning of the
/// cell as region bd: the test actors and their residency.
pub const BASE: &[&str] = &[
    "INSERT INTO identity_actor (id, kind) VALUES ({ACTOR}, 'user'), ({ACTOR2}, 'user'), ({STUB}, 'user')",
    "INSERT INTO identity_actor (id, kind, erased_at) VALUES ({GONE}, 'user', 1000)",
    "INSERT INTO identity_actor_residency (actor_id, region, since) VALUES ({ACTOR}, 'bd', 1000), ({ACTOR2}, 'bd', 1000), ({STUB}, 'eu', 1000)",
];

/// A valid row for each table, as `column=literal; column=literal`.
/// A column that is left out takes its default.
pub fn template(table: &str) -> Option<&'static str> {
    Some(match table {
        "identity_actor" => "id={UUID}; kind='user'",
        "identity_profile" => "actor_id={ACTOR}; display_name='Name'; revision=1; created_at=1000; updated_at=1000",
        "identity_profile_private" => "actor_id={ACTOR}; whatsapp_number='+8801700000000'; updated_at=1000",
        "identity_notification_preference" => "id=1; actor_id={ACTOR}; channel='email'; enabled=1; updated_at=1000",
        "directory_admin_area" => "id='area-1'; level='admin1'; country_code='BD'; name='Dhaka'; dataset_version='v1'; created_at=1000",
        "directory_admin_area_name" => "id=1; area_id='area-1'; locale='bn'; name='n'",
        "platform_locale" => "code='zz'; label='Probe'; native_label='Probe'; direction='ltr'",
        "directory_mosque_staff_translation" => "id=1; staff_id={UUID}; locale='bn'; name='n'",
        "community_event_translation" => "id=1; event_id={UUID}; locale='bn'; title='t'",
        "directory_mosque_translation" => "id=1; mosque_id={MOSQUE}; locale='bn'; name='n'; updated_at=1000",
        "directory_mosque" => "id={MOSQUE}; name='Mosque'; country_code='BD'; timezone='Asia/Dhaka'; lat=23.7; lng=90.4; status='pending'; content_updated_at=1000; revision=1; created_at=1000; updated_at=1000",
        "directory_mosque_slug" => "slug='a-mosque'; mosque_id={MOSQUE}; is_canonical=1; created_at=1000",
        "directory_mosque_contact_private" => "mosque_id={MOSQUE}; phone='01700000000'; email='a@b.c'; updated_at=1000",
        "directory_mosque_facility" => "id=1; mosque_id={MOSQUE}; kind='wudhu'; audience='both'",
        "directory_mosque_staff" => "id={UUID}; mosque_id={MOSQUE}; role='imam'; name='Name'; position=0; created_at=1000; updated_at=1000",
        "directory_staff_contact_private" => "staff_id={UUID}; phone='01700000000'; updated_at=1000",
        "media_asset" => "id={UUID}; state='pending'; original_key='k'; created_at=1000",
        "media_variant" => "id=1; asset_id={UUID}; width=320; format='webp'; object_key='k'; sha256={a*64}; bytes=10",
        "media_job" => "id={UUID2}; asset_id={UUID}; status='queued'; attempts=0; next_attempt_at=1000; created_at=1000",
        "directory_mosque_media" => "id={UUID}; mosque_id={MOSQUE}; asset_id={UUID}; position=0; status='draft'; created_at=1000",
        "schedule_policy" => "id='p1'; name='n'; parameters='{}'; created_at=1000",
        "schedule_mosque_schedule" => "mosque_id={MOSQUE}; revision=1; created_at=1000; updated_at=1000",
        "schedule_slot" => "id={UUID}; mosque_id={MOSQUE}; effective_date='2026-03-10'; effective_date_is_estimate=0; status='active'; current_revision_id={REV1}; created_at=1000; updated_at=1000",
        "schedule_revision" => "id={REV1}; slot_id={UUID}; kind='times'; origin='command'; recorded_at=1000",
        "schedule_revision_time" => "id=1; revision_id={REV1}; kind='fajr'; ordinal=1; minute=300; day_offset=0",
        "schedule_validation_state" => "mosque_id={MOSQUE}; policy_id='p1'",
        "schedule_validation_issue" => "id=1; revision_id={REV1}; local_date='2026-03-10'; policy_id='p1'; result='invalid'; found_at=1000",
        "schedule_exception" => "id={UUID}; mosque_id={MOSQUE}; starts_on='2026-03-10'; ends_on='2026-03-12'; reason='r'; approved_by={ACTOR}; approved_at=1000",
        "schedule_publication" => "mosque_id={MOSQUE}; published_identity='x'; published_at=1000",
        "season_season" => "id={UUID}; kind='ramadan'; hijri_year=1448; is_visible=0; revision=1; created_at=1000; updated_at=1000",
        "season_program" => "id={UUID}; mosque_id={MOSQUE}; kind='ramadan'; status='unconfirmed'; revision=1; created_at=1000; updated_at=1000",
        "season_program_session" => "id={UUID2}; program_id={UUID}; kind='taraweeh'; ordinal=1; day_offset=0",
        "season_session_person" => "id=1; session_id={UUID}; ordinal=1; name='n'",
        "stewardship_request" => "id={UUID}; mosque_id={MOSQUE}; actor_id={ACTOR}; status='pending'; revision=1; created_at=1000; updated_at=1000",
        "stewardship_grant" => "id={UUID}; actor_id={ACTOR}; mosque_id={MOSQUE}",
        "community_follow" => "id={UUID}; actor_id={ACTOR}; mosque_id={MOSQUE}; created_at=1000",
        "community_review" => "id={UUID}; mosque_id={MOSQUE}; actor_id={ACTOR}; benefited_by_jamaat=1; status='pending'; revision=1; created_at=1000; updated_at=1000",
        "community_event" => "id={UUID}; mosque_id={MOSQUE}; title='t'; starts_at=1000; status='published'; revision=1; created_at=1000; updated_at=1000",
        "platform_audit_log" => "id={UUID}; occurred_at=1000; actor_id={ACTOR}; channel='web'; action='mosque.update'; resource_type='mosque'; resource_id={MOSQUE}; request_id={UUID2}",
        "platform_domain_event" => "id={UUID}; aggregate_type='mosque'; aggregate_id={MOSQUE}; sequence=1; type='mosque.updated'; payload_version=1; payload='{}'; occurred_at=1000",
        "platform_event_delivery" => "id=1; event_position=1; consumer='search'; status='pending'; attempts=0; next_attempt_at=1000; updated_at=1000",
        "platform_consumer_position" => "id=1; consumer='search'; aggregate_type='m'; aggregate_id={MOSQUE}; last_sequence=0",
        "platform_idempotency_record" => "id=1; actor_id={ACTOR}; operation='op'; key='k'; request_hash='h'; response_status=200; created_at=1000; expires_at=2000",
        "platform_feed_epoch" => "epoch='e1'; started_at=1000; reason='r'",
        "platform_public_change" => "epoch='e1'; resource_type='mosque'; resource_id={MOSQUE}; public_revision=1; operation='upsert'; routes_current='[]'; routes_previous='[]'; created_at=1000",
        "platform_legacy_id_map" => "id=1; source_table='s'; source_id='1'; target_table='t'; target_id={MOSQUE}; created_at=1000",
        "platform_etl_quarantine" => "id=1; source_table='s'; reason='r'; payload='{}'; created_at=1000",
        "platform_schema_deprecation" => "id=1; table_name='t'; deprecated_at=1000; reason='r'",
        "platform_schema_migration" => "version=9001; name='baseline'; checksum={a*64}; applied_at=1000",
        // Access control. Ids 9001 and up avoid the rows that migration 0002 inserts.
        "access_action" => "code='zz.probe.x'; resource_type='platform'; label='Probe'",
        "access_attribute" => "code='zz_probe'; holder='subject'; value_type='integer'; source='assigned'; label='Probe'",
        "access_subject_attribute" => "id={UUID}; actor_id={ACTOR}; attribute='suspended'; value=1; granted_at=1000",
        "access_resource_attribute" => "id={UUID}; resource_type='directory.mosque'; resource_id={MOSQUE}; attribute='zz_resource_probe'; value=1; granted_at=1000",
        "access_policy" => "id={POLICY}; code='zz_probe'; version=1; effect='permit'; description='d'; created_at=1000; created_by={SYSTEM}",
        "access_policy_action" => "id=9001; policy_id={POLICY}; action='directory.mosque.read_public'",
        "access_policy_condition" => "id=9001; policy_id={POLICY}; position=0; left_attribute='suspended'; operator='present'; right_attribute=NULL; right_value=NULL",
        "access_policy_retirement" => "policy_id={POLICY}; retired_at=1000; reason='r'; retired_by={SYSTEM}",
        "access_decision_log" => "id=1; occurred_at=1000; action='directory.mosque.read_public'; resource_type='directory.mosque'; reason='permit_policy'; policy_id={POLICY1}; request_id={UUID2}",
        // MCP.
        "mcp_protocol_version" => "code='2099-01-01'",
        "mcp_input_kind" => "code='zz_probe'",
        "mcp_client" => "id={CLIENT}; client_id='https://client.example/meta.json'; registration='metadata_document'; first_seen_at=1000",
        "mcp_scope_action" => "id=9001; scope='directory:read'; action='community.review.create'",
        "mcp_grant" => "id={UUID}; client={CLIENT}; actor_id={ACTOR}; resource='https://mcp.example/mcp'; granted_at=1000",
        "mcp_grant_scope" => "id=1; grant_id={GRANT}; scope='directory:read'",
        "mcp_token" => "id={UUID2}; grant_id={GRANT}; kind='access'; token_sha256={a*64}; issued_at=1000; expires_at=2000",
        "mcp_primitive" => "code='tool/search'; kind='tool'; name='search'; action='directory.mosque.read_public'",
        "mcp_primitive_translation" => "id=1; primitive='tool/search'; locale='bn'; title='t'",
        "mcp_call" => "id={CALL}; occurred_at=1000; protocol_version='2026-07-28'; method='tools/call'; outcome='result'",
        "mcp_input_request" => "id={UUID}; call_id={CALL}; client={CLIENT}; actor_id={ACTOR}; input_key='k'; kind='elicitation/create'; mode='form'; message='m'; requested_schema='{}'; url=NULL; origin_sha256={a*64}; status='pending'; created_at=1000; expires_at=2000",
        "mcp_task" => "id={UUID}; client={CLIENT}; call_id={CALL}; status='working'; created_at=1000; updated_at=1000",
        // Lifecycles. 'zz_probe' is a lifecycle that the baseline does not hold.
        "platform_lifecycle" => "code='zz_probe'; table_name='t'; column_name='c'",
        "platform_lifecycle_state" => "id=9001; lifecycle='zz_probe'; state='zz_probe'; is_initial=0; label='Probe'",
        "platform_lifecycle_state_label" => "id=1; state_id=1; locale='bn'; label='Probe'",
        "platform_lifecycle_transition" => "id=9001; lifecycle='zz_probe'; from_state='a'; event='go'; to_state='b'",
        // Regions, residency and the privacy context.
        "platform_region_country" => "id=9001; country_code='ZZ'; subdivision='A'; region='world'; since=1000; until=4000",
        "platform_cell" => "id=1; region='bd'; provisioned_at=1000",
        "identity_actor_residency" => "id=9001; actor_id={UUID}; region='bd'; since=1000",
        "identity_actor_presence" => "id=1; actor_id={ACTOR}; region='eu'; first_at=1000; mechanism='contract'",
        "identity_actor_account" => "actor_id={ACTOR}; created_at=1000",
        "identity_actor_login" => "actor_id={ACTOR}; provider='google'; subject='s1'; created_at=1000",
        "schedule_revision_note" => "revision_id={REV1}; reason='r'",
        "stewardship_request_text" => "request_id={UUID}; reason='r'",
        "access_subject_attribute_note" | "access_resource_attribute_note" => "attribute_row_id={UUID}; reason='r'",
        "platform_event_type" => "code='zz.probe'; label='Probe'",
        "platform_data_table" => "id=9001; table_name='zz_probe'; residency='local'; erasure='keep'; content_owner='platform'; since=1000",
        "platform_data_dictionary" => "id=9001; table_name='zz_probe'; column_name='c'; category='none'; subject='none'; legal_class='public'; since=1000",
        "privacy_retention" => "id=1; table_name='identity_profile'; days=30; since=1000",
        "privacy_transfer_mechanism" => "code='zz_probe'; label='Probe'; needs_consent=0",
        "privacy_jurisdiction" => "code='zz_probe'; label='Probe'; response_days=30",
        "privacy_processing_record" => "id={UUID}; purpose='directory'; lawful_basis='zz_probe'; categories='c'; created_by={SYSTEM}; created_at=1000",
        "privacy_consent" => "id={UUID}; actor_id={ACTOR}; purpose='directory'; notice_version='v1'; notice_locale='bn'; is_explicit=1; given_at=1000",
        "privacy_request" => "id={UUID}; kind='access'; jurisdiction='bd'; actor_id={ACTOR}; status='received'; received_at=1000; updated_at=1000",
        "privacy_request_text" => "request_id={UUID}; description='d'",
        "privacy_request_step" => "id=1; request_id={UUID}; target='tables'; target_ref='bd'; updated_at=1000",
        "privacy_erasure_ledger" => "actor_id={GONE}; erased_at=1000",
        "privacy_transfer" => "id={UUID}; destination_kind='cell'; destination='eu'; categories='c'; mechanism='contract'; started_at=1000",
        "privacy_breach" => "id={UUID}; status='detected'; detected_at=1000; updated_at=1000",
        "privacy_breach_text" => "breach_id={UUID}; description='d'",
        "mcp_client_profile" => "client={CLIENT}; name='Client'; metadata_json='{}'",
        // Tables of examples/jamaat_reminders.sql (the jamaat alarms proposal).
        "platform_time_zone" => "name='Zz/Probe'; tz_version='2026f'; created_at=1000",
        "platform_time_zone_period" => "id=9001; zone='Zz/Probe'; tz_version='2026f'; starts_at=1000000; ends_at=2000000; offset_s=3600; since=1000",
        "reminder_notice" => "event_position=1; mosque_id={MOSQUE}; first_day='2026-03-10'; last_day='2026-03-20'; changed=1; deadline_at=1000; tz_version='2026f'; created_at=1000",
        // Tables of examples/later_features.sql.
        "directory_mosque_link" => "id=1; mosque_id={MOSQUE}; kind='website'; url='https://example.org'; created_at=1000",
        "directory_mosque_capacity" => "mosque_id={MOSQUE}; capacity=100; updated_at=1000",
        "giving_campaign" => "id={UUID}; mosque_id={MOSQUE}; title='t'; currency='BDT'; status='draft'; revision=1; created_at=1000; updated_at=1000",
        // Lookup tables all have the same shape.
        "identity_notification_channel" | "directory_admin_level" | "directory_facility_kind"
        | "directory_staff_role" | "schedule_time_kind" | "season_program_kind" | "season_session_kind"
        | "platform_event_consumer" | "community_event_category" | "access_resource_type" | "mcp_scope"
        | "platform_region" | "privacy_legal_class" | "privacy_purpose" | "privacy_lawful_basis" | "privacy_refusal_ground"
        | "privacy_request_kind" => "code='zz_probe'; label='Probe'",
        t if t.ends_with("_label") => "id=1; code='zz_probe'; locale='bn'; label='Probe'",
        _ => return None,
    })
}

/// Statements to run before the row is inserted. `{col}` is replaced by the row's value.
pub fn setup(table: &str) -> &'static [&'static str] {
    match table {
        // The slot's INSERT trigger needs the revision that the slot points to.
        "schedule_slot" => &["INSERT INTO schedule_revision (id, slot_id, recorded_at) VALUES ({current_revision_id}, {id}, 1000)"],
        // A period belongs to a known zone; a notice to an event.
        "platform_time_zone_period" => &["INSERT INTO platform_time_zone (name, tz_version, created_at) VALUES ('Zz/Probe', '2026f', 1000)"],
        "reminder_notice" => &[
            "INSERT INTO platform_domain_event (position, id, aggregate_type, aggregate_id, sequence, type, payload, occurred_at) VALUES (1, {UUID2}, 'schedule', {MOSQUE}, 1, 'schedule.revised', '{}', 1000)",
        ],
        // A lawful basis is the owner's to seed, so the test adds one.
        "privacy_processing_record" => &["INSERT INTO privacy_lawful_basis (code, label) VALUES ('zz_probe', 'Probe')"],
        // The token and the grant scope live where the grant's actor lives.
        "mcp_token" | "mcp_grant_scope" => &[
            "INSERT INTO mcp_grant (id, client, actor_id, resource, granted_at) VALUES ({GRANT}, {CLIENT}, {ACTOR}, 'https://mcp.example/mcp', 1000)",
        ],
        // No assigned resource attribute exists at launch, so the test adds one.
        "access_resource_attribute" => &["INSERT INTO access_attribute (code, holder, value_type, source, label) VALUES ('zz_resource_probe', 'resource', 'integer', 'assigned', 'Probe')"],
        _ => &[],
    }
}

/// Setup for one decision. The two slot triggers need a revision of this slot (1) and a
/// revision of another slot (2).
pub fn setup_for(decision: &str, table: &str) -> &'static [&'static str] {
    if decision == "access_resource_attribute_granted_by_release" || decision == "access_resource_attribute_resource_id_release" {
        return &[
            "INSERT INTO identity_actor_residency (actor_id, region, since) VALUES ({GONE}, 'bd', 1000), ({ERASED}, 'bd', 1000)",
            "INSERT INTO access_attribute (code, holder, value_type, source, label) VALUES ('zz_resource_probe', 'resource', 'integer', 'assigned', 'Probe')",
        ];
    }
    if decision.ends_with("_release") {
        // The row was written while the person still lived here; erasure later removed the
        // residency, and a release put the seeded erased actor in the column. The test inserts
        // such rows directly, so the setup gives GONE and ERASED a residency for the insert
        // through the home-only triggers. The release trigger reads only erased_at.
        return &["INSERT INTO identity_actor_residency (actor_id, region, since) VALUES ({GONE}, 'bd', 1000), ({ERASED}, 'bd', 1000)"];
    }
    match decision {
        "privacy_request_text_home" | "privacy_request_step_home" => &[
            "INSERT INTO privacy_request (id, kind, jurisdiction, actor_id, received_at, updated_at) VALUES ({UUID}, 'access', 'bd', {ACTOR}, 1000, 1000)",
            "INSERT INTO identity_actor_residency (id, actor_id, region, since) VALUES (9002, {GONE}, 'bd', 1000)",
            "INSERT INTO privacy_request (id, kind, jurisdiction, actor_id, received_at, updated_at) VALUES ({UUID2}, 'access', 'bd', {GONE}, 1000, 1000)",
            "DELETE FROM identity_actor_residency WHERE id = 9002",
            "INSERT INTO privacy_request (id, kind, jurisdiction, subject_table, subject_row_id, received_at, updated_at) VALUES ({UUID3}, 'access', 'bd', 'directory_mosque_staff', {UUID2}, 1000, 1000)",
        ],
        "platform_region_country_keeps_held_insert" | "platform_region_country_keeps_held_until" => &[
            // This cell holds a mosque in ZZ-A, mapped by ZZ as a whole to this cell's region.
            "INSERT INTO platform_region_country (country_code, region, since) VALUES ('ZZ', 'bd', 1000)",
            "INSERT INTO directory_mosque (id, name, country_code, subdivision, timezone, content_updated_at, created_at, updated_at) VALUES (X'00000000000070008000000b00000051', 'M', 'ZZ', 'A', 'UTC', 1000, 1000, 1000)",
        ],
        "directory_mosque_region_country" | "directory_mosque_region_insert" => &[
            "INSERT INTO platform_region_country (country_code, region, since) VALUES ('ZY', 'bd', 1000)",
            // a subdivision of BD given to another region, and a subdivision given here of a
            // country that has no row of its own
            "INSERT INTO platform_region_country (country_code, subdivision, region, since) VALUES ('BD', 'Y2', 'eu', 1000), ('ZZ', 'Z3', 'bd', 1000)",
        ],
        "schedule_slot_revision_belongs_insert" | "schedule_slot_revision_belongs" => &[
            "INSERT INTO schedule_revision (id, slot_id, recorded_at) VALUES ({REV1}, {id}, 1000)",
            "INSERT INTO schedule_revision (id, slot_id, recorded_at) VALUES ({REV2}, {UUID2}, 1000)",
        ],
        _ => setup(table),
    }
}

pub enum Spec {
    /// Try every combination of the listed values: `col=[a|b]; col2=[c|d]`.
    /// `$` stands for the only column of the decision.
    Product(&'static str),
    /// Try exactly these rows: `col=a, col2=b ;; col=c`.
    Rows(&'static str),
}

/// Values for one decision, by its constraint or index name.
pub fn explicit(name: &str) -> Option<Spec> {
    use Spec::{Product, Rows};
    Some(match name {
        "identity_profile_private_whatsapp_prefix" => Product("$=['+8801700000000'|'+0801700000000']"),
        "identity_profile_private_whatsapp_digits" => Product("$=['+8801700000000'|'+88017x0000000']"),
        "identity_profile_private_whatsapp_length" => Product("$=['+880170000000000'|'+8801700000000000']"),
        "directory_mosque_lat_range" => Rows("lat=-91 ;; lat=-90 ;; lat=90 ;; lat=91 ;; lat=NULL, lng=NULL"),
        "directory_mosque_lng_range" => Rows("lng=-181 ;; lng=-180 ;; lng=180 ;; lng=181 ;; lat=NULL, lng=NULL"),
        "directory_mosque_coordinate_pair" => Rows("lat=23.7, lng=90.4 ;; lat=NULL, lng=NULL ;; lat=23.7, lng=NULL ;; lat=NULL, lng=90.4"),
        "directory_mosque_pending_undecided" => Product("status=['pending'|'published']; decided_at=[NULL|1000]"),
        "stewardship_request_pending_undecided" => Product("status=['pending'|'approved']; decided_at=[NULL|1000]"),
        "directory_mosque_slug_lowercase" => Product("$=['abc'|'Abc']"),
        "directory_mosque_slug_chars" => Product("$=['abc'|'a b']"),
        "directory_mosque_contact_private_email_format" => Product("$=['a@b'|'ab']"),
        "media_asset_state_closed" => Rows(
            "state='pending' ;; state='processing' ;; state='failed' ;; state='zz' ;; \
             state='ready', ready_at=1, offsite_verified_at=1, original_sha256={a*64}",
        ),
        // Applied versions are already in the ledger, so the test values avoid them.
        "platform_schema_migration_version_min" => Product("$=[0|9001]"),
        "media_asset_sha256_hex" | "media_variant_sha256_hex" | "platform_schema_migration_checksum_hex"
        | "mcp_token_sha256_hex" | "mcp_input_request_origin_sha256_hex" => {
            Product("$=[{a*64}|{g*64}]")
        }
        "media_asset_ready_complete" => Product(
            "state=['pending'|'ready']; ready_at=[NULL|1]; offsite_verified_at=[NULL|1]; original_sha256=[NULL|{a*64}]",
        ),
        "schedule_revision_recorded_known" => Product("origin=['command'|'import']; recorded_at=[NULL|1000]"),
        "schedule_revision_recorded_ms" => Rows("recorded_at=1 ;; recorded_at=0 ;; recorded_at=NULL, origin='import'"),
        "schedule_exception_max_14_days" => Product("starts_on=['2026-03-10']; ends_on=['2026-03-23'|'2026-03-24']"),
        "season_program_status_closed" => Rows(
            "status='unconfirmed' ;; status='withdrawn' ;; status='zz' ;; \
             status='confirmed', hijri_year=1448, starts_on='2026-03-10', confirmed_at=1",
        ),
        "season_program_confirmed_complete" => Product(
            "status=['unconfirmed'|'confirmed']; hijri_year=[NULL|1448]; starts_on=[NULL|'2026-03-10']; confirmed_at=[NULL|1]",
        ),
        "platform_audit_log_channel_closed" => Rows(
            "channel='web' ;; channel='mobile' ;; channel='system' ;; channel='import' ;; channel='zz' ;; \
             channel='mcp', client_id='c'",
        ),
        "platform_audit_log_mcp_client" => Product("channel=['web'|'mcp']; client_id=[NULL|'c']"),
        "platform_audit_log_action_format" => Product("$=['mosque.update'|'mosqueupdate']"),
        "platform_domain_event_type_format" => Product("$=['mosque.updated'|'mosqueupdated']"),
        "giving_campaign_currency_length" => Product("$=['BDT'|'BD']"),
        "giving_campaign_currency_upper" => Product("$=['BDT'|'bdt']"),
        // Access control.
        "access_action_code_start" => Product("$=['zz.probe.x'|'9z.probe.x']"),
        "access_action_code_chars" => Product("$=['zz.probe.x'|'zz-probe.x.y']"),
        "access_action_code_dotted" => Product("$=['zz.probe.x'|'zz.probe']"),
        "access_subject_attribute_revoked_after" | "access_resource_attribute_revoked_after" => Rows(
            "revoked_at=999, revoked_by={ACTOR} ;; revoked_at=1000, revoked_by={ACTOR} ;; revoked_at=1001, revoked_by={ACTOR} ;; revoked_at=NULL",
        ),
        "access_subject_attribute_revoked_by_pair" | "access_resource_attribute_revoked_by_pair" => {
            Product("revoked_at=[NULL|2000]; revoked_by=[NULL|{ACTOR}]")
        }
        "access_subject_attribute_one_active_uq" | "access_resource_attribute_one_active_uq" | "mcp_grant_one_active_uq" => {
            Rows("revoked_at=NULL ;; revoked_at=2000, revoked_by={ACTOR}")
        }
        "access_subject_attribute_kind_check" => Rows("attribute='suspended', value=1 ;; attribute='mosque_id', value={MOSQUE}"),
        "access_subject_attribute_type_check" => Rows("attribute='suspended', value=1 ;; attribute='suspended', value='x'"),
        "access_resource_attribute_kind_check" => Rows("attribute='zz_resource_probe', value=1 ;; attribute='suspended', value=1"),
        "access_resource_attribute_type_check" => Rows("attribute='zz_resource_probe', value=1 ;; attribute='zz_resource_probe', value='x'"),
        "access_policy_condition_operator_closed" => Rows(
            "operator='present' ;; operator='absent' ;; operator='eq', right_value=1 ;; operator='ne', right_value=1 ;; \
             operator='lt', right_value=1 ;; operator='le', right_value=1 ;; operator='gt', right_value=1 ;; \
             operator='ge', right_value=1 ;; operator='zz', right_value=1",
        ),
        "access_policy_condition_right_shape" => Rows(
            "operator='present' ;; operator='absent' ;; operator='eq' ;; operator='present', right_value=1 ;; \
             operator='eq', right_value=1 ;; operator='eq', right_attribute='actor_id' ;; \
             operator='eq', right_attribute='actor_id', right_value=1",
        ),
        "access_decision_log_reason_closed" => Rows(
            "reason='permit_policy' ;; reason='deny_policy' ;; reason='no_policy', policy_id=NULL ;; reason='zz'",
        ),
        "access_decision_log_policy_named" => Product("reason=['deny_policy'|'no_policy']; policy_id=[{POLICY1}|NULL]"),
        // A nullable identifier: NULL, a good id, and the wrong version or variant.
        "access_decision_log_resource_id_uuid_version" => Product("resource_id=[NULL|{UUID}|X'00000000000060008000000c00000001']"),
        "access_decision_log_resource_id_uuid_variant" => Product("resource_id=[NULL|{UUID}|X'00000000000070004000000c00000001']"),
        // Identifiers: 16 bytes, version 7, variant 10. The wrong values are 15 bytes, version 6
        // and variant 01.
        n if n.ends_with("_uuid_length") => Product("$=[{UUID}|X'00000000000070008000000c000001']"),
        n if n.ends_with("_uuid_version") => Product("$=[{UUID}|X'00000000000060008000000c00000001']"),
        n if n.ends_with("_uuid_variant") => Product("$=[{UUID}|X'00000000000070004000000c00000001']"),
        // Region rules. ZZ is mapped to no region; NP is mapped to this cell's region by the setup.
        "directory_mosque_region_insert" => Rows("country_code='BD', subdivision=NULL ;; country_code='ZY', subdivision=NULL ;; country_code='ZZ', subdivision=NULL ;; country_code='BD', subdivision='X1' ;; country_code='BD', subdivision='Y2' ;; country_code='ZZ', subdivision='Z3' ;; country_code=NULL, subdivision=NULL"),
        "directory_mosque_region_country" => Rows("country_code='BD', subdivision=NULL ;; country_code='ZY', subdivision=NULL ;; country_code='ZZ', subdivision=NULL ;; country_code='BD', subdivision='X1' ;; country_code='BD', subdivision='Y2' ;; country_code='ZZ', subdivision='Z3' ;; country_code=NULL, subdivision=NULL"),
        "platform_region_country_keeps_held_insert" => Rows("subdivision='A', region='world', until=NULL ;; subdivision='A', region='bd', until=NULL ;; subdivision='B', region='world', until=NULL"),
        "platform_region_country_keeps_held_until" => Rows("until=NULL ;; until=5000"),
        "directory_mosque_subdivision_length" => Product("$=['A'|'ABCD'|''|NULL]"),
        "directory_mosque_subdivision_chars" => Product("$=['A1'|'a-'|NULL]"),
        "platform_region_country_subdivision_length" => Product("$=['A'|'ABCD']"),
        "platform_region_country_subdivision_chars" => Product("$=['A1'|'a1']"),
        // A home-only row: an actor who lives here, an actor who lives elsewhere (a stub here), an
        // erased actor (no residency), and no actor row at all.
        "identity_profile_home" | "identity_profile_private_home" | "identity_notification_preference_home" | "identity_actor_account_home" | "identity_actor_login_home" | "identity_actor_presence_home" | "privacy_consent_home" | "mcp_grant_home" | "mcp_input_request_home" => Rows("actor_id={ACTOR} ;; actor_id={STUB} ;; actor_id={GONE} ;; actor_id={UUID2}"),
        "mcp_task_home" | "mcp_call_home" => Rows("actor_id={ACTOR} ;; actor_id={STUB} ;; actor_id={GONE} ;; actor_id=NULL"),
        "privacy_request_home" => Rows(
            "actor_id={ACTOR} ;; actor_id={STUB} ;; actor_id={GONE} ;; actor_id=NULL, subject_table='directory_mosque_staff', subject_row_id={UUID2}",
        ),
        // The grant of the setup belongs to ACTOR; UUID2 is no grant of this cell.
        "mcp_grant_scope_home" | "mcp_token_home" => Rows("grant_id={GRANT} ;; grant_id={UUID2}"),
        "identity_actor_presence_needs_consent" => Rows(
            "mechanism='contract', consent_id=NULL ;; mechanism='consent', consent_id=NULL ;; \
             mechanism='consent', consent_id={UUID2} ;; mechanism='contract', consent_id={UUID2}",
        ),
        // Release: only an erased actor, and only to the seeded erased actor.
        "schedule_revision_author_actor_id_release" => Rows(release_rows("author_actor_id", Some(""))),
        "platform_audit_log_actor_id_release" => Rows(release_rows("actor_id", None)),
        "access_policy_created_by_release" => Rows(release_rows("created_by", None)),
        "access_policy_retirement_retired_by_release" => Rows(release_rows("retired_by", None)),
        "access_subject_attribute_actor_id_release" => Rows(release_rows("actor_id", None)),
        "access_subject_attribute_granted_by_release" => Rows(release_rows("granted_by", Some(""))),
        "access_resource_attribute_granted_by_release" => Rows(release_rows("granted_by", Some(""))),
        "mcp_grant_actor_id_release" => Rows(release_rows("actor_id", None)),
        "stewardship_grant_actor_id_release" => Rows(release_rows("actor_id", None)),
        "stewardship_grant_granted_by_release" => Rows(release_rows("granted_by", Some(""))),
        "privacy_processing_record_created_by_release" => Rows(release_rows("created_by", None)),
        "platform_audit_log_resource_id_release" | "access_resource_attribute_resource_id_release" => Rows(release_rows("resource_id", None)),
        // nullable: the NULL starts too
        "access_decision_log_resource_id_release" => Rows(release_rows("resource_id", Some(""))),
        "platform_domain_event_aggregate_id_release" => Rows(release_rows("aggregate_id", None)),
        "privacy_request_actor_id_release" => Rows(release_rows("actor_id", Some(", subject_table='directory_mosque_staff', subject_row_id={UUID2}"))),
        "identity_actor_login_provider_start" => Product("$=['google'|'9google']"),
        "identity_actor_login_provider_chars" => Product("$=['google'|'goo-gle']"),
        "platform_event_type_code_format" => Product("$=['zz.probe'|'zzprobe']"),
        "platform_event_type_code_chars" => Product("$=['zz.probe'|'zz-pr.obe']"),
        "mcp_primitive_kind_closed" => Rows(
            "kind='tool', code='tool/search' ;; kind='resource', code='resource/search' ;; kind='prompt', code='prompt/search' ;; \
             kind='zz', code='zz/search'",
        ),
        "mcp_primitive_name_length" => Rows(
            "name='a', code='tool/a' ;; name='', code='tool/' ;; name={a*255}, code='tool/' || {a*255} ;; \
             name={a*256}, code='tool/' || {a*256}",
        ),
        "mcp_primitive_code_parts" => Rows("code='tool/search' ;; code='tool/x'"),
        "mcp_input_request_opened_by_actor" => Rows("url_opened_by={ACTOR} ;; url_opened_by={ACTOR2} ;; url_opened_by=NULL"),
        "platform_region_country_current_uq" | "identity_actor_residency_current_uq" | "privacy_retention_current_uq"
        | "platform_data_table_current_uq" | "platform_data_dictionary_current_uq" => {
            Product("$=[NULL|5000]")
        }
        "privacy_consent_one_active_uq" => Product("$=[NULL|5000]"),
        // Migration 0003 (jamaat reminders).
        "platform_time_zone_name_chars" => Product("$=['America/Argentina/Buenos_Aires'|'Asia Dhaka']"),
        "platform_time_zone_version_format" | "platform_time_zone_period_version_format" | "reminder_notice_version_format" => {
            Product("$=['2026f'|'26f']")
        }
        "platform_time_zone_period_starts_whole_s" => Product("$=[1000000|1000001]"),
        "platform_time_zone_period_ends_whole_s" => Product("$=[2000000|2000001]"),
        "platform_time_zone_period_starts_range" => Rows(
            "starts_at=-17592186044417000 ;; starts_at=-17592186044416000 ;; starts_at=17592186044416000, ends_at=NULL ;; starts_at=17592186044417000, ends_at=NULL ;; starts_at=NULL",
        ),
        "platform_time_zone_period_ends_range" => Rows(
            "ends_at=-17592186044417000, starts_at=NULL ;; ends_at=-17592186044416000, starts_at=NULL ;; ends_at=17592186044416000 ;; ends_at=17592186044417000 ;; ends_at=NULL",
        ),
        "platform_time_zone_period_ends_after" => {
            Rows("starts_at=1000000, ends_at=1000000 ;; starts_at=1000000, ends_at=2000000 ;; starts_at=NULL ;; ends_at=NULL")
        }
        "platform_time_zone_period_current_uq" => Product("$=[NULL|5000]"),
        "platform_time_zone_period_first_uq" => Product("starts_at=[NULL|1000000]; until=[NULL|5000]"),
        "reminder_notice_changed_min" => Rows("changed=-1 ;; changed=0, deadline_at=NULL ;; changed=1"),
        "reminder_notice_deadline_known" => Product("changed=[0|1]; deadline_at=[NULL|1000]"),
        "reminder_notice_deadline_ix" => Rows("deadline_at=1000 ;; deadline_at=NULL, changed=0"),
        "privacy_request_status_closed" => Rows(
            "status='received' ;; status='verified' ;; status='in_progress' ;; status='completed' ;; status='withdrawn' ;; \
             status='refused', refusal_ground='zz_probe' ;; status='zz'",
        ),
        "privacy_request_refused_ground" => Product("status=['received'|'refused']; refusal_ground=[NULL|'zz_probe']"),
        "privacy_request_one_subject" => Rows(
            "actor_id={ACTOR}, subject_table=NULL, subject_row_id=NULL ;; \
             actor_id=NULL, subject_table='directory_mosque_staff', subject_row_id={UUID2} ;; \
             actor_id={ACTOR}, subject_table='directory_mosque_staff', subject_row_id={UUID2} ;; \
             actor_id=NULL, subject_table=NULL, subject_row_id=NULL",
        ),
        "privacy_request_subject_pair" => Rows(
            "actor_id=NULL, subject_table='directory_mosque_staff', subject_row_id={UUID2} ;; \
             actor_id={ACTOR}, subject_table=NULL, subject_row_id=NULL ;; \
             actor_id=NULL, subject_table='directory_mosque_staff', subject_row_id=NULL ;; \
             actor_id={ACTOR}, subject_table=NULL, subject_row_id={UUID2}",
        ),
        "privacy_erasure_ledger_one_subject" => Rows(
            "actor_id={GONE}, subject_table=NULL, subject_row_id=NULL ;; \
             actor_id=NULL, subject_table='directory_mosque_staff', subject_row_id={UUID2} ;; \
             actor_id={GONE}, subject_table='directory_mosque_staff', subject_row_id={UUID2} ;; \
             actor_id=NULL, subject_table=NULL, subject_row_id=NULL",
        ),
        "privacy_erasure_ledger_subject_pair" => Rows(
            "actor_id=NULL, subject_table='directory_mosque_staff', subject_row_id={UUID2} ;; \
             actor_id={GONE}, subject_table=NULL, subject_row_id=NULL ;; \
             actor_id=NULL, subject_table='directory_mosque_staff', subject_row_id=NULL ;; \
             actor_id={GONE}, subject_table=NULL, subject_row_id={UUID2}",
        ),
        "identity_actor_erased_once" => Rows(
            "old_erased_at=NULL, erased_at=2000 ;; old_erased_at=1000, erased_at=2000 ;; old_erased_at=1000, erased_at=1000 ;; \
             old_erased_at=NULL, erased_at=NULL ;; old_erased_at=1000, erased_at=NULL",
        ),
        // A request of an actor who lives here, of an actor who no longer does, and of a person
        // who is not an actor (the setup writes the three requests).
        "privacy_request_text_home" | "privacy_request_step_home" => Rows("request_id={UUID} ;; request_id={UUID2} ;; request_id={UUID3}"),
        "privacy_request_open_ix" => Product("$=['received'|'verified'|'in_progress'|'completed']"),
        // BD is seeded, so the test country is NP.
        "platform_region_country_country_length" => Product("$=['ZY'|'Z']"),
        "platform_region_country_country_upper" => Product("$=['ZY'|'zy']"),
        "privacy_request_status_start" => Rows("status='received' ;; status='verified' ;; status='zz_unknown'"),
        "privacy_request_status_move" => Rows(
            "old_status='received', status='verified' ;; old_status='verified', status='received' ;; \
             old_status='received', status='received' ;; old_status='received', status='zz_unknown'",
        ),
        "privacy_breach_status_start" => Rows("status='detected' ;; status='assessed' ;; status='zz_unknown'"),
        "privacy_breach_status_move" => Rows(
            "old_status='detected', status='assessed' ;; old_status='assessed', status='detected' ;; \
             old_status='detected', status='detected' ;; old_status='detected', status='zz_unknown'",
        ),
        "privacy_request_step_state_start" => Rows("state='pending' ;; state='done' ;; state='zz_unknown'"),
        "privacy_request_step_state_move" => Rows(
            "old_state='pending', state='done' ;; old_state='done', state='pending' ;; \
             old_state='pending', state='pending' ;; old_state='pending', state='zz_unknown'",
        ),
        // MCP.
        "mcp_call_method_start" => Product("$=['tools/call'|'Tools/call']"),
        "mcp_call_method_chars" => Product("$=['tools/call'|'tools call']"),
        "mcp_input_request_mode_closed" => Rows(
            "mode='form' ;; mode='url', requested_schema=NULL, url='https://a.example/x' ;; mode='zz', requested_schema=NULL",
        ),
        "mcp_input_request_schema_json" => Rows(
            "requested_schema='{}' ;; requested_schema='x' ;; mode='url', requested_schema=NULL, url='https://a.example/x'",
        ),
        "mcp_input_request_form_has_schema" => Rows(
            "mode='form', requested_schema='{}' ;; mode='form', requested_schema=NULL ;; \
             mode='url', requested_schema=NULL, url='https://a.example/x' ;; mode='url', requested_schema='{}', url='https://a.example/x'",
        ),
        "mcp_input_request_url_has_url" => Rows(
            "mode='form' ;; mode='form', url='https://a.example/x' ;; \
             mode='url', requested_schema=NULL, url='https://a.example/x' ;; mode='url', requested_schema=NULL",
        ),
        "mcp_input_request_url_scheme" => Rows(
            "mode='url', requested_schema=NULL, url='https://a.example/x' ;; mode='url', requested_schema=NULL, url='ftp://a.example/x' ;; mode='form'",
        ),
        "mcp_input_request_responded_after" => Rows(
            "status='accepted', responded_at=999 ;; status='accepted', responded_at=1000 ;; status='accepted', responded_at=1001 ;; responded_at=NULL",
        ),
        "mcp_input_request_pending_unanswered" => Product("status=['pending'|'accepted']; responded_at=[NULL|2000]"),
        "mcp_input_request_expiry_ix" => Product("$=['pending'|'accepted']"),
        // The two status machines: the state before the UPDATE (old_status) and after (status).
        "mcp_task_final_status" => Rows(
            "old_status='working', status='completed' ;; old_status='working', status='working' ;; \
             old_status='input_required', status='working' ;; old_status='completed', status='working' ;; \
             old_status='completed', status='completed' ;; old_status='failed', status='working' ;; \
             old_status='failed', status='failed' ;; old_status='cancelled', status='working' ;; \
             old_status='cancelled', status='cancelled'",
        ),
        "mcp_input_request_final_status" => Rows(
            "old_status='pending', status='accepted' ;; old_status='pending', status='pending' ;; \
             old_status='accepted', status='pending' ;; old_status='accepted', status='accepted' ;; \
             old_status='declined', status='pending' ;; old_status='declined', status='declined' ;; \
             old_status='cancelled', status='pending' ;; old_status='cancelled', status='cancelled' ;; \
             old_status='expired', status='pending' ;; old_status='expired', status='expired'",
        ),
        // Lifecycles.
        "platform_lifecycle_state_state_start" => Product("$=['zz_probe'|'9zz']"),
        "platform_lifecycle_state_state_chars" => Product("$=['zz_probe'|'zz-probe']"),
        "platform_lifecycle_transition_event_start" => Product("$=['go'|'9go']"),
        "platform_lifecycle_transition_event_chars" => Product("$=['go'|'g-o']"),
        "platform_lifecycle_state_one_initial_uq" => Product("$=[1|0]"),
        "platform_lifecycle_transition_moves" => Rows("from_state='a', to_state='b' ;; from_state='a', to_state='a'"),
        "directory_mosque_status_start" => Rows("status='pending' ;; status='published' ;; status='zz_unknown'"),
        "directory_mosque_status_move" => Rows(
            "old_status='pending', status='published' ;; old_status='pending', status='suppressed' ;; \
             old_status='pending', status='pending' ;; old_status='pending', status='zz_unknown'",
        ),
        "media_asset_state_start" => Rows("state='pending' ;; state='processing' ;; state='zz_unknown'"),
        "media_asset_state_move" => Rows(
            "old_state='pending', state='processing' ;; old_state='processing', state='pending' ;; \
             old_state='pending', state='pending' ;; old_state='pending', state='zz_unknown'",
        ),
        "media_job_status_start" => Rows("status='queued' ;; status='leased' ;; status='zz_unknown'"),
        "media_job_status_move" => Rows(
            "old_status='queued', status='leased' ;; old_status='queued', status='done' ;; \
             old_status='queued', status='queued' ;; old_status='queued', status='zz_unknown'",
        ),
        "directory_mosque_media_status_start" => Rows("status='draft' ;; status='published' ;; status='zz_unknown'"),
        "directory_mosque_media_status_move" => Rows(
            "old_status='draft', status='published' ;; old_status='published', status='draft' ;; \
             old_status='draft', status='draft' ;; old_status='draft', status='zz_unknown'",
        ),
        "schedule_slot_status_start" => Rows("status='active' ;; status='cancelled' ;; status='zz_unknown'"),
        "schedule_slot_status_move" => Rows(
            "old_status='active', status='cancelled' ;; old_status='cancelled', status='active' ;; \
             old_status='active', status='active' ;; old_status='active', status='zz_unknown'",
        ),
        "season_program_status_start" => Rows("status='unconfirmed' ;; status='withdrawn' ;; status='zz_unknown'"),
        "season_program_status_move" => Rows(
            "old_status='unconfirmed', status='withdrawn' ;; old_status='withdrawn', status='unconfirmed' ;; \
             old_status='unconfirmed', status='unconfirmed' ;; old_status='unconfirmed', status='zz_unknown'",
        ),
        "stewardship_request_status_start" => Rows("status='pending' ;; status='approved' ;; status='zz_unknown'"),
        "stewardship_request_status_move" => Rows(
            "old_status='pending', status='approved' ;; old_status='approved', status='pending' ;; \
             old_status='pending', status='pending' ;; old_status='pending', status='zz_unknown'",
        ),
        "community_review_status_start" => Rows("status='pending' ;; status='published' ;; status='zz_unknown'"),
        "community_review_status_move" => Rows(
            "old_status='pending', status='published' ;; old_status='published', status='rejected' ;; \
             old_status='pending', status='pending' ;; old_status='pending', status='zz_unknown'",
        ),
        "community_event_status_start" => Rows("status='published' ;; status='cancelled' ;; status='zz_unknown'"),
        "community_event_status_move" => Rows(
            "old_status='published', status='cancelled' ;; old_status='cancelled', status='published' ;; \
             old_status='published', status='published' ;; old_status='published', status='zz_unknown'",
        ),
        "platform_event_delivery_status_start" => Rows("status='pending' ;; status='leased' ;; status='zz_unknown'"),
        "platform_event_delivery_status_move" => Rows(
            "old_status='pending', status='leased' ;; old_status='pending', status='done' ;; \
             old_status='pending', status='pending' ;; old_status='pending', status='zz_unknown'",
        ),
        "mcp_input_request_status_start" => Rows("status='pending' ;; status='accepted' ;; status='zz_unknown'"),
        "mcp_input_request_status_move" => Rows(
            "old_status='pending', status='accepted' ;; old_status='accepted', status='pending' ;; \
             old_status='pending', status='pending' ;; old_status='pending', status='zz_unknown'",
        ),
        "mcp_task_status_start" => Rows("status='working' ;; status='input_required' ;; status='zz_unknown'"),
        "mcp_task_status_move" => Rows(
            "old_status='working', status='input_required' ;; old_status='input_required', status='completed' ;; \
             old_status='working', status='working' ;; old_status='working', status='zz_unknown'",
        ),
        "giving_campaign_status_start" => Rows("status='draft' ;; status='published' ;; status='zz_unknown'"),
        "giving_campaign_status_move" => Rows(
            "old_status='draft', status='published' ;; old_status='closed', status='draft' ;; \
             old_status='draft', status='draft' ;; old_status='draft', status='zz_unknown'",
        ),
        // A move out of a final state, out of a state that is not final, and out of no state.
        "platform_lifecycle_transition_from_final" => Rows(
            "lifecycle='mcp_task', from_state='completed', to_state='working' ;; \
             lifecycle='mcp_task', from_state='working', to_state='completed' ;; \
             lifecycle='mcp_task', from_state='nosuch', to_state='working'",
        ),
        "access_policy_condition_type_check" => Rows(
            "operator='eq', right_value=1 ;; operator='eq', right_value='x' ;; operator='present'",
        ),
        // The slot triggers: its own revision, a revision of another slot, and no such revision.
        "schedule_slot_revision_belongs_insert" | "schedule_slot_revision_belongs" => Product("current_revision_id=[{REV1}|{REV2}|{REV99}]"),
        // Partial indexes. Every row here must be a valid row, so no value outside a closed set.
        "directory_mosque_pending_ix" | "directory_mosque_stale_ix" => Product("$=['pending'|'published']"),
        "directory_mosque_slug_one_canonical_uq" => Product("$=[1|0]"),
        "media_asset_expiry_ix" => Product("$=['pending'|'failed']"),
        "media_job_claim_ix" => Product("$=['queued'|'leased'|'done']"),
        "schedule_validation_issue_open_ix" | "platform_etl_quarantine_open_ix" => Product("$=[NULL|5]"),
        "season_program_known_year_uq" | "season_program_unknown_year_uq" => Product("$=[1448|NULL]"),
        "season_season_default_uq" | "season_season_country_uq" => Product("$=['BD'|NULL]"),
        "privacy_retention_default_uq" | "privacy_retention_law_uq" => Product("until=[NULL|5000]; jurisdiction=[NULL|'bd']"),
        "stewardship_request_one_pending_uq" | "stewardship_request_pending_ix" => Product("$=['pending'|'approved']"),
        "stewardship_grant_one_active_uq" | "stewardship_grant_mosque_active_ix" => Product("$=[NULL|5]"),
        "community_review_pending_ix" => Product("$=['pending'|'published']"),
        "platform_event_delivery_claim_ix" => Product("$=['pending'|'leased'|'done']"),
        "platform_event_delivery_dead_ix" | "platform_event_delivery_done_ix" => Product("$=['dead'|'done']"),
        "platform_public_change_activation_key_uq" => Product("$=['k'|NULL]"),
        _ => return None,
    })
}

/// The rows for a release trigger on column `c`: a release of an erased actor (allowed), a
/// re-point of an actor who is not erased, a change from an erased actor to anyone but the
/// erased actor, a change between two live actors, no change (live, erased, and the seeded
/// erased actor), and for a nullable column a NULL set to the erased actor (refused).
/// `extra_null` holds the columns that the NULL row needs besides the actor column.
fn release_rows(c: &str, extra_null: Option<&str>) -> &'static str {
    let mut rows = format!(
        "old_{c}={{GONE}}, {c}={{ERASED}} ;; old_{c}={{ACTOR}}, {c}={{ERASED}} ;; old_{c}={{GONE}}, {c}={{ACTOR}} ;; \
         old_{c}={{ACTOR}}, {c}={{ACTOR2}} ;; old_{c}={{ACTOR}}, {c}={{ACTOR}} ;; old_{c}={{GONE}}, {c}={{GONE}} ;; \
         old_{c}={{ERASED}}, {c}={{ERASED}}"
    );
    if let Some(more) = extra_null {
        rows.push_str(&format!(" ;; old_{c}=NULL, {c}={{ERASED}}{more} ;; old_{c}={{ACTOR}}, {c}=NULL"));
    }
    Box::leak(rows.into_boxed_str())
}

/// Values for a family of decisions, by the end of the constraint name.
pub fn by_suffix(name: &str) -> Option<Spec> {
    use Spec::Product;
    const RULES: &[(&str, &str)] = &[
        ("_code_start", "$=['zz_probe'|'9zz_probe']"),
        ("_code_chars", "$=['zz_probe'|'zz-probe']"),
        ("_country_length", "$=['BD'|'B']"),
        ("_country_upper", "$=['BD'|'bd']"),
        ("_tag_start", "$=['zz'|'z']"),
        ("_tag_chars", "$=['zz-BD'|'zz_BD']"),
        // Local dates. '2026-4-10' has the wrong shape. '2026-04-31' has the right shape and is
        // not a day of the calendar.
        ("_format", "$=['2026-03-10'|'2026-4-10']"),
        ("_valid", "$=['2026-03-10'|'2026-04-31']"),
    ];
    RULES.iter().find(|(suffix, _)| name.ends_with(suffix)).map(|(_, spec)| Product(spec))
}

/// Replaces the named identifiers (`{ACTOR}`, `{UUID}`, ...) and `{c*N}` in a fixture string.
pub fn expand(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(open) = rest.find('{') {
        let Some(close_rel) = rest[open..].find('}') else { break };
        let close = open + close_rel;
        let inner = &rest[open + 1..close];
        out.push_str(&rest[..open]);
        if let Some(lit) = named(inner) {
            out.push_str(&lit);
        } else if let Some((ch, count)) = inner.split_once('*') {
            match count.parse::<usize>() {
                Ok(n) if ch.chars().count() == 1 => {
                    out.push('\'');
                    out.push_str(&ch.repeat(n));
                    out.push('\'');
                }
                _ => out.push_str(&rest[open..=close]),
            }
        } else {
            out.push_str(&rest[open..=close]);
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// Parses `a=1; b='x'` (separator `sep`) into pairs.
pub fn pairs(s: &str, sep: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for part in s.split(sep) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (k, v) = part.split_once('=').ok_or_else(|| format!("no '=' in fixture part {part:?}"))?;
        out.push((k.trim().to_string(), v.trim().to_string()));
    }
    Ok(out)
}

/// The columns that a CHECK ties to the status column of a table. The lifecycle walk keeps them
/// at their template values until the last move.
pub fn coupled(table: &str) -> &'static [&'static str] {
    match table {
        "privacy_request" => &["refusal_ground"],
        "directory_mosque" | "stewardship_request" => &["decided_at"],
        "media_asset" => &["ready_at", "offsite_verified_at", "original_sha256"],
        "season_program" => &["hijri_year", "starts_on", "confirmed_at"],
        "mcp_input_request" => &["responded_at"],
        _ => &[],
    }
}

/// The columns a row needs in a state, because a CHECK of the table asks for them there.
pub fn state_columns(lifecycle: &str, state: &str) -> &'static [(&'static str, &'static str)] {
    match (lifecycle, state) {
        ("media_asset", "ready") => &[("ready_at", "2000"), ("offsite_verified_at", "2000"), ("original_sha256", "{a*64}")],
        ("privacy_request", "refused") => &[("refusal_ground", "'zz_probe'")],
        ("season_program", "confirmed") => &[("hijri_year", "1448"), ("starts_on", "'2027-02-08'"), ("confirmed_at", "2000")],
        _ => &[],
    }
}
