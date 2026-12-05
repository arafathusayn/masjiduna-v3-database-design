// SPDX-License-Identifier: AGPL-3.0-only
//! The ports of the Masjiduna design.
//!
//! A port is a trait for one thing the verified core needs from outside: the schema catalogue,
//! the migration ledger, the policy source, the lifecycle source and the clock. This crate also
//! holds the code that is written once against those traits: the migration flow, and the
//! building of a verified access request. It does no I/O and names no database. The SQLite
//! adapter (`adapters/sqlite`) implements the traits; another engine would need its own adapter.
#![forbid(unsafe_code)]

pub mod access;
pub mod ids;
pub mod lifecycle;
pub mod migration;
pub mod reminder;

/// The time source. The adapter's clock reads the system time; a test can pass a fixed one.
pub trait Clock {
    fn now_ms(&self) -> i64;
}
