# Masjiduna v3 database design

The database design of Masjiduna, with the rules that guard it and the tools that check both.

Masjiduna is a directory of mosques with prayer times, Ramadan and Eid programs, and community reviews and events. Mosque staff keep their own mosque's data up to date.

## What the design gives you

- **Worldwide and many languages.** No default country, time zone or language ([section 7](database-design.md#7-worldwide-and-languages)).
- **One database per region.** Each region's database is a *cell*, and a mosque lives in the cell of its place ([18.2](database-design.md#182-one-database-per-region)).
- **Regions are rows.** A new region or a moved country changes no existing table ([18.7](database-design.md#187-adding-regions-and-moving-places)).
- **Who may do what.** Access rules are rows, decided on attributes of the person and the action ([section 5](database-design.md#5-access-control-abac)).
- **Ready for AI clients.** MCP (Model Context Protocol, how AI clients call tools) has its own tables ([section 6](database-design.md#6-mcp)).
- **Changes that only add.** A migration may add tables, columns and rows, never drop or rename ([section 9](database-design.md#9-migrations)).
- **Erasure of a person.** A fixed order removes the person and keeps other people's rows ([18.5](database-design.md#185-erasure)).

<!-- BEGIN generated diagrams: `rcdc --diagrams` writes this part; do not edit it -->

**The crates.**

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  masjiduna_core["masjiduna_core<br>proven by Verus"]:::purple
  masjiduna_ports["masjiduna_ports<br>traits and flows"]:::blue
  masjiduna_rcdc["masjiduna_rcdc<br>checks"]:::grey
  masjiduna_sqlite["masjiduna_sqlite<br>the SQLite adapter"]:::yellow
  masjiduna_verify["masjiduna_verify<br>checks"]:::grey
  masjiduna_core --> vstd
  masjiduna_ports --> masjiduna_core
  masjiduna_sqlite --> masjiduna_core & masjiduna_ports & rusqlite & sha2 & jiff & jiff-tzdb
  masjiduna_rcdc --> masjiduna_core & masjiduna_ports & rusqlite & masjiduna_sqlite & jiff & proptest
  masjiduna_verify --> masjiduna_core & sha2
  jiff["jiff"]:::indigo
  jiff-tzdb["jiff-tzdb"]:::indigo
  proptest["proptest"]:::indigo
  rusqlite["rusqlite"]:::indigo
  sha2["sha2"]:::indigo
  vstd["vstd"]:::indigo
  classDef purple fill:#f3e8ff,stroke:#9333ea,color:#581c87
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef yellow fill:#fef9c3,stroke:#ca8a04,color:#713f12
  classDef grey fill:#f1f5f9,stroke:#64748b,color:#0f172a
  classDef indigo fill:#e0e7ff,stroke:#4f46e5,color:#312e81,stroke-dasharray: 5 5
  linkStyle default stroke:#64748b,color:#f8fafc
```

An arrow points to a crate that a crate uses. Purple is proven, blue the traits, yellow the SQLite adapter, grey the checks, and dashed boxes are outside crates.

**The schema's contexts.**

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Inter, ui-sans-serif, system-ui, sans-serif","lineColor":"#64748b","edgeLabelBackground":"#0f172a","clusterBkg":"#f8fafc","clusterBorder":"#cbd5e1","titleColor":"#0f172a"}}}%%
flowchart LR
  access["access"]:::green
  community["community"]:::green
  directory["directory"]:::green
  identity["identity"]:::blue
  mcp["mcp"]:::blue
  media["media"]:::green
  platform["platform"]:::purple
  privacy["privacy"]:::blue
  schedule["schedule"]:::green
  season["season"]:::green
  stewardship["stewardship"]:::green
  community --> directory
  directory --> media
  identity --> privacy
  mcp --> access
  platform --> mcp & privacy
  schedule --> directory
  season --> directory
  stewardship --> directory
  classDef purple fill:#f3e8ff,stroke:#9333ea,color:#581c87
  classDef blue fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef green fill:#dcfce7,stroke:#16a34a,color:#14532d
  linkStyle default stroke:#64748b,color:#f8fafc
```

An arrow points to a context whose rows another context refers to. Blue holds people's own data, kept only in their home cell. Otherwise most tables live: in each cell for its own region (green), the same in every cell (purple). Most contexts refer to identity and platform. Those arrows are left out.

## Entity-relationship diagrams

Generated from the database that the migrations build. Each table shows its primary key (PK) and foreign key (FK) columns; the other columns are in [`0001_baseline.sql`](adapters/sqlite/migrations/0001_baseline.sql). A table of another context shows its name only. Every foreign key is drawn.

<details>
<summary>access</summary>

```mermaid
%%{init: {"theme":"base","fontFamily":"Arial, Helvetica, sans-serif","themeVariables":{"fontFamily":"Arial, Helvetica, sans-serif","primaryColor":"#dbeafe","primaryBorderColor":"#2563eb","primaryTextColor":"#1e3a8a","lineColor":"#94a3b8","attributeBackgroundColorOdd":"#f8fafc","attributeBackgroundColorEven":"#e0e7ff","tertiaryColor":"#f8fafc"},"themeCSS":".labelBkg { background-color: #f8fafc !important; }"}}%%
erDiagram
  direction LR
  access_action {
    TEXT code PK
    TEXT resource_type FK
  }
  access_action_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  access_attribute {
    TEXT code PK
  }
  access_attribute_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  access_decision_log {
    INTEGER id PK
    BLOB actor_id FK
    TEXT action FK
    TEXT resource_type FK
    BLOB policy_id FK
  }
  access_policy {
    BLOB id PK
    BLOB supersedes_id FK
    BLOB created_by FK
  }
  access_policy_action {
    INTEGER id PK
    BLOB policy_id FK
    TEXT action FK
  }
  access_policy_condition {
    INTEGER id PK
    BLOB policy_id FK
    TEXT left_attribute FK
    TEXT right_attribute FK
  }
  access_policy_retirement {
    BLOB policy_id PK, FK
    BLOB retired_by FK
  }
  access_resource_attribute {
    BLOB id PK
    TEXT resource_type FK
    TEXT attribute FK
    BLOB granted_by FK
    BLOB revoked_by FK
  }
  access_resource_attribute_note {
    BLOB attribute_row_id PK, FK
  }
  access_resource_type {
    TEXT code PK
  }
  access_resource_type_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  access_subject_attribute {
    BLOB id PK
    BLOB actor_id FK
    TEXT attribute FK
    BLOB granted_by FK
    BLOB revoked_by FK
  }
  access_subject_attribute_note {
    BLOB attribute_row_id PK, FK
  }
  access_resource_type ||--o{ access_action : "resource_type"
  platform_locale ||--o{ access_action_label : "locale"
  access_action ||--o{ access_action_label : "code"
  platform_locale ||--o{ access_attribute_label : "locale"
  access_attribute ||--o{ access_attribute_label : "code"
  access_policy |o--o{ access_decision_log : "policy_id"
  access_resource_type ||--o{ access_decision_log : "resource_type"
  access_action ||--o{ access_decision_log : "action"
  identity_actor |o--o{ access_decision_log : "actor_id"
  identity_actor ||--o{ access_policy : "created_by"
  access_policy |o--o{ access_policy : "supersedes_id"
  access_action ||--o{ access_policy_action : "action"
  access_policy ||--o{ access_policy_action : "policy_id"
  access_attribute |o--o{ access_policy_condition : "right_attribute"
  access_attribute ||--o{ access_policy_condition : "left_attribute"
  access_policy ||--o{ access_policy_condition : "policy_id"
  identity_actor ||--o{ access_policy_retirement : "retired_by"
  access_policy ||--o| access_policy_retirement : "policy_id"
  identity_actor |o--o{ access_resource_attribute : "revoked_by"
  identity_actor |o--o{ access_resource_attribute : "granted_by"
  access_attribute ||--o{ access_resource_attribute : "attribute"
  access_resource_type ||--o{ access_resource_attribute : "resource_type"
  access_resource_attribute ||--o| access_resource_attribute_note : "attribute_row_id"
  platform_locale ||--o{ access_resource_type_label : "locale"
  access_resource_type ||--o{ access_resource_type_label : "code"
  identity_actor |o--o{ access_subject_attribute : "revoked_by"
  identity_actor |o--o{ access_subject_attribute : "granted_by"
  access_attribute ||--o{ access_subject_attribute : "attribute"
  identity_actor ||--o{ access_subject_attribute : "actor_id"
  access_subject_attribute ||--o| access_subject_attribute_note : "attribute_row_id"
```

</details>

<details>
<summary>community</summary>

```mermaid
%%{init: {"theme":"base","fontFamily":"Arial, Helvetica, sans-serif","themeVariables":{"fontFamily":"Arial, Helvetica, sans-serif","primaryColor":"#dbeafe","primaryBorderColor":"#2563eb","primaryTextColor":"#1e3a8a","lineColor":"#94a3b8","attributeBackgroundColorOdd":"#f8fafc","attributeBackgroundColorEven":"#e0e7ff","tertiaryColor":"#f8fafc"},"themeCSS":".labelBkg { background-color: #f8fafc !important; }"}}%%
erDiagram
  direction LR
  community_event {
    BLOB id PK
    BLOB mosque_id FK
    TEXT locale FK
    BLOB created_by FK
  }
  community_event_translation {
    INTEGER id PK
    BLOB event_id FK
    TEXT locale FK
  }
  community_follow {
    BLOB id PK
    BLOB actor_id FK
    BLOB mosque_id FK
  }
  community_review {
    BLOB id PK
    BLOB mosque_id FK
    BLOB actor_id FK
    TEXT comment_locale FK
    BLOB decided_by FK
  }
  identity_actor |o--o{ community_event : "created_by"
  platform_locale |o--o{ community_event : "locale"
  directory_mosque ||--o{ community_event : "mosque_id"
  platform_locale ||--o{ community_event_translation : "locale"
  community_event ||--o{ community_event_translation : "event_id"
  directory_mosque ||--o{ community_follow : "mosque_id"
  identity_actor ||--o{ community_follow : "actor_id"
  identity_actor |o--o{ community_review : "decided_by"
  platform_locale |o--o{ community_review : "comment_locale"
  identity_actor ||--o{ community_review : "actor_id"
  directory_mosque ||--o{ community_review : "mosque_id"
```

</details>

<details>
<summary>directory</summary>

```mermaid
%%{init: {"theme":"base","fontFamily":"Arial, Helvetica, sans-serif","themeVariables":{"fontFamily":"Arial, Helvetica, sans-serif","primaryColor":"#dbeafe","primaryBorderColor":"#2563eb","primaryTextColor":"#1e3a8a","lineColor":"#94a3b8","attributeBackgroundColorOdd":"#f8fafc","attributeBackgroundColorEven":"#e0e7ff","tertiaryColor":"#f8fafc"},"themeCSS":".labelBkg { background-color: #f8fafc !important; }"}}%%
erDiagram
  direction LR
  directory_admin_area {
    TEXT id PK
    TEXT parent_id FK
    TEXT level FK
  }
  directory_admin_area_name {
    INTEGER id PK
    TEXT area_id FK
    TEXT locale FK
  }
  directory_admin_level {
    TEXT code PK
  }
  directory_admin_level_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  directory_facility_kind {
    TEXT code PK
  }
  directory_facility_kind_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  directory_mosque {
    BLOB id PK
    TEXT admin_area_id FK
    TEXT name_locale FK
    BLOB submitted_by FK
    BLOB decided_by FK
    BLOB content_updated_by FK
  }
  directory_mosque_contact_private {
    BLOB mosque_id PK, FK
  }
  directory_mosque_facility {
    INTEGER id PK
    BLOB mosque_id FK
    TEXT kind FK
  }
  directory_mosque_media {
    BLOB id PK
    BLOB mosque_id FK
    BLOB asset_id FK
  }
  directory_mosque_slug {
    TEXT slug PK
    BLOB mosque_id FK
  }
  directory_mosque_staff {
    BLOB id PK
    BLOB mosque_id FK
    TEXT role FK
  }
  directory_mosque_staff_translation {
    INTEGER id PK
    BLOB staff_id FK
    TEXT locale FK
  }
  directory_mosque_translation {
    INTEGER id PK
    BLOB mosque_id FK
    TEXT locale FK
  }
  directory_staff_contact_private {
    BLOB staff_id PK, FK
  }
  directory_staff_role {
    TEXT code PK
  }
  directory_staff_role_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  directory_admin_level ||--o{ directory_admin_area : "level"
  directory_admin_area |o--o{ directory_admin_area : "parent_id"
  platform_locale ||--o{ directory_admin_area_name : "locale"
  directory_admin_area ||--o{ directory_admin_area_name : "area_id"
  platform_locale ||--o{ directory_admin_level_label : "locale"
  directory_admin_level ||--o{ directory_admin_level_label : "code"
  platform_locale ||--o{ directory_facility_kind_label : "locale"
  directory_facility_kind ||--o{ directory_facility_kind_label : "code"
  identity_actor |o--o{ directory_mosque : "content_updated_by"
  identity_actor |o--o{ directory_mosque : "decided_by"
  identity_actor |o--o{ directory_mosque : "submitted_by"
  platform_locale |o--o{ directory_mosque : "name_locale"
  directory_admin_area |o--o{ directory_mosque : "admin_area_id"
  directory_mosque ||--o| directory_mosque_contact_private : "mosque_id"
  directory_facility_kind ||--o{ directory_mosque_facility : "kind"
  directory_mosque ||--o{ directory_mosque_facility : "mosque_id"
  media_asset ||--o{ directory_mosque_media : "asset_id"
  directory_mosque ||--o{ directory_mosque_media : "mosque_id"
  directory_mosque ||--o{ directory_mosque_slug : "mosque_id"
  directory_staff_role ||--o{ directory_mosque_staff : "role"
  directory_mosque ||--o{ directory_mosque_staff : "mosque_id"
  platform_locale ||--o{ directory_mosque_staff_translation : "locale"
  directory_mosque_staff ||--o{ directory_mosque_staff_translation : "staff_id"
  platform_locale ||--o{ directory_mosque_translation : "locale"
  directory_mosque ||--o{ directory_mosque_translation : "mosque_id"
  directory_mosque_staff ||--o| directory_staff_contact_private : "staff_id"
  platform_locale ||--o{ directory_staff_role_label : "locale"
  directory_staff_role ||--o{ directory_staff_role_label : "code"
```

</details>

<details>
<summary>identity</summary>

```mermaid
%%{init: {"theme":"base","fontFamily":"Arial, Helvetica, sans-serif","themeVariables":{"fontFamily":"Arial, Helvetica, sans-serif","primaryColor":"#dbeafe","primaryBorderColor":"#2563eb","primaryTextColor":"#1e3a8a","lineColor":"#94a3b8","attributeBackgroundColorOdd":"#f8fafc","attributeBackgroundColorEven":"#e0e7ff","tertiaryColor":"#f8fafc"},"themeCSS":".labelBkg { background-color: #f8fafc !important; }"}}%%
erDiagram
  direction LR
  identity_actor {
    BLOB id PK
  }
  identity_actor_account {
    BLOB actor_id PK, FK
  }
  identity_actor_login {
    BLOB actor_id PK, FK
  }
  identity_actor_presence {
    INTEGER id PK
    BLOB actor_id FK
    TEXT region FK
    TEXT mechanism FK
    BLOB consent_id FK
  }
  identity_actor_residency {
    INTEGER id PK
    BLOB actor_id FK
    TEXT region FK
  }
  identity_notification_channel {
    TEXT code PK
  }
  identity_notification_channel_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  identity_notification_preference {
    INTEGER id PK
    BLOB actor_id FK
    TEXT channel FK
  }
  identity_profile {
    BLOB actor_id PK, FK
    TEXT locale FK
  }
  identity_profile_private {
    BLOB actor_id PK, FK
  }
  identity_actor ||--o| identity_actor_account : "actor_id"
  identity_actor ||--o| identity_actor_login : "actor_id"
  privacy_consent |o--o{ identity_actor_presence : "consent_id"
  privacy_transfer_mechanism ||--o{ identity_actor_presence : "mechanism"
  platform_region ||--o{ identity_actor_presence : "region"
  identity_actor ||--o{ identity_actor_presence : "actor_id"
  platform_region ||--o{ identity_actor_residency : "region"
  identity_actor ||--o{ identity_actor_residency : "actor_id"
  platform_locale ||--o{ identity_notification_channel_label : "locale"
  identity_notification_channel ||--o{ identity_notification_channel_label : "code"
  identity_notification_channel ||--o{ identity_notification_preference : "channel"
  identity_actor ||--o{ identity_notification_preference : "actor_id"
  platform_locale |o--o{ identity_profile : "locale"
  identity_actor ||--o| identity_profile : "actor_id"
  identity_actor ||--o| identity_profile_private : "actor_id"
```

</details>

<details>
<summary>mcp</summary>

```mermaid
%%{init: {"theme":"base","fontFamily":"Arial, Helvetica, sans-serif","themeVariables":{"fontFamily":"Arial, Helvetica, sans-serif","primaryColor":"#dbeafe","primaryBorderColor":"#2563eb","primaryTextColor":"#1e3a8a","lineColor":"#94a3b8","attributeBackgroundColorOdd":"#f8fafc","attributeBackgroundColorEven":"#e0e7ff","tertiaryColor":"#f8fafc"},"themeCSS":".labelBkg { background-color: #f8fafc !important; }"}}%%
erDiagram
  direction LR
  mcp_call {
    BLOB id PK
    BLOB client FK
    BLOB actor_id FK
    BLOB grant_id FK
    TEXT protocol_version FK
    TEXT primitive FK
    BLOB task_id FK
  }
  mcp_client {
    BLOB id PK
  }
  mcp_client_profile {
    BLOB client PK, FK
  }
  mcp_grant {
    BLOB id PK
    BLOB client FK
    BLOB actor_id FK
    BLOB revoked_by FK
  }
  mcp_grant_scope {
    INTEGER id PK
    BLOB grant_id FK
    TEXT scope FK
  }
  mcp_input_kind {
    TEXT code PK
  }
  mcp_input_request {
    BLOB id PK
    BLOB call_id FK
    BLOB task_id FK
    BLOB client FK
    BLOB actor_id FK
    TEXT kind FK
    TEXT locale FK
    BLOB url_opened_by FK
  }
  mcp_primitive {
    TEXT code PK
    TEXT action FK
  }
  mcp_primitive_translation {
    INTEGER id PK
    TEXT primitive FK
    TEXT locale FK
  }
  mcp_protocol_version {
    TEXT code PK
  }
  mcp_scope {
    TEXT code PK
  }
  mcp_scope_action {
    INTEGER id PK
    TEXT scope FK
    TEXT action FK
  }
  mcp_scope_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  mcp_task {
    BLOB id PK
    BLOB client FK
    BLOB actor_id FK
    BLOB grant_id FK
    BLOB call_id FK
  }
  mcp_token {
    BLOB id PK
    BLOB grant_id FK
    BLOB rotated_from FK
  }
  mcp_task |o--o{ mcp_call : "task_id"
  mcp_primitive |o--o{ mcp_call : "primitive"
  mcp_protocol_version ||--o{ mcp_call : "protocol_version"
  mcp_grant |o--o{ mcp_call : "grant_id"
  identity_actor |o--o{ mcp_call : "actor_id"
  mcp_client |o--o{ mcp_call : "client"
  mcp_client ||--o| mcp_client_profile : "client"
  identity_actor |o--o{ mcp_grant : "revoked_by"
  identity_actor ||--o{ mcp_grant : "actor_id"
  mcp_client ||--o{ mcp_grant : "client"
  mcp_scope ||--o{ mcp_grant_scope : "scope"
  mcp_grant ||--o{ mcp_grant_scope : "grant_id"
  identity_actor |o--o{ mcp_input_request : "url_opened_by"
  platform_locale |o--o{ mcp_input_request : "locale"
  mcp_input_kind ||--o{ mcp_input_request : "kind"
  identity_actor ||--o{ mcp_input_request : "actor_id"
  mcp_client ||--o{ mcp_input_request : "client"
  mcp_task |o--o{ mcp_input_request : "task_id"
  mcp_call ||--o{ mcp_input_request : "call_id"
  access_action ||--o{ mcp_primitive : "action"
  platform_locale ||--o{ mcp_primitive_translation : "locale"
  mcp_primitive ||--o{ mcp_primitive_translation : "primitive"
  access_action ||--o{ mcp_scope_action : "action"
  mcp_scope ||--o{ mcp_scope_action : "scope"
  platform_locale ||--o{ mcp_scope_label : "locale"
  mcp_scope ||--o{ mcp_scope_label : "code"
  mcp_call ||--o{ mcp_task : "call_id"
  mcp_grant |o--o{ mcp_task : "grant_id"
  identity_actor |o--o{ mcp_task : "actor_id"
  mcp_client ||--o{ mcp_task : "client"
  mcp_token |o--o{ mcp_token : "rotated_from"
  mcp_grant ||--o{ mcp_token : "grant_id"
```

</details>

<details>
<summary>media</summary>

```mermaid
%%{init: {"theme":"base","fontFamily":"Arial, Helvetica, sans-serif","themeVariables":{"fontFamily":"Arial, Helvetica, sans-serif","primaryColor":"#dbeafe","primaryBorderColor":"#2563eb","primaryTextColor":"#1e3a8a","lineColor":"#94a3b8","attributeBackgroundColorOdd":"#f8fafc","attributeBackgroundColorEven":"#e0e7ff","tertiaryColor":"#f8fafc"},"themeCSS":".labelBkg { background-color: #f8fafc !important; }"}}%%
erDiagram
  direction LR
  media_asset {
    BLOB id PK
    BLOB uploaded_by FK
  }
  media_job {
    BLOB id PK
    BLOB asset_id FK
  }
  media_variant {
    INTEGER id PK
    BLOB asset_id FK
  }
  identity_actor |o--o{ media_asset : "uploaded_by"
  media_asset ||--o{ media_job : "asset_id"
  media_asset ||--o{ media_variant : "asset_id"
```

</details>

<details>
<summary>platform</summary>

```mermaid
%%{init: {"theme":"base","fontFamily":"Arial, Helvetica, sans-serif","themeVariables":{"fontFamily":"Arial, Helvetica, sans-serif","primaryColor":"#dbeafe","primaryBorderColor":"#2563eb","primaryTextColor":"#1e3a8a","lineColor":"#94a3b8","attributeBackgroundColorOdd":"#f8fafc","attributeBackgroundColorEven":"#e0e7ff","tertiaryColor":"#f8fafc"},"themeCSS":".labelBkg { background-color: #f8fafc !important; }"}}%%
erDiagram
  direction LR
  platform_audit_log {
    BLOB id PK
    BLOB actor_id FK
    TEXT client_id FK
  }
  platform_cell {
    INTEGER id PK
    TEXT region FK
  }
  platform_consumer_position {
    INTEGER id PK
    TEXT consumer FK
  }
  platform_data_dictionary {
    INTEGER id PK
    TEXT legal_class FK
  }
  platform_data_table {
    INTEGER id PK
    TEXT purpose FK
  }
  platform_domain_event {
    INTEGER position PK
    TEXT type FK
  }
  platform_etl_quarantine {
    INTEGER id PK
  }
  platform_event_consumer {
    TEXT code PK
  }
  platform_event_consumer_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  platform_event_delivery {
    INTEGER id PK
    INTEGER event_position FK
    TEXT consumer FK
  }
  platform_event_type {
    TEXT code PK
  }
  platform_feed_epoch {
    TEXT epoch PK
  }
  platform_idempotency_record {
    INTEGER id PK
    BLOB actor_id FK
  }
  platform_legacy_id_map {
    INTEGER id PK
  }
  platform_lifecycle {
    TEXT code PK
  }
  platform_lifecycle_state {
    INTEGER id PK
    TEXT lifecycle FK
  }
  platform_lifecycle_state_label {
    INTEGER id PK
    INTEGER state_id FK
    TEXT locale FK
  }
  platform_lifecycle_transition {
    INTEGER id PK
    TEXT lifecycle FK
    TEXT from_state FK
    TEXT to_state FK
  }
  platform_locale {
    TEXT code PK
  }
  platform_public_change {
    INTEGER seq PK
    TEXT epoch FK
  }
  platform_region {
    TEXT code PK
  }
  platform_region_country {
    INTEGER id PK
    TEXT region FK
  }
  platform_region_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  platform_schema_deprecation {
    INTEGER id PK
  }
  platform_schema_migration {
    INTEGER version PK
  }
  mcp_client |o--o{ platform_audit_log : "client_id"
  identity_actor ||--o{ platform_audit_log : "actor_id"
  platform_region ||--o{ platform_cell : "region"
  platform_event_consumer ||--o{ platform_consumer_position : "consumer"
  privacy_legal_class ||--o{ platform_data_dictionary : "legal_class"
  privacy_purpose |o--o{ platform_data_table : "purpose"
  platform_event_type ||--o{ platform_domain_event : "type"
  platform_locale ||--o{ platform_event_consumer_label : "locale"
  platform_event_consumer ||--o{ platform_event_consumer_label : "code"
  platform_event_consumer ||--o{ platform_event_delivery : "consumer"
  platform_domain_event ||--o{ platform_event_delivery : "event_position"
  identity_actor ||--o{ platform_idempotency_record : "actor_id"
  platform_lifecycle ||--o{ platform_lifecycle_state : "lifecycle"
  platform_locale ||--o{ platform_lifecycle_state_label : "locale"
  platform_lifecycle_state ||--o{ platform_lifecycle_state_label : "state_id"
  platform_lifecycle_state ||--o{ platform_lifecycle_transition : "lifecycle, to_state"
  platform_lifecycle_state ||--o{ platform_lifecycle_transition : "lifecycle, from_state"
  platform_lifecycle ||--o{ platform_lifecycle_transition : "lifecycle"
  platform_feed_epoch ||--o{ platform_public_change : "epoch"
  platform_region ||--o{ platform_region_country : "region"
  platform_locale ||--o{ platform_region_label : "locale"
  platform_region ||--o{ platform_region_label : "code"
```

</details>

<details>
<summary>privacy</summary>

```mermaid
%%{init: {"theme":"base","fontFamily":"Arial, Helvetica, sans-serif","themeVariables":{"fontFamily":"Arial, Helvetica, sans-serif","primaryColor":"#dbeafe","primaryBorderColor":"#2563eb","primaryTextColor":"#1e3a8a","lineColor":"#94a3b8","attributeBackgroundColorOdd":"#f8fafc","attributeBackgroundColorEven":"#e0e7ff","tertiaryColor":"#f8fafc"},"themeCSS":".labelBkg { background-color: #f8fafc !important; }"}}%%
erDiagram
  direction LR
  privacy_breach {
    BLOB id PK
  }
  privacy_breach_text {
    BLOB breach_id PK, FK
  }
  privacy_consent {
    BLOB id PK
    BLOB actor_id FK
    TEXT purpose FK
    TEXT notice_locale FK
  }
  privacy_erasure_ledger {
    INTEGER seq PK
    BLOB actor_id FK
    BLOB request_id FK
  }
  privacy_jurisdiction {
    TEXT code PK
  }
  privacy_jurisdiction_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  privacy_lawful_basis {
    TEXT code PK
  }
  privacy_lawful_basis_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  privacy_legal_class {
    TEXT code PK
  }
  privacy_legal_class_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  privacy_processing_record {
    BLOB id PK
    TEXT purpose FK
    TEXT lawful_basis FK
    BLOB supersedes_id FK
    BLOB created_by FK
  }
  privacy_purpose {
    TEXT code PK
  }
  privacy_purpose_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  privacy_refusal_ground {
    TEXT code PK
  }
  privacy_refusal_ground_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  privacy_request {
    BLOB id PK
    TEXT kind FK
    TEXT jurisdiction FK
    BLOB actor_id FK
    TEXT refusal_ground FK
  }
  privacy_request_kind {
    TEXT code PK
  }
  privacy_request_kind_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  privacy_request_step {
    INTEGER id PK
    BLOB request_id FK
  }
  privacy_request_text {
    BLOB request_id PK, FK
  }
  privacy_retention {
    INTEGER id PK
    TEXT jurisdiction FK
  }
  privacy_transfer {
    BLOB id PK
    TEXT mechanism FK
  }
  privacy_transfer_mechanism {
    TEXT code PK
  }
  privacy_transfer_mechanism_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  privacy_breach ||--o| privacy_breach_text : "breach_id"
  platform_locale ||--o{ privacy_consent : "notice_locale"
  privacy_purpose ||--o{ privacy_consent : "purpose"
  identity_actor ||--o{ privacy_consent : "actor_id"
  privacy_request |o--o{ privacy_erasure_ledger : "request_id"
  identity_actor |o--o{ privacy_erasure_ledger : "actor_id"
  platform_locale ||--o{ privacy_jurisdiction_label : "locale"
  privacy_jurisdiction ||--o{ privacy_jurisdiction_label : "code"
  platform_locale ||--o{ privacy_lawful_basis_label : "locale"
  privacy_lawful_basis ||--o{ privacy_lawful_basis_label : "code"
  platform_locale ||--o{ privacy_legal_class_label : "locale"
  privacy_legal_class ||--o{ privacy_legal_class_label : "code"
  identity_actor ||--o{ privacy_processing_record : "created_by"
  privacy_processing_record |o--o{ privacy_processing_record : "supersedes_id"
  privacy_lawful_basis ||--o{ privacy_processing_record : "lawful_basis"
  privacy_purpose ||--o{ privacy_processing_record : "purpose"
  platform_locale ||--o{ privacy_purpose_label : "locale"
  privacy_purpose ||--o{ privacy_purpose_label : "code"
  platform_locale ||--o{ privacy_refusal_ground_label : "locale"
  privacy_refusal_ground ||--o{ privacy_refusal_ground_label : "code"
  privacy_refusal_ground |o--o{ privacy_request : "refusal_ground"
  identity_actor |o--o{ privacy_request : "actor_id"
  privacy_jurisdiction ||--o{ privacy_request : "jurisdiction"
  privacy_request_kind ||--o{ privacy_request : "kind"
  platform_locale ||--o{ privacy_request_kind_label : "locale"
  privacy_request_kind ||--o{ privacy_request_kind_label : "code"
  privacy_request ||--o{ privacy_request_step : "request_id"
  privacy_request ||--o| privacy_request_text : "request_id"
  privacy_jurisdiction |o--o{ privacy_retention : "jurisdiction"
  privacy_transfer_mechanism ||--o{ privacy_transfer : "mechanism"
  platform_locale ||--o{ privacy_transfer_mechanism_label : "locale"
  privacy_transfer_mechanism ||--o{ privacy_transfer_mechanism_label : "code"
```

</details>

<details>
<summary>schedule</summary>

```mermaid
%%{init: {"theme":"base","fontFamily":"Arial, Helvetica, sans-serif","themeVariables":{"fontFamily":"Arial, Helvetica, sans-serif","primaryColor":"#dbeafe","primaryBorderColor":"#2563eb","primaryTextColor":"#1e3a8a","lineColor":"#94a3b8","attributeBackgroundColorOdd":"#f8fafc","attributeBackgroundColorEven":"#e0e7ff","tertiaryColor":"#f8fafc"},"themeCSS":".labelBkg { background-color: #f8fafc !important; }"}}%%
erDiagram
  direction LR
  schedule_exception {
    BLOB id PK
    BLOB mosque_id FK
    BLOB approved_by FK
  }
  schedule_mosque_schedule {
    BLOB mosque_id PK, FK
  }
  schedule_policy {
    TEXT id PK
  }
  schedule_publication {
    BLOB mosque_id PK, FK
  }
  schedule_revision {
    INTEGER seq PK
    BLOB slot_id FK
    BLOB predecessor_id FK
    BLOB author_actor_id FK
  }
  schedule_revision_note {
    BLOB revision_id PK, FK
  }
  schedule_revision_time {
    INTEGER id PK
    BLOB revision_id FK
    TEXT kind FK
  }
  schedule_slot {
    BLOB id PK
    BLOB mosque_id FK
    BLOB current_revision_id FK
  }
  schedule_time_kind {
    TEXT code PK
  }
  schedule_time_kind_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  schedule_validation_issue {
    INTEGER id PK
    BLOB revision_id FK
    TEXT policy_id FK
    BLOB resolved_by FK
  }
  schedule_validation_state {
    BLOB mosque_id PK, FK
    TEXT policy_id FK
  }
  identity_actor ||--o{ schedule_exception : "approved_by"
  schedule_mosque_schedule ||--o{ schedule_exception : "mosque_id"
  directory_mosque ||--o| schedule_mosque_schedule : "mosque_id"
  schedule_mosque_schedule ||--o| schedule_publication : "mosque_id"
  identity_actor |o--o{ schedule_revision : "author_actor_id"
  schedule_revision |o--o{ schedule_revision : "predecessor_id"
  schedule_slot ||--o{ schedule_revision : "slot_id"
  schedule_revision ||--o| schedule_revision_note : "revision_id"
  schedule_time_kind ||--o{ schedule_revision_time : "kind"
  schedule_revision ||--o{ schedule_revision_time : "revision_id"
  schedule_revision ||--o{ schedule_slot : "current_revision_id"
  schedule_mosque_schedule ||--o{ schedule_slot : "mosque_id"
  platform_locale ||--o{ schedule_time_kind_label : "locale"
  schedule_time_kind ||--o{ schedule_time_kind_label : "code"
  identity_actor |o--o{ schedule_validation_issue : "resolved_by"
  schedule_policy ||--o{ schedule_validation_issue : "policy_id"
  schedule_revision ||--o{ schedule_validation_issue : "revision_id"
  schedule_policy ||--o{ schedule_validation_state : "policy_id"
  schedule_mosque_schedule ||--o| schedule_validation_state : "mosque_id"
```

</details>

<details>
<summary>season</summary>

```mermaid
%%{init: {"theme":"base","fontFamily":"Arial, Helvetica, sans-serif","themeVariables":{"fontFamily":"Arial, Helvetica, sans-serif","primaryColor":"#dbeafe","primaryBorderColor":"#2563eb","primaryTextColor":"#1e3a8a","lineColor":"#94a3b8","attributeBackgroundColorOdd":"#f8fafc","attributeBackgroundColorEven":"#e0e7ff","tertiaryColor":"#f8fafc"},"themeCSS":".labelBkg { background-color: #f8fafc !important; }"}}%%
erDiagram
  direction LR
  season_program {
    BLOB id PK
    BLOB mosque_id FK
    TEXT kind FK
    BLOB confirmed_by FK
  }
  season_program_kind {
    TEXT code PK
  }
  season_program_kind_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  season_program_session {
    BLOB id PK
    BLOB program_id FK
    TEXT kind FK
  }
  season_season {
    BLOB id PK
    TEXT kind FK
    BLOB updated_by FK
  }
  season_session_kind {
    TEXT code PK
  }
  season_session_kind_label {
    INTEGER id PK
    TEXT code FK
    TEXT locale FK
  }
  season_session_person {
    INTEGER id PK
    BLOB session_id FK
  }
  identity_actor |o--o{ season_program : "confirmed_by"
  season_program_kind ||--o{ season_program : "kind"
  directory_mosque ||--o{ season_program : "mosque_id"
  platform_locale ||--o{ season_program_kind_label : "locale"
  season_program_kind ||--o{ season_program_kind_label : "code"
  season_session_kind ||--o{ season_program_session : "kind"
  season_program ||--o{ season_program_session : "program_id"
  identity_actor |o--o{ season_season : "updated_by"
  season_program_kind ||--o{ season_season : "kind"
  platform_locale ||--o{ season_session_kind_label : "locale"
  season_session_kind ||--o{ season_session_kind_label : "code"
  season_program_session ||--o{ season_session_person : "session_id"
```

</details>

<details>
<summary>stewardship</summary>

```mermaid
%%{init: {"theme":"base","fontFamily":"Arial, Helvetica, sans-serif","themeVariables":{"fontFamily":"Arial, Helvetica, sans-serif","primaryColor":"#dbeafe","primaryBorderColor":"#2563eb","primaryTextColor":"#1e3a8a","lineColor":"#94a3b8","attributeBackgroundColorOdd":"#f8fafc","attributeBackgroundColorEven":"#e0e7ff","tertiaryColor":"#f8fafc"},"themeCSS":".labelBkg { background-color: #f8fafc !important; }"}}%%
erDiagram
  direction LR
  stewardship_grant {
    BLOB id PK
    BLOB actor_id FK
    BLOB mosque_id FK
    BLOB request_id FK
    BLOB granted_by FK
    BLOB revoked_by FK
  }
  stewardship_request {
    BLOB id PK
    BLOB mosque_id FK
    BLOB actor_id FK
    BLOB decided_by FK
  }
  stewardship_request_text {
    BLOB request_id PK, FK
  }
  identity_actor |o--o{ stewardship_grant : "revoked_by"
  identity_actor |o--o{ stewardship_grant : "granted_by"
  stewardship_request |o--o{ stewardship_grant : "request_id"
  directory_mosque ||--o{ stewardship_grant : "mosque_id"
  identity_actor ||--o{ stewardship_grant : "actor_id"
  identity_actor |o--o{ stewardship_request : "decided_by"
  identity_actor ||--o{ stewardship_request : "actor_id"
  directory_mosque ||--o{ stewardship_request : "mosque_id"
  stewardship_request ||--o| stewardship_request_text : "request_id"
```

</details>

<!-- END generated diagrams -->

## Where to start reading

| Read | What it is |
|---|---|
| [`database-design.md`](database-design.md) | The design, section by section. Start here. |
| [`adapters/sqlite/migrations/`](adapters/sqlite/migrations/) | The schema, as two SQL files. |
| [`examples/later_features.sql`](examples/later_features.sql) | Seven later changes made without changing an old table. |
| [`core/`](core/) | The rules that Verus proves. |
| [`verification/README.md`](verification/README.md) | What each check does and what it trusts. |
| [`legacy-map.md`](legacy-map.md) | Where each old table and column goes. |
| [`jamaat-alarms.md`](jamaat-alarms.md) | Whether a jamaat alarm rings at the right moment: the rules, the evidence, what stays outside the schema. |

## How it is checked

One command runs every check and stops at the first failure:
```text
VERUS_HOME=<folder that holds the verus binary> cargo run --release -p masjiduna_verify --bin verify
```

GitHub runs this command on every push.

Verus is a tool that proves Rust code meets its specification.
RC/DC is a test criterion that shows each condition of each rule matters.

| Check | What it means |
|---|---|
| Verus proofs | Every proof of the core holds, and none is skipped. |
| Mutants | Each deliberate bug in the core breaks a proof. |
| Rules on SQLite | Every condition meets RC/DC, or the pair is proven impossible. |
| Model comparisons | SQLite does what the proven model says. |
| Triggers with no condition | Each one refuses with its own message. |
| Overwrite by `INSERT OR REPLACE` | A kept row cannot be replaced. |
| Lifecycles | Every state and move is tried on SQLite. |
| Statecharts | They match the core and the W3C schema. |
| Type and key rules | Every table follows the schema's conventions. |

The figures of the last run are in [`verification/RESULTS.md`](verification/RESULTS.md) and [`verification/README.md`](verification/README.md).

## What is not checked

- A proof covers the Rust model of a rule.
- The SQL of the rule is tested against that model, not proven.
- Every check ran on SQLite only, so another database needs its own adapter and tests ([section 17](database-design.md#17-portability)).
- The proofs cover the shape of a migration, not the rows it inserts.
- Nothing checks that the application asks the access rules, with honest attributes.
- Nothing decides whether a deployment meets a data protection law.
- Nobody but a person can say whether each column is classified correctly.

## Build it yourself

- Verus release [`0.2026.11.22.1ce6a59`](https://github.com/verus-lang/verus/releases/tag/release/0.2026.11.22.1ce6a59). Unzip it and set `VERUS_HOME` to its folder.
- The Rust toolchain `1.100.0`, which this Verus release names, and `xmllint`. SQLite is built from source by `rusqlite`.

## Status

- This is a design. It is applied to no real database.
- The open decisions belong to the owner ([section 13](database-design.md#13-open-decisions)).
- Moving data between cells and routing at sign-in are not built ([18.7](database-design.md#187-adding-regions-and-moving-places)).

## Licence

Copyright 2026-present Arafat Husayn

Licensed under the GNU Affero General Public License, version 3 only (`AGPL-3.0-only`). See [`LICENSE`](LICENSE). This covers the generated statecharts too.

[`verification/w3c-scxml/`](verification/w3c-scxml/) is excluded: it holds W3C's schema files under W3C's own licence.
