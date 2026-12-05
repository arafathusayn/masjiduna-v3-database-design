// SPDX-License-Identifier: AGPL-3.0-only
//! The Masjiduna migration runner.
//!
//! A migration reaches the database only when three checks admit it: the allow-list
//! (`allow`, plain Rust), the verified gate (`masjiduna_core::additive::admitted_exec`) on a
//! scratch copy and again inside the real transaction, and the verified ledger decision
//! (`masjiduna_core::ledger::plan_exec`). Nothing here can skip a check.
//!
//! The proofs cover the Rust models in `masjiduna_core`. They do not cover this crate, the SQL
//! text, rusqlite or SQLite.
#![forbid(unsafe_code)]

pub mod access;
pub mod allow;
pub mod connection;
pub mod dictionary;
pub mod erasure;
pub mod lifecycle;
pub mod reminder;
pub mod run;
pub mod schema;
pub mod split;
pub mod sqltext;
