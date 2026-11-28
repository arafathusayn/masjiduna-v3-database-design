// SPDX-License-Identifier: AGPL-3.0-only
//! Identifiers that cross a port have their own types, so one cannot be passed for another.
//!
//! Every row identity of ours is a UUID version 7 (RFC 9562), stored as 16 bytes. The
//! application makes the identifiers through an `IdSource`. A shape check proves the layout only:
//! it cannot tell a true time or good randomness, and uniqueness across cells rests on the random
//! bits, which is a probability, not a proof.
use masjiduna_core::ids::is_uuid7_exec;

/// A UUID as its 16 stored bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Uuid(pub [u8; 16]);

impl Uuid {
    /// Version 7 and variant 10, by the verified check of the core.
    pub fn is_v7(&self) -> bool {
        is_uuid7_exec(&self.0)
    }

    /// The canonical text: lower-case hex in 8-4-4-4-12. This is the form at every edge
    /// (feeds, addresses, MCP results).
    pub fn to_text(&self) -> String {
        let h: String = self.0.iter().map(|b| format!("{b:02x}")).collect();
        format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
    }

    /// Reads the canonical text. Upper case, missing hyphens or any other spelling is refused, so
    /// each identifier has one text form.
    pub fn parse_text(s: &str) -> Option<Uuid> {
        let b = s.as_bytes();
        if b.len() != 36 || b[8] != b'-' || b[13] != b'-' || b[18] != b'-' || b[23] != b'-' {
            return None;
        }
        let hex: Vec<u8> = b.iter().copied().filter(|c| *c != b'-').collect();
        if hex.len() != 32 || !hex.iter().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c)) {
            return None;
        }
        let mut out = [0u8; 16];
        for (i, o) in out.iter_mut().enumerate() {
            *o = u8::from_str_radix(std::str::from_utf8(&hex[2 * i..2 * i + 2]).ok()?, 16).ok()?;
        }
        Some(Uuid(out))
    }

    pub fn from_slice(b: &[u8]) -> Option<Uuid> {
        <[u8; 16]>::try_from(b).ok().map(Uuid)
    }
}

/// Where new identifiers come from. The adapter's source uses the system clock and the
/// operating system's random numbers; a test can pass a fixed sequence.
pub trait IdSource {
    fn next_id(&mut self) -> Uuid;
}

/// `identity_actor.id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ActorId(pub Uuid);

/// `directory_mosque.id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MosqueId(pub Uuid);

/// `access_policy.id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PolicyId(pub Uuid);

/// `platform_region.code`: the region of a cell.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Region(pub String);

/// `platform_schema_migration.version`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MigrationVersion(pub u64);

/// The seeded actor that a released column points at, the same in every cell.
pub const ERASED_ACTOR: ActorId = ActorId(Uuid([0, 0, 0, 0, 0, 0, 0x70, 0, 0x80, 0, 0, 0, 0, 0, 0, 1]));
/// The seeded actor that rows written by migrations point at, the same in every cell.
pub const SYSTEM_ACTOR: ActorId = ActorId(Uuid([0, 0, 0, 0, 0, 0, 0x70, 0, 0x80, 0, 0, 0, 0, 0, 0, 2]));
