//! Identifiers that cross a port have their own types, so one cannot be passed for another.
//! Only the identifiers that the existing code handles are here.

/// `identity_actor.id`: the Better Auth user id for a person, or a service id.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ActorId(pub String);

/// `directory_mosque.id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MosqueId(pub i64);

/// `access_policy.id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PolicyId(pub i64);

/// `platform_schema_migration.version`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MigrationVersion(pub u64);
