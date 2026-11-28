//! Test data: one valid row for each table, and the values to try for each decision.
//!
//! Values are SQL literals. `{c*N}` stands for a quoted string of N copies of the character c.
//! A wrong value here cannot produce a false "covered": the engine evaluates every row, and
//! the verified judge only counts pairs that the engine produced.

pub const UUID: &str = "'00000000-0000-7000-8000-000000000001'";

/// A valid row for each table, as `column=literal; column=literal`.
/// A column that is left out takes its default.
pub fn template(table: &str) -> Option<&'static str> {
    Some(match table {
        "identity_actor" => "id='actor-1'; kind='user'; created_at=1000",
        "identity_profile" => "actor_id='actor-1'; display_name='Name'; revision=1; created_at=1000; updated_at=1000",
        "identity_profile_private" => "actor_id='actor-1'; whatsapp_number='+8801700000000'; updated_at=1000",
        "identity_notification_preference" => "id=1; actor_id='actor-1'; channel='email'; enabled=1; updated_at=1000",
        "directory_admin_area" => "id='area-1'; level='admin1'; country_code='BD'; name='Dhaka'; dataset_version='v1'; created_at=1000",
        "directory_admin_area_name" => "id=1; area_id='area-1'; locale='bn'; name='n'",
        "platform_locale" => "code='zz'; label='Probe'; native_label='Probe'; direction='ltr'",
        "directory_mosque_staff_translation" => "id=1; staff_id={UUID}; locale='bn'; name='n'",
        "community_event_translation" => "id=1; event_id={UUID}; locale='bn'; title='t'",
        "directory_mosque_translation" => "id=1; mosque_id=1; locale='bn'; name='n'; updated_at=1000",
        "directory_mosque" => "id=1; name='Mosque'; country_code='BD'; timezone='Asia/Dhaka'; lat=23.7; lng=90.4; status='pending'; content_updated_at=1000; revision=1; created_at=1000; updated_at=1000",
        "directory_mosque_slug" => "slug='a-mosque'; mosque_id=1; is_canonical=1; created_at=1000",
        "directory_mosque_contact_private" => "mosque_id=1; phone='01700000000'; email='a@b.c'; updated_at=1000",
        "directory_mosque_facility" => "id=1; mosque_id=1; kind='wudhu'; audience='both'",
        "directory_mosque_staff" => "id={UUID}; mosque_id=1; role='imam'; name='Name'; position=0; created_at=1000; updated_at=1000",
        "directory_staff_contact_private" => "staff_id={UUID}; phone='01700000000'; updated_at=1000",
        "media_asset" => "id={UUID}; state='pending'; original_key='k'; created_at=1000",
        "media_variant" => "id=1; asset_id={UUID}; width=320; format='webp'; object_key='k'; sha256={a*64}; bytes=10",
        "media_job" => "id={UUID}; asset_id={UUID}; status='queued'; attempts=0; next_attempt_at=1000; created_at=1000",
        "directory_mosque_media" => "id=1; mosque_id=1; asset_id={UUID}; position=0; status='draft'; created_at=1000",
        "schedule_policy" => "id='p1'; name='n'; parameters='{}'; created_at=1000",
        "schedule_mosque_schedule" => "mosque_id=1; revision=1; created_at=1000; updated_at=1000",
        "schedule_slot" => "id={UUID}; mosque_id=1; effective_date='2026-03-10'; effective_date_is_estimate=0; status='active'; current_revision_id=1; created_at=1000; updated_at=1000",
        "schedule_revision" => "slot_id={UUID}; kind='times'; origin='command'; recorded_at=1000",
        "schedule_revision_time" => "id=1; revision_id=1; kind='fajr'; ordinal=1; minute=300; day_offset=0",
        "schedule_validation_state" => "mosque_id=1; policy_id='p1'",
        "schedule_validation_issue" => "id=1; revision_id=1; local_date='2026-03-10'; policy_id='p1'; result='invalid'; found_at=1000",
        "schedule_exception" => "id={UUID}; mosque_id=1; starts_on='2026-03-10'; ends_on='2026-03-12'; reason='r'; approved_by='actor-1'; approved_at=1000",
        "schedule_publication" => "mosque_id=1; published_identity='x'; published_at=1000",
        "season_season" => "id={UUID}; kind='ramadan'; hijri_year=1448; is_visible=0; revision=1; created_at=1000; updated_at=1000",
        "season_program" => "id={UUID}; mosque_id=1; kind='ramadan'; status='unconfirmed'; revision=1; created_at=1000; updated_at=1000",
        "season_program_session" => "id={UUID}; program_id={UUID}; kind='taraweeh'; ordinal=1; day_offset=0",
        "season_session_person" => "id=1; session_id={UUID}; ordinal=1; name='n'",
        "stewardship_request" => "id={UUID}; mosque_id=1; actor_id='actor-1'; reason='r'; status='pending'; revision=1; created_at=1000; updated_at=1000",
        "stewardship_grant" => "id={UUID}; actor_id='actor-1'; mosque_id=1",
        "community_follow" => "id=1; actor_id='actor-1'; mosque_id=1; created_at=1000",
        "community_review" => "id={UUID}; mosque_id=1; actor_id='actor-1'; benefited_by_jamaat=1; status='pending'; revision=1; created_at=1000; updated_at=1000",
        "community_event" => "id={UUID}; mosque_id=1; title='t'; starts_at=1000; status='published'; revision=1; created_at=1000; updated_at=1000",
        "platform_audit_log" => "occurred_at=1000; actor_id='actor-1'; channel='web'; action='mosque.update'; resource_type='mosque'; resource_id='1'; request_id='r'",
        "platform_domain_event" => "id={UUID}; aggregate_type='mosque'; aggregate_id='1'; sequence=1; type='mosque.updated'; payload_version=1; payload='{}'; occurred_at=1000",
        "platform_event_delivery" => "id=1; event_position=1; consumer='search'; status='pending'; attempts=0; next_attempt_at=1000; updated_at=1000",
        "platform_consumer_position" => "id=1; consumer='search'; aggregate_type='m'; aggregate_id='1'; last_sequence=0",
        "platform_idempotency_record" => "id=1; actor_id='actor-1'; operation='op'; key='k'; request_hash='h'; response_status=200; created_at=1000; expires_at=2000",
        "platform_feed_epoch" => "epoch='e1'; started_at=1000; reason='r'",
        "platform_public_change" => "epoch='e1'; resource_type='mosque'; resource_id='1'; public_revision=1; operation='upsert'; routes_current='[]'; routes_previous='[]'; created_at=1000",
        "platform_legacy_id_map" => "id=1; source_table='s'; source_id='1'; target_table='t'; target_id='1'; created_at=1000",
        "platform_etl_quarantine" => "id=1; source_table='s'; reason='r'; payload='{}'; created_at=1000",
        "platform_schema_deprecation" => "id=1; table_name='t'; deprecated_at=1000; reason='r'",
        "platform_schema_migration" => "version=9001; name='baseline'; checksum={a*64}; applied_at=1000",
        // Access control. Ids 9001 and up avoid the rows that migration 0002 inserts.
        "access_action" => "code='zz.probe.x'; resource_type='platform'; label='Probe'",
        "access_attribute" => "code='zz_probe'; holder='subject'; value_type='integer'; source='assigned'; label='Probe'",
        "access_subject_attribute" => "id=1; actor_id='actor-1'; attribute='suspended'; value=1; granted_at=1000; reason='r'",
        "access_resource_attribute" => "id=1; resource_type='directory.mosque'; resource_id='1'; attribute='zz_resource_probe'; value=1; granted_at=1000; reason='r'",
        "access_policy" => "id=9001; code='zz_probe'; version=1; effect='permit'; description='d'; created_at=1000",
        "access_policy_action" => "id=9001; policy_id=9001; action='directory.mosque.read_public'",
        "access_policy_condition" => "id=9001; policy_id=9001; position=0; left_attribute='suspended'; operator='present'; right_attribute=NULL; right_value=NULL",
        "access_policy_retirement" => "policy_id=9001; retired_at=1000; reason='r'",
        "access_decision_log" => "occurred_at=1000; action='directory.mosque.read_public'; resource_type='directory.mosque'; reason='permit_policy'; policy_id=1; request_id='r'",
        // MCP.
        "mcp_protocol_version" => "code='2099-01-01'",
        "mcp_input_kind" => "code='zz_probe'",
        "mcp_client" => "id=1; client_id='https://client.example/meta.json'; registration='metadata_document'; first_seen_at=1000",
        "mcp_scope_action" => "id=9001; scope='directory:read'; action='community.review.create'",
        "mcp_grant" => "id={UUID}; client=1; actor_id='actor-1'; resource='https://mcp.example/mcp'; granted_at=1000",
        "mcp_grant_scope" => "id=1; grant_id={UUID}; scope='directory:read'",
        "mcp_token" => "id={UUID}; grant_id={UUID}; kind='access'; token_sha256={a*64}; issued_at=1000; expires_at=2000",
        "mcp_primitive" => "id=1; kind='tool'; name='search'; action='directory.mosque.read_public'",
        "mcp_primitive_translation" => "id=1; primitive_id=1; locale='bn'; title='t'",
        "mcp_call" => "occurred_at=1000; protocol_version='2026-07-28'; method='tools/call'; outcome='result'",
        "mcp_input_request" => "id={UUID}; call_id=1; client=1; actor_id='actor-1'; input_key='k'; kind='elicitation/create'; mode='form'; message='m'; requested_schema='{}'; url=NULL; origin_sha256={a*64}; status='pending'; created_at=1000; expires_at=2000",
        "mcp_task" => "id='task-1'; client=1; call_id=1; status='working'; created_at=1000; updated_at=1000",
        // Lifecycles. 'zz_probe' is a lifecycle that the baseline does not hold.
        "platform_lifecycle" => "code='zz_probe'; table_name='t'; column_name='c'",
        "platform_lifecycle_state" => "id=9001; lifecycle='zz_probe'; state='zz_probe'; is_initial=0; label='Probe'",
        "platform_lifecycle_state_label" => "id=1; state_id=1; locale='bn'; label='Probe'",
        "platform_lifecycle_transition" => "id=9001; lifecycle='zz_probe'; from_state='a'; event='go'; to_state='b'",
        // Tables of examples/later_features.sql.
        "directory_mosque_link" => "id=1; mosque_id=1; kind='website'; url='https://example.org'; created_at=1000",
        "directory_mosque_capacity" => "mosque_id=1; capacity=100; updated_at=1000",
        "giving_campaign" => "id={UUID}; mosque_id=1; title='t'; currency='BDT'; status='draft'; revision=1; created_at=1000; updated_at=1000",
        // Lookup tables all have the same shape.
        "identity_notification_channel" | "directory_admin_level" | "directory_facility_kind"
        | "directory_staff_role" | "schedule_time_kind" | "season_program_kind" | "season_session_kind"
        | "platform_event_consumer" | "community_event_category" | "access_resource_type" | "mcp_scope" => "code='zz_probe'; label='Probe'",
        t if t.ends_with("_label") => "id=1; code='zz_probe'; locale='bn'; label='Probe'",
        _ => return None,
    })
}

/// Statements to run before the row is inserted. `{col}` is replaced by the row's value.
pub fn setup(table: &str) -> &'static [&'static str] {
    match table {
        // The slot's INSERT trigger needs the revision that the slot points to.
        "schedule_slot" => &["INSERT INTO schedule_revision (id, slot_id, recorded_at) VALUES ({current_revision_id}, {id}, 1000)"],
        // No assigned resource attribute exists at launch, so the test adds one.
        "access_resource_attribute" => &["INSERT INTO access_attribute (code, holder, value_type, source, label) VALUES ('zz_resource_probe', 'resource', 'integer', 'assigned', 'Probe')"],
        _ => &[],
    }
}

/// Setup for one decision. The two slot triggers need a revision of this slot (1) and a
/// revision of another slot (2).
pub fn setup_for(decision: &str, table: &str) -> &'static [&'static str] {
    match decision {
        "schedule_slot_revision_belongs_insert" | "schedule_slot_revision_belongs" => &[
            "INSERT INTO schedule_revision (id, slot_id, recorded_at) VALUES (1, {id}, 1000)",
            "INSERT INTO schedule_revision (id, slot_id, recorded_at) VALUES (2, 'another-slot', 1000)",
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
            "revoked_at=999, revoked_by='actor-1' ;; revoked_at=1000, revoked_by='actor-1' ;; revoked_at=1001, revoked_by='actor-1' ;; revoked_at=NULL",
        ),
        "access_subject_attribute_revoked_by_pair" | "access_resource_attribute_revoked_by_pair" => {
            Product("revoked_at=[NULL|2000]; revoked_by=[NULL|'actor-1']")
        }
        "access_subject_attribute_one_active_uq" | "access_resource_attribute_one_active_uq" | "mcp_grant_one_active_uq" => {
            Rows("revoked_at=NULL ;; revoked_at=2000, revoked_by='actor-1'")
        }
        "access_subject_attribute_kind_check" => Rows("attribute='suspended', value=1 ;; attribute='mosque_id', value=1"),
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
        "access_decision_log_policy_named" => Product("reason=['deny_policy'|'no_policy']; policy_id=[1|NULL]"),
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
        "schedule_slot_revision_belongs_insert" | "schedule_slot_revision_belongs" => Product("current_revision_id=[1|2|99]"),
        // Partial indexes. Every row here must be a valid row, so no value outside a closed set.
        "directory_mosque_pending_ix" | "directory_mosque_stale_ix" => Product("$=['pending'|'published']"),
        "directory_mosque_slug_one_canonical_uq" => Product("$=[1|0]"),
        "media_asset_expiry_ix" => Product("$=['pending'|'failed']"),
        "media_job_claim_ix" => Product("$=['queued'|'leased'|'done']"),
        "schedule_validation_issue_open_ix" | "platform_etl_quarantine_open_ix" => Product("$=[NULL|5]"),
        "season_program_known_year_uq" | "season_program_unknown_year_uq" => Product("$=[1448|NULL]"),
        "season_season_default_uq" | "season_season_country_uq" => Product("$=['BD'|NULL]"),
        "stewardship_request_one_pending_uq" | "stewardship_request_pending_ix" => Product("$=['pending'|'approved']"),
        "stewardship_grant_one_active_uq" | "stewardship_grant_mosque_active_ix" => Product("$=[NULL|5]"),
        "community_review_pending_ix" => Product("$=['pending'|'published']"),
        "platform_event_delivery_claim_ix" => Product("$=['pending'|'leased'|'done']"),
        "platform_event_delivery_dead_ix" | "platform_event_delivery_done_ix" => Product("$=['dead'|'done']"),
        "platform_public_change_activation_key_uq" => Product("$=['k'|NULL]"),
        "community_event_category_ix" => Product("$=['lecture'|NULL]"),
        _ => return None,
    })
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

/// Replaces `{UUID}` and `{c*N}` in a fixture string.
pub fn expand(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(open) = rest.find('{') {
        let Some(close_rel) = rest[open..].find('}') else { break };
        let close = open + close_rel;
        let inner = &rest[open + 1..close];
        out.push_str(&rest[..open]);
        if inner == "UUID" {
            out.push_str(UUID);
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
        ("season_program", "confirmed") => &[("hijri_year", "1448"), ("starts_on", "'2027-02-08'"), ("confirmed_at", "2000")],
        _ => &[],
    }
}
