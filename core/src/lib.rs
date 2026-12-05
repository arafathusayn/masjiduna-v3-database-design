// SPDX-License-Identifier: AGPL-3.0-only
//! Verified rules of the Masjiduna database design.
//!
//! Every function in this crate is checked by Verus with `--no-cheating`.
//! The crate uses none of the escape hatches that the `verify` program scans for.
//! It proves statements about the Rust models written here. It does not read SQL.
//! The `rcdc` runner next to this crate compares these models with a real SQLite engine.
#![forbid(unsafe_code)]

pub mod abac;
pub mod additive;
pub mod coupling;
pub mod coverage;
pub mod erasure;
pub mod ids;
pub mod ledger;
pub mod lifecycle;
pub mod lifecycles;
pub mod partial_unique;
pub mod presence;
pub mod region;
pub mod reminder;
pub mod residency;
pub mod revision;
pub mod schedule;
pub mod tri;
pub mod zone;
