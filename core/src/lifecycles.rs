// SPDX-License-Identifier: AGPL-3.0-only
//! The status machines of the schema, one for each status column.
//!
//! Each status is a Rust enum. `code` and `parse` are inverse of each other:
//! `parse_spec(x.code_spec()) == Some(x)`, and `parse_spec(s) == Some(x)` only when
//! `x.code_spec() == s` (the theorems `theorem_*_codes`). Every `match` lists every state.
//!
//! `Lifecycle` lists the machines. For each it gives the governed table and column, the state
//! codes in index order (index 0 is the initial state), the event names, and the `Machine`.
//! The committed SCXML files under `statecharts/` are generated from these functions; the
//! runner checks that the files, these machines, the database rows, the column's CHECK and
//! its DEFAULT are equal.
//! This file was written once by a generator script that is not kept; edit it by hand.
use vstd::prelude::*;
use crate::lifecycle::{Machine, Move};

verus! {

/// Text equality, proven.
pub fn str_eq(a: &str, b: &str) -> (r: bool)
    ensures
        r == (a@ == b@),
{
    let n = a.unicode_len();
    if n != b.unicode_len() {
        return false;
    }
    let mut i: usize = 0;
    while i < n
        invariant
            n == a@.len(),
            n == b@.len(),
            i <= n,
            forall|k: int| 0 <= k < i ==> a@[k] == b@[k],
        decreases n - i,
    {
        if a.get_char(i) != b.get_char(i) {
            return false;
        }
        i += 1;
    }
    assert(a@ =~= b@);
    true
}

/// `directory_mosque.status`. Moves: proposal.
#[derive(Clone, Copy)]
pub enum DirectoryMosqueStatus {
    Pending,
    Published,
    Rejected,
    Suppressed,
    Removed,
}

impl DirectoryMosqueStatus {
    pub open spec fn index_spec(self) -> nat {
        match self {
            DirectoryMosqueStatus::Pending => 0,
            DirectoryMosqueStatus::Published => 1,
            DirectoryMosqueStatus::Rejected => 2,
            DirectoryMosqueStatus::Suppressed => 3,
            DirectoryMosqueStatus::Removed => 4,
        }
    }

    pub fn index(self) -> (r: usize)
        ensures
            r as nat == self.index_spec(),
    {
        match self {
            DirectoryMosqueStatus::Pending => 0,
            DirectoryMosqueStatus::Published => 1,
            DirectoryMosqueStatus::Rejected => 2,
            DirectoryMosqueStatus::Suppressed => 3,
            DirectoryMosqueStatus::Removed => 4,
        }
    }

    pub fn from_index(i: usize) -> (r: Option<Self>)
        ensures
            r matches Some(x) ==> x.index_spec() == i as nat,
            r is None <==> i >= 5,
    {
        if i == 0 {
            Some(DirectoryMosqueStatus::Pending)
        } else if i == 1 {
            Some(DirectoryMosqueStatus::Published)
        } else if i == 2 {
            Some(DirectoryMosqueStatus::Rejected)
        } else if i == 3 {
            Some(DirectoryMosqueStatus::Suppressed)
        } else if i == 4 {
            Some(DirectoryMosqueStatus::Removed)
        } else {
            None
        }
    }

    pub open spec fn code_spec(self) -> Seq<char> {
        match self {
            DirectoryMosqueStatus::Pending => "pending"@,
            DirectoryMosqueStatus::Published => "published"@,
            DirectoryMosqueStatus::Rejected => "rejected"@,
            DirectoryMosqueStatus::Suppressed => "suppressed"@,
            DirectoryMosqueStatus::Removed => "removed"@,
        }
    }

    pub fn code(self) -> (r: &'static str)
        ensures
            r@ == self.code_spec(),
    {
        match self {
            DirectoryMosqueStatus::Pending => "pending",
            DirectoryMosqueStatus::Published => "published",
            DirectoryMosqueStatus::Rejected => "rejected",
            DirectoryMosqueStatus::Suppressed => "suppressed",
            DirectoryMosqueStatus::Removed => "removed",
        }
    }

    pub open spec fn parse_spec(s: Seq<char>) -> Option<Self> {
        if s == "pending"@ {
            Some(DirectoryMosqueStatus::Pending)
        } else if s == "published"@ {
            Some(DirectoryMosqueStatus::Published)
        } else if s == "rejected"@ {
            Some(DirectoryMosqueStatus::Rejected)
        } else if s == "suppressed"@ {
            Some(DirectoryMosqueStatus::Suppressed)
        } else if s == "removed"@ {
            Some(DirectoryMosqueStatus::Removed)
        } else {
            None
        }
    }

    pub fn parse(s: &str) -> (r: Option<Self>)
        ensures
            r == Self::parse_spec(s@),
    {
        if str_eq(s, "pending") {
            Some(DirectoryMosqueStatus::Pending)
        } else if str_eq(s, "published") {
            Some(DirectoryMosqueStatus::Published)
        } else if str_eq(s, "rejected") {
            Some(DirectoryMosqueStatus::Rejected)
        } else if str_eq(s, "suppressed") {
            Some(DirectoryMosqueStatus::Suppressed)
        } else if str_eq(s, "removed") {
            Some(DirectoryMosqueStatus::Removed)
        } else {
            None
        }
    }
}

/// `code` and `parse` are inverse: parsing a code gives its state back, and a parsed state's
/// code is the parsed text.
pub proof fn theorem_directory_mosque_status_codes(x: DirectoryMosqueStatus, s: Seq<char>)
    ensures
        DirectoryMosqueStatus::parse_spec(x.code_spec()) == Some(x),
        DirectoryMosqueStatus::parse_spec(s) matches Some(y) ==> y.code_spec() == s,
{
    reveal_strlit("pending");
    reveal_strlit("published");
    reveal_strlit("rejected");
    reveal_strlit("suppressed");
    reveal_strlit("removed");
    assert("pending"@.len() != "published"@.len());
    assert("pending"@.len() != "rejected"@.len());
    assert("pending"@.len() != "suppressed"@.len());
    assert("pending"@[0] != "removed"@[0]);
    assert("published"@.len() != "rejected"@.len());
    assert("published"@.len() != "suppressed"@.len());
    assert("published"@.len() != "removed"@.len());
    assert("rejected"@.len() != "suppressed"@.len());
    assert("rejected"@.len() != "removed"@.len());
    assert("suppressed"@.len() != "removed"@.len());
}

/// `media_asset.state`. Moves: states from spec; moves proposal.
#[derive(Clone, Copy)]
pub enum MediaAssetState {
    Pending,
    Processing,
    Ready,
    Failed,
}

impl MediaAssetState {
    pub open spec fn index_spec(self) -> nat {
        match self {
            MediaAssetState::Pending => 0,
            MediaAssetState::Processing => 1,
            MediaAssetState::Ready => 2,
            MediaAssetState::Failed => 3,
        }
    }

    pub fn index(self) -> (r: usize)
        ensures
            r as nat == self.index_spec(),
    {
        match self {
            MediaAssetState::Pending => 0,
            MediaAssetState::Processing => 1,
            MediaAssetState::Ready => 2,
            MediaAssetState::Failed => 3,
        }
    }

    pub fn from_index(i: usize) -> (r: Option<Self>)
        ensures
            r matches Some(x) ==> x.index_spec() == i as nat,
            r is None <==> i >= 4,
    {
        if i == 0 {
            Some(MediaAssetState::Pending)
        } else if i == 1 {
            Some(MediaAssetState::Processing)
        } else if i == 2 {
            Some(MediaAssetState::Ready)
        } else if i == 3 {
            Some(MediaAssetState::Failed)
        } else {
            None
        }
    }

    pub open spec fn code_spec(self) -> Seq<char> {
        match self {
            MediaAssetState::Pending => "pending"@,
            MediaAssetState::Processing => "processing"@,
            MediaAssetState::Ready => "ready"@,
            MediaAssetState::Failed => "failed"@,
        }
    }

    pub fn code(self) -> (r: &'static str)
        ensures
            r@ == self.code_spec(),
    {
        match self {
            MediaAssetState::Pending => "pending",
            MediaAssetState::Processing => "processing",
            MediaAssetState::Ready => "ready",
            MediaAssetState::Failed => "failed",
        }
    }

    pub open spec fn parse_spec(s: Seq<char>) -> Option<Self> {
        if s == "pending"@ {
            Some(MediaAssetState::Pending)
        } else if s == "processing"@ {
            Some(MediaAssetState::Processing)
        } else if s == "ready"@ {
            Some(MediaAssetState::Ready)
        } else if s == "failed"@ {
            Some(MediaAssetState::Failed)
        } else {
            None
        }
    }

    pub fn parse(s: &str) -> (r: Option<Self>)
        ensures
            r == Self::parse_spec(s@),
    {
        if str_eq(s, "pending") {
            Some(MediaAssetState::Pending)
        } else if str_eq(s, "processing") {
            Some(MediaAssetState::Processing)
        } else if str_eq(s, "ready") {
            Some(MediaAssetState::Ready)
        } else if str_eq(s, "failed") {
            Some(MediaAssetState::Failed)
        } else {
            None
        }
    }
}

/// `code` and `parse` are inverse: parsing a code gives its state back, and a parsed state's
/// code is the parsed text.
pub proof fn theorem_media_asset_state_codes(x: MediaAssetState, s: Seq<char>)
    ensures
        MediaAssetState::parse_spec(x.code_spec()) == Some(x),
        MediaAssetState::parse_spec(s) matches Some(y) ==> y.code_spec() == s,
{
    reveal_strlit("pending");
    reveal_strlit("processing");
    reveal_strlit("ready");
    reveal_strlit("failed");
    assert("pending"@.len() != "processing"@.len());
    assert("pending"@.len() != "ready"@.len());
    assert("pending"@.len() != "failed"@.len());
    assert("processing"@.len() != "ready"@.len());
    assert("processing"@.len() != "failed"@.len());
    assert("ready"@.len() != "failed"@.len());
}

/// `media_job.status`. Moves: proposal.
#[derive(Clone, Copy)]
pub enum MediaJobStatus {
    Queued,
    Leased,
    Done,
    Failed,
}

impl MediaJobStatus {
    pub open spec fn index_spec(self) -> nat {
        match self {
            MediaJobStatus::Queued => 0,
            MediaJobStatus::Leased => 1,
            MediaJobStatus::Done => 2,
            MediaJobStatus::Failed => 3,
        }
    }

    pub fn index(self) -> (r: usize)
        ensures
            r as nat == self.index_spec(),
    {
        match self {
            MediaJobStatus::Queued => 0,
            MediaJobStatus::Leased => 1,
            MediaJobStatus::Done => 2,
            MediaJobStatus::Failed => 3,
        }
    }

    pub fn from_index(i: usize) -> (r: Option<Self>)
        ensures
            r matches Some(x) ==> x.index_spec() == i as nat,
            r is None <==> i >= 4,
    {
        if i == 0 {
            Some(MediaJobStatus::Queued)
        } else if i == 1 {
            Some(MediaJobStatus::Leased)
        } else if i == 2 {
            Some(MediaJobStatus::Done)
        } else if i == 3 {
            Some(MediaJobStatus::Failed)
        } else {
            None
        }
    }

    pub open spec fn code_spec(self) -> Seq<char> {
        match self {
            MediaJobStatus::Queued => "queued"@,
            MediaJobStatus::Leased => "leased"@,
            MediaJobStatus::Done => "done"@,
            MediaJobStatus::Failed => "failed"@,
        }
    }

    pub fn code(self) -> (r: &'static str)
        ensures
            r@ == self.code_spec(),
    {
        match self {
            MediaJobStatus::Queued => "queued",
            MediaJobStatus::Leased => "leased",
            MediaJobStatus::Done => "done",
            MediaJobStatus::Failed => "failed",
        }
    }

    pub open spec fn parse_spec(s: Seq<char>) -> Option<Self> {
        if s == "queued"@ {
            Some(MediaJobStatus::Queued)
        } else if s == "leased"@ {
            Some(MediaJobStatus::Leased)
        } else if s == "done"@ {
            Some(MediaJobStatus::Done)
        } else if s == "failed"@ {
            Some(MediaJobStatus::Failed)
        } else {
            None
        }
    }

    pub fn parse(s: &str) -> (r: Option<Self>)
        ensures
            r == Self::parse_spec(s@),
    {
        if str_eq(s, "queued") {
            Some(MediaJobStatus::Queued)
        } else if str_eq(s, "leased") {
            Some(MediaJobStatus::Leased)
        } else if str_eq(s, "done") {
            Some(MediaJobStatus::Done)
        } else if str_eq(s, "failed") {
            Some(MediaJobStatus::Failed)
        } else {
            None
        }
    }
}

/// `code` and `parse` are inverse: parsing a code gives its state back, and a parsed state's
/// code is the parsed text.
pub proof fn theorem_media_job_status_codes(x: MediaJobStatus, s: Seq<char>)
    ensures
        MediaJobStatus::parse_spec(x.code_spec()) == Some(x),
        MediaJobStatus::parse_spec(s) matches Some(y) ==> y.code_spec() == s,
{
    reveal_strlit("queued");
    reveal_strlit("leased");
    reveal_strlit("done");
    reveal_strlit("failed");
    assert("queued"@[0] != "leased"@[0]);
    assert("queued"@.len() != "done"@.len());
    assert("queued"@[0] != "failed"@[0]);
    assert("leased"@.len() != "done"@.len());
    assert("leased"@[0] != "failed"@[0]);
    assert("done"@.len() != "failed"@.len());
}

/// `directory_mosque_media.status`. Moves: proposal.
#[derive(Clone, Copy)]
pub enum MosqueMediaStatus {
    Draft,
    Published,
    Removed,
}

impl MosqueMediaStatus {
    pub open spec fn index_spec(self) -> nat {
        match self {
            MosqueMediaStatus::Draft => 0,
            MosqueMediaStatus::Published => 1,
            MosqueMediaStatus::Removed => 2,
        }
    }

    pub fn index(self) -> (r: usize)
        ensures
            r as nat == self.index_spec(),
    {
        match self {
            MosqueMediaStatus::Draft => 0,
            MosqueMediaStatus::Published => 1,
            MosqueMediaStatus::Removed => 2,
        }
    }

    pub fn from_index(i: usize) -> (r: Option<Self>)
        ensures
            r matches Some(x) ==> x.index_spec() == i as nat,
            r is None <==> i >= 3,
    {
        if i == 0 {
            Some(MosqueMediaStatus::Draft)
        } else if i == 1 {
            Some(MosqueMediaStatus::Published)
        } else if i == 2 {
            Some(MosqueMediaStatus::Removed)
        } else {
            None
        }
    }

    pub open spec fn code_spec(self) -> Seq<char> {
        match self {
            MosqueMediaStatus::Draft => "draft"@,
            MosqueMediaStatus::Published => "published"@,
            MosqueMediaStatus::Removed => "removed"@,
        }
    }

    pub fn code(self) -> (r: &'static str)
        ensures
            r@ == self.code_spec(),
    {
        match self {
            MosqueMediaStatus::Draft => "draft",
            MosqueMediaStatus::Published => "published",
            MosqueMediaStatus::Removed => "removed",
        }
    }

    pub open spec fn parse_spec(s: Seq<char>) -> Option<Self> {
        if s == "draft"@ {
            Some(MosqueMediaStatus::Draft)
        } else if s == "published"@ {
            Some(MosqueMediaStatus::Published)
        } else if s == "removed"@ {
            Some(MosqueMediaStatus::Removed)
        } else {
            None
        }
    }

    pub fn parse(s: &str) -> (r: Option<Self>)
        ensures
            r == Self::parse_spec(s@),
    {
        if str_eq(s, "draft") {
            Some(MosqueMediaStatus::Draft)
        } else if str_eq(s, "published") {
            Some(MosqueMediaStatus::Published)
        } else if str_eq(s, "removed") {
            Some(MosqueMediaStatus::Removed)
        } else {
            None
        }
    }
}

/// `code` and `parse` are inverse: parsing a code gives its state back, and a parsed state's
/// code is the parsed text.
pub proof fn theorem_mosque_media_status_codes(x: MosqueMediaStatus, s: Seq<char>)
    ensures
        MosqueMediaStatus::parse_spec(x.code_spec()) == Some(x),
        MosqueMediaStatus::parse_spec(s) matches Some(y) ==> y.code_spec() == s,
{
    reveal_strlit("draft");
    reveal_strlit("published");
    reveal_strlit("removed");
    assert("draft"@.len() != "published"@.len());
    assert("draft"@.len() != "removed"@.len());
    assert("published"@.len() != "removed"@.len());
}

/// `schedule_slot.status`. Moves: spec.
#[derive(Clone, Copy)]
pub enum ScheduleSlotStatus {
    Active,
    Cancelled,
}

impl ScheduleSlotStatus {
    pub open spec fn index_spec(self) -> nat {
        match self {
            ScheduleSlotStatus::Active => 0,
            ScheduleSlotStatus::Cancelled => 1,
        }
    }

    pub fn index(self) -> (r: usize)
        ensures
            r as nat == self.index_spec(),
    {
        match self {
            ScheduleSlotStatus::Active => 0,
            ScheduleSlotStatus::Cancelled => 1,
        }
    }

    pub fn from_index(i: usize) -> (r: Option<Self>)
        ensures
            r matches Some(x) ==> x.index_spec() == i as nat,
            r is None <==> i >= 2,
    {
        if i == 0 {
            Some(ScheduleSlotStatus::Active)
        } else if i == 1 {
            Some(ScheduleSlotStatus::Cancelled)
        } else {
            None
        }
    }

    pub open spec fn code_spec(self) -> Seq<char> {
        match self {
            ScheduleSlotStatus::Active => "active"@,
            ScheduleSlotStatus::Cancelled => "cancelled"@,
        }
    }

    pub fn code(self) -> (r: &'static str)
        ensures
            r@ == self.code_spec(),
    {
        match self {
            ScheduleSlotStatus::Active => "active",
            ScheduleSlotStatus::Cancelled => "cancelled",
        }
    }

    pub open spec fn parse_spec(s: Seq<char>) -> Option<Self> {
        if s == "active"@ {
            Some(ScheduleSlotStatus::Active)
        } else if s == "cancelled"@ {
            Some(ScheduleSlotStatus::Cancelled)
        } else {
            None
        }
    }

    pub fn parse(s: &str) -> (r: Option<Self>)
        ensures
            r == Self::parse_spec(s@),
    {
        if str_eq(s, "active") {
            Some(ScheduleSlotStatus::Active)
        } else if str_eq(s, "cancelled") {
            Some(ScheduleSlotStatus::Cancelled)
        } else {
            None
        }
    }
}

/// `code` and `parse` are inverse: parsing a code gives its state back, and a parsed state's
/// code is the parsed text.
pub proof fn theorem_schedule_slot_status_codes(x: ScheduleSlotStatus, s: Seq<char>)
    ensures
        ScheduleSlotStatus::parse_spec(x.code_spec()) == Some(x),
        ScheduleSlotStatus::parse_spec(s) matches Some(y) ==> y.code_spec() == s,
{
    reveal_strlit("active");
    reveal_strlit("cancelled");
    assert("active"@.len() != "cancelled"@.len());
}

/// `season_program.status`. Moves: confirm from spec; withdraw proposal.
#[derive(Clone, Copy)]
pub enum SeasonProgramStatus {
    Unconfirmed,
    Confirmed,
    Withdrawn,
}

impl SeasonProgramStatus {
    pub open spec fn index_spec(self) -> nat {
        match self {
            SeasonProgramStatus::Unconfirmed => 0,
            SeasonProgramStatus::Confirmed => 1,
            SeasonProgramStatus::Withdrawn => 2,
        }
    }

    pub fn index(self) -> (r: usize)
        ensures
            r as nat == self.index_spec(),
    {
        match self {
            SeasonProgramStatus::Unconfirmed => 0,
            SeasonProgramStatus::Confirmed => 1,
            SeasonProgramStatus::Withdrawn => 2,
        }
    }

    pub fn from_index(i: usize) -> (r: Option<Self>)
        ensures
            r matches Some(x) ==> x.index_spec() == i as nat,
            r is None <==> i >= 3,
    {
        if i == 0 {
            Some(SeasonProgramStatus::Unconfirmed)
        } else if i == 1 {
            Some(SeasonProgramStatus::Confirmed)
        } else if i == 2 {
            Some(SeasonProgramStatus::Withdrawn)
        } else {
            None
        }
    }

    pub open spec fn code_spec(self) -> Seq<char> {
        match self {
            SeasonProgramStatus::Unconfirmed => "unconfirmed"@,
            SeasonProgramStatus::Confirmed => "confirmed"@,
            SeasonProgramStatus::Withdrawn => "withdrawn"@,
        }
    }

    pub fn code(self) -> (r: &'static str)
        ensures
            r@ == self.code_spec(),
    {
        match self {
            SeasonProgramStatus::Unconfirmed => "unconfirmed",
            SeasonProgramStatus::Confirmed => "confirmed",
            SeasonProgramStatus::Withdrawn => "withdrawn",
        }
    }

    pub open spec fn parse_spec(s: Seq<char>) -> Option<Self> {
        if s == "unconfirmed"@ {
            Some(SeasonProgramStatus::Unconfirmed)
        } else if s == "confirmed"@ {
            Some(SeasonProgramStatus::Confirmed)
        } else if s == "withdrawn"@ {
            Some(SeasonProgramStatus::Withdrawn)
        } else {
            None
        }
    }

    pub fn parse(s: &str) -> (r: Option<Self>)
        ensures
            r == Self::parse_spec(s@),
    {
        if str_eq(s, "unconfirmed") {
            Some(SeasonProgramStatus::Unconfirmed)
        } else if str_eq(s, "confirmed") {
            Some(SeasonProgramStatus::Confirmed)
        } else if str_eq(s, "withdrawn") {
            Some(SeasonProgramStatus::Withdrawn)
        } else {
            None
        }
    }
}

/// `code` and `parse` are inverse: parsing a code gives its state back, and a parsed state's
/// code is the parsed text.
pub proof fn theorem_season_program_status_codes(x: SeasonProgramStatus, s: Seq<char>)
    ensures
        SeasonProgramStatus::parse_spec(x.code_spec()) == Some(x),
        SeasonProgramStatus::parse_spec(s) matches Some(y) ==> y.code_spec() == s,
{
    reveal_strlit("unconfirmed");
    reveal_strlit("confirmed");
    reveal_strlit("withdrawn");
    assert("unconfirmed"@.len() != "confirmed"@.len());
    assert("unconfirmed"@.len() != "withdrawn"@.len());
    assert("confirmed"@[0] != "withdrawn"@[0]);
}

/// `stewardship_request.status`. Moves: approve from spec; reject and withdraw proposal.
#[derive(Clone, Copy)]
pub enum StewardshipRequestStatus {
    Pending,
    Approved,
    Rejected,
    Withdrawn,
}

impl StewardshipRequestStatus {
    pub open spec fn index_spec(self) -> nat {
        match self {
            StewardshipRequestStatus::Pending => 0,
            StewardshipRequestStatus::Approved => 1,
            StewardshipRequestStatus::Rejected => 2,
            StewardshipRequestStatus::Withdrawn => 3,
        }
    }

    pub fn index(self) -> (r: usize)
        ensures
            r as nat == self.index_spec(),
    {
        match self {
            StewardshipRequestStatus::Pending => 0,
            StewardshipRequestStatus::Approved => 1,
            StewardshipRequestStatus::Rejected => 2,
            StewardshipRequestStatus::Withdrawn => 3,
        }
    }

    pub fn from_index(i: usize) -> (r: Option<Self>)
        ensures
            r matches Some(x) ==> x.index_spec() == i as nat,
            r is None <==> i >= 4,
    {
        if i == 0 {
            Some(StewardshipRequestStatus::Pending)
        } else if i == 1 {
            Some(StewardshipRequestStatus::Approved)
        } else if i == 2 {
            Some(StewardshipRequestStatus::Rejected)
        } else if i == 3 {
            Some(StewardshipRequestStatus::Withdrawn)
        } else {
            None
        }
    }

    pub open spec fn code_spec(self) -> Seq<char> {
        match self {
            StewardshipRequestStatus::Pending => "pending"@,
            StewardshipRequestStatus::Approved => "approved"@,
            StewardshipRequestStatus::Rejected => "rejected"@,
            StewardshipRequestStatus::Withdrawn => "withdrawn"@,
        }
    }

    pub fn code(self) -> (r: &'static str)
        ensures
            r@ == self.code_spec(),
    {
        match self {
            StewardshipRequestStatus::Pending => "pending",
            StewardshipRequestStatus::Approved => "approved",
            StewardshipRequestStatus::Rejected => "rejected",
            StewardshipRequestStatus::Withdrawn => "withdrawn",
        }
    }

    pub open spec fn parse_spec(s: Seq<char>) -> Option<Self> {
        if s == "pending"@ {
            Some(StewardshipRequestStatus::Pending)
        } else if s == "approved"@ {
            Some(StewardshipRequestStatus::Approved)
        } else if s == "rejected"@ {
            Some(StewardshipRequestStatus::Rejected)
        } else if s == "withdrawn"@ {
            Some(StewardshipRequestStatus::Withdrawn)
        } else {
            None
        }
    }

    pub fn parse(s: &str) -> (r: Option<Self>)
        ensures
            r == Self::parse_spec(s@),
    {
        if str_eq(s, "pending") {
            Some(StewardshipRequestStatus::Pending)
        } else if str_eq(s, "approved") {
            Some(StewardshipRequestStatus::Approved)
        } else if str_eq(s, "rejected") {
            Some(StewardshipRequestStatus::Rejected)
        } else if str_eq(s, "withdrawn") {
            Some(StewardshipRequestStatus::Withdrawn)
        } else {
            None
        }
    }
}

/// `code` and `parse` are inverse: parsing a code gives its state back, and a parsed state's
/// code is the parsed text.
pub proof fn theorem_stewardship_request_status_codes(x: StewardshipRequestStatus, s: Seq<char>)
    ensures
        StewardshipRequestStatus::parse_spec(x.code_spec()) == Some(x),
        StewardshipRequestStatus::parse_spec(s) matches Some(y) ==> y.code_spec() == s,
{
    reveal_strlit("pending");
    reveal_strlit("approved");
    reveal_strlit("rejected");
    reveal_strlit("withdrawn");
    assert("pending"@.len() != "approved"@.len());
    assert("pending"@.len() != "rejected"@.len());
    assert("pending"@.len() != "withdrawn"@.len());
    assert("approved"@[0] != "rejected"@[0]);
    assert("approved"@.len() != "withdrawn"@.len());
    assert("rejected"@.len() != "withdrawn"@.len());
}

/// `community_review.status`. Moves: approve and edit from spec; reject and remove proposal.
#[derive(Clone, Copy)]
pub enum CommunityReviewStatus {
    Pending,
    Published,
    Rejected,
    Removed,
}

impl CommunityReviewStatus {
    pub open spec fn index_spec(self) -> nat {
        match self {
            CommunityReviewStatus::Pending => 0,
            CommunityReviewStatus::Published => 1,
            CommunityReviewStatus::Rejected => 2,
            CommunityReviewStatus::Removed => 3,
        }
    }

    pub fn index(self) -> (r: usize)
        ensures
            r as nat == self.index_spec(),
    {
        match self {
            CommunityReviewStatus::Pending => 0,
            CommunityReviewStatus::Published => 1,
            CommunityReviewStatus::Rejected => 2,
            CommunityReviewStatus::Removed => 3,
        }
    }

    pub fn from_index(i: usize) -> (r: Option<Self>)
        ensures
            r matches Some(x) ==> x.index_spec() == i as nat,
            r is None <==> i >= 4,
    {
        if i == 0 {
            Some(CommunityReviewStatus::Pending)
        } else if i == 1 {
            Some(CommunityReviewStatus::Published)
        } else if i == 2 {
            Some(CommunityReviewStatus::Rejected)
        } else if i == 3 {
            Some(CommunityReviewStatus::Removed)
        } else {
            None
        }
    }

    pub open spec fn code_spec(self) -> Seq<char> {
        match self {
            CommunityReviewStatus::Pending => "pending"@,
            CommunityReviewStatus::Published => "published"@,
            CommunityReviewStatus::Rejected => "rejected"@,
            CommunityReviewStatus::Removed => "removed"@,
        }
    }

    pub fn code(self) -> (r: &'static str)
        ensures
            r@ == self.code_spec(),
    {
        match self {
            CommunityReviewStatus::Pending => "pending",
            CommunityReviewStatus::Published => "published",
            CommunityReviewStatus::Rejected => "rejected",
            CommunityReviewStatus::Removed => "removed",
        }
    }

    pub open spec fn parse_spec(s: Seq<char>) -> Option<Self> {
        if s == "pending"@ {
            Some(CommunityReviewStatus::Pending)
        } else if s == "published"@ {
            Some(CommunityReviewStatus::Published)
        } else if s == "rejected"@ {
            Some(CommunityReviewStatus::Rejected)
        } else if s == "removed"@ {
            Some(CommunityReviewStatus::Removed)
        } else {
            None
        }
    }

    pub fn parse(s: &str) -> (r: Option<Self>)
        ensures
            r == Self::parse_spec(s@),
    {
        if str_eq(s, "pending") {
            Some(CommunityReviewStatus::Pending)
        } else if str_eq(s, "published") {
            Some(CommunityReviewStatus::Published)
        } else if str_eq(s, "rejected") {
            Some(CommunityReviewStatus::Rejected)
        } else if str_eq(s, "removed") {
            Some(CommunityReviewStatus::Removed)
        } else {
            None
        }
    }
}

/// `code` and `parse` are inverse: parsing a code gives its state back, and a parsed state's
/// code is the parsed text.
pub proof fn theorem_community_review_status_codes(x: CommunityReviewStatus, s: Seq<char>)
    ensures
        CommunityReviewStatus::parse_spec(x.code_spec()) == Some(x),
        CommunityReviewStatus::parse_spec(s) matches Some(y) ==> y.code_spec() == s,
{
    reveal_strlit("pending");
    reveal_strlit("published");
    reveal_strlit("rejected");
    reveal_strlit("removed");
    assert("pending"@.len() != "published"@.len());
    assert("pending"@.len() != "rejected"@.len());
    assert("pending"@[0] != "removed"@[0]);
    assert("published"@.len() != "rejected"@.len());
    assert("published"@.len() != "removed"@.len());
    assert("rejected"@.len() != "removed"@.len());
}

/// `community_event.status`. Moves: proposal.
#[derive(Clone, Copy)]
pub enum CommunityEventStatus {
    Published,
    Cancelled,
    Removed,
}

impl CommunityEventStatus {
    pub open spec fn index_spec(self) -> nat {
        match self {
            CommunityEventStatus::Published => 0,
            CommunityEventStatus::Cancelled => 1,
            CommunityEventStatus::Removed => 2,
        }
    }

    pub fn index(self) -> (r: usize)
        ensures
            r as nat == self.index_spec(),
    {
        match self {
            CommunityEventStatus::Published => 0,
            CommunityEventStatus::Cancelled => 1,
            CommunityEventStatus::Removed => 2,
        }
    }

    pub fn from_index(i: usize) -> (r: Option<Self>)
        ensures
            r matches Some(x) ==> x.index_spec() == i as nat,
            r is None <==> i >= 3,
    {
        if i == 0 {
            Some(CommunityEventStatus::Published)
        } else if i == 1 {
            Some(CommunityEventStatus::Cancelled)
        } else if i == 2 {
            Some(CommunityEventStatus::Removed)
        } else {
            None
        }
    }

    pub open spec fn code_spec(self) -> Seq<char> {
        match self {
            CommunityEventStatus::Published => "published"@,
            CommunityEventStatus::Cancelled => "cancelled"@,
            CommunityEventStatus::Removed => "removed"@,
        }
    }

    pub fn code(self) -> (r: &'static str)
        ensures
            r@ == self.code_spec(),
    {
        match self {
            CommunityEventStatus::Published => "published",
            CommunityEventStatus::Cancelled => "cancelled",
            CommunityEventStatus::Removed => "removed",
        }
    }

    pub open spec fn parse_spec(s: Seq<char>) -> Option<Self> {
        if s == "published"@ {
            Some(CommunityEventStatus::Published)
        } else if s == "cancelled"@ {
            Some(CommunityEventStatus::Cancelled)
        } else if s == "removed"@ {
            Some(CommunityEventStatus::Removed)
        } else {
            None
        }
    }

    pub fn parse(s: &str) -> (r: Option<Self>)
        ensures
            r == Self::parse_spec(s@),
    {
        if str_eq(s, "published") {
            Some(CommunityEventStatus::Published)
        } else if str_eq(s, "cancelled") {
            Some(CommunityEventStatus::Cancelled)
        } else if str_eq(s, "removed") {
            Some(CommunityEventStatus::Removed)
        } else {
            None
        }
    }
}

/// `code` and `parse` are inverse: parsing a code gives its state back, and a parsed state's
/// code is the parsed text.
pub proof fn theorem_community_event_status_codes(x: CommunityEventStatus, s: Seq<char>)
    ensures
        CommunityEventStatus::parse_spec(x.code_spec()) == Some(x),
        CommunityEventStatus::parse_spec(s) matches Some(y) ==> y.code_spec() == s,
{
    reveal_strlit("published");
    reveal_strlit("cancelled");
    reveal_strlit("removed");
    assert("published"@[0] != "cancelled"@[0]);
    assert("published"@.len() != "removed"@.len());
    assert("cancelled"@.len() != "removed"@.len());
}

/// `platform_event_delivery.status`. Moves: spec.
#[derive(Clone, Copy)]
pub enum EventDeliveryStatus {
    Pending,
    Leased,
    Done,
    Dead,
}

impl EventDeliveryStatus {
    pub open spec fn index_spec(self) -> nat {
        match self {
            EventDeliveryStatus::Pending => 0,
            EventDeliveryStatus::Leased => 1,
            EventDeliveryStatus::Done => 2,
            EventDeliveryStatus::Dead => 3,
        }
    }

    pub fn index(self) -> (r: usize)
        ensures
            r as nat == self.index_spec(),
    {
        match self {
            EventDeliveryStatus::Pending => 0,
            EventDeliveryStatus::Leased => 1,
            EventDeliveryStatus::Done => 2,
            EventDeliveryStatus::Dead => 3,
        }
    }

    pub fn from_index(i: usize) -> (r: Option<Self>)
        ensures
            r matches Some(x) ==> x.index_spec() == i as nat,
            r is None <==> i >= 4,
    {
        if i == 0 {
            Some(EventDeliveryStatus::Pending)
        } else if i == 1 {
            Some(EventDeliveryStatus::Leased)
        } else if i == 2 {
            Some(EventDeliveryStatus::Done)
        } else if i == 3 {
            Some(EventDeliveryStatus::Dead)
        } else {
            None
        }
    }

    pub open spec fn code_spec(self) -> Seq<char> {
        match self {
            EventDeliveryStatus::Pending => "pending"@,
            EventDeliveryStatus::Leased => "leased"@,
            EventDeliveryStatus::Done => "done"@,
            EventDeliveryStatus::Dead => "dead"@,
        }
    }

    pub fn code(self) -> (r: &'static str)
        ensures
            r@ == self.code_spec(),
    {
        match self {
            EventDeliveryStatus::Pending => "pending",
            EventDeliveryStatus::Leased => "leased",
            EventDeliveryStatus::Done => "done",
            EventDeliveryStatus::Dead => "dead",
        }
    }

    pub open spec fn parse_spec(s: Seq<char>) -> Option<Self> {
        if s == "pending"@ {
            Some(EventDeliveryStatus::Pending)
        } else if s == "leased"@ {
            Some(EventDeliveryStatus::Leased)
        } else if s == "done"@ {
            Some(EventDeliveryStatus::Done)
        } else if s == "dead"@ {
            Some(EventDeliveryStatus::Dead)
        } else {
            None
        }
    }

    pub fn parse(s: &str) -> (r: Option<Self>)
        ensures
            r == Self::parse_spec(s@),
    {
        if str_eq(s, "pending") {
            Some(EventDeliveryStatus::Pending)
        } else if str_eq(s, "leased") {
            Some(EventDeliveryStatus::Leased)
        } else if str_eq(s, "done") {
            Some(EventDeliveryStatus::Done)
        } else if str_eq(s, "dead") {
            Some(EventDeliveryStatus::Dead)
        } else {
            None
        }
    }
}

/// `code` and `parse` are inverse: parsing a code gives its state back, and a parsed state's
/// code is the parsed text.
pub proof fn theorem_event_delivery_status_codes(x: EventDeliveryStatus, s: Seq<char>)
    ensures
        EventDeliveryStatus::parse_spec(x.code_spec()) == Some(x),
        EventDeliveryStatus::parse_spec(s) matches Some(y) ==> y.code_spec() == s,
{
    reveal_strlit("pending");
    reveal_strlit("leased");
    reveal_strlit("done");
    reveal_strlit("dead");
    assert("pending"@.len() != "leased"@.len());
    assert("pending"@.len() != "done"@.len());
    assert("pending"@.len() != "dead"@.len());
    assert("leased"@.len() != "done"@.len());
    assert("leased"@.len() != "dead"@.len());
    assert("done"@[1] != "dead"@[1]);
}

/// `mcp_input_request.status`. Moves: MCP elicitation actions; expire proposal.
#[derive(Clone, Copy)]
pub enum McpInputRequestStatus {
    Pending,
    Accepted,
    Declined,
    Cancelled,
    Expired,
}

impl McpInputRequestStatus {
    pub open spec fn index_spec(self) -> nat {
        match self {
            McpInputRequestStatus::Pending => 0,
            McpInputRequestStatus::Accepted => 1,
            McpInputRequestStatus::Declined => 2,
            McpInputRequestStatus::Cancelled => 3,
            McpInputRequestStatus::Expired => 4,
        }
    }

    pub fn index(self) -> (r: usize)
        ensures
            r as nat == self.index_spec(),
    {
        match self {
            McpInputRequestStatus::Pending => 0,
            McpInputRequestStatus::Accepted => 1,
            McpInputRequestStatus::Declined => 2,
            McpInputRequestStatus::Cancelled => 3,
            McpInputRequestStatus::Expired => 4,
        }
    }

    pub fn from_index(i: usize) -> (r: Option<Self>)
        ensures
            r matches Some(x) ==> x.index_spec() == i as nat,
            r is None <==> i >= 5,
    {
        if i == 0 {
            Some(McpInputRequestStatus::Pending)
        } else if i == 1 {
            Some(McpInputRequestStatus::Accepted)
        } else if i == 2 {
            Some(McpInputRequestStatus::Declined)
        } else if i == 3 {
            Some(McpInputRequestStatus::Cancelled)
        } else if i == 4 {
            Some(McpInputRequestStatus::Expired)
        } else {
            None
        }
    }

    pub open spec fn code_spec(self) -> Seq<char> {
        match self {
            McpInputRequestStatus::Pending => "pending"@,
            McpInputRequestStatus::Accepted => "accepted"@,
            McpInputRequestStatus::Declined => "declined"@,
            McpInputRequestStatus::Cancelled => "cancelled"@,
            McpInputRequestStatus::Expired => "expired"@,
        }
    }

    pub fn code(self) -> (r: &'static str)
        ensures
            r@ == self.code_spec(),
    {
        match self {
            McpInputRequestStatus::Pending => "pending",
            McpInputRequestStatus::Accepted => "accepted",
            McpInputRequestStatus::Declined => "declined",
            McpInputRequestStatus::Cancelled => "cancelled",
            McpInputRequestStatus::Expired => "expired",
        }
    }

    pub open spec fn parse_spec(s: Seq<char>) -> Option<Self> {
        if s == "pending"@ {
            Some(McpInputRequestStatus::Pending)
        } else if s == "accepted"@ {
            Some(McpInputRequestStatus::Accepted)
        } else if s == "declined"@ {
            Some(McpInputRequestStatus::Declined)
        } else if s == "cancelled"@ {
            Some(McpInputRequestStatus::Cancelled)
        } else if s == "expired"@ {
            Some(McpInputRequestStatus::Expired)
        } else {
            None
        }
    }

    pub fn parse(s: &str) -> (r: Option<Self>)
        ensures
            r == Self::parse_spec(s@),
    {
        if str_eq(s, "pending") {
            Some(McpInputRequestStatus::Pending)
        } else if str_eq(s, "accepted") {
            Some(McpInputRequestStatus::Accepted)
        } else if str_eq(s, "declined") {
            Some(McpInputRequestStatus::Declined)
        } else if str_eq(s, "cancelled") {
            Some(McpInputRequestStatus::Cancelled)
        } else if str_eq(s, "expired") {
            Some(McpInputRequestStatus::Expired)
        } else {
            None
        }
    }
}

/// `code` and `parse` are inverse: parsing a code gives its state back, and a parsed state's
/// code is the parsed text.
pub proof fn theorem_mcp_input_request_status_codes(x: McpInputRequestStatus, s: Seq<char>)
    ensures
        McpInputRequestStatus::parse_spec(x.code_spec()) == Some(x),
        McpInputRequestStatus::parse_spec(s) matches Some(y) ==> y.code_spec() == s,
{
    reveal_strlit("pending");
    reveal_strlit("accepted");
    reveal_strlit("declined");
    reveal_strlit("cancelled");
    reveal_strlit("expired");
    assert("pending"@.len() != "accepted"@.len());
    assert("pending"@.len() != "declined"@.len());
    assert("pending"@.len() != "cancelled"@.len());
    assert("pending"@[0] != "expired"@[0]);
    assert("accepted"@[0] != "declined"@[0]);
    assert("accepted"@.len() != "cancelled"@.len());
    assert("accepted"@.len() != "expired"@.len());
    assert("declined"@.len() != "cancelled"@.len());
    assert("declined"@.len() != "expired"@.len());
    assert("cancelled"@.len() != "expired"@.len());
}

/// `mcp_task.status`. Moves: MCP tasks extension states; moves proposal.
#[derive(Clone, Copy)]
pub enum McpTaskStatus {
    Working,
    InputRequired,
    Completed,
    Failed,
    Cancelled,
}

impl McpTaskStatus {
    pub open spec fn index_spec(self) -> nat {
        match self {
            McpTaskStatus::Working => 0,
            McpTaskStatus::InputRequired => 1,
            McpTaskStatus::Completed => 2,
            McpTaskStatus::Failed => 3,
            McpTaskStatus::Cancelled => 4,
        }
    }

    pub fn index(self) -> (r: usize)
        ensures
            r as nat == self.index_spec(),
    {
        match self {
            McpTaskStatus::Working => 0,
            McpTaskStatus::InputRequired => 1,
            McpTaskStatus::Completed => 2,
            McpTaskStatus::Failed => 3,
            McpTaskStatus::Cancelled => 4,
        }
    }

    pub fn from_index(i: usize) -> (r: Option<Self>)
        ensures
            r matches Some(x) ==> x.index_spec() == i as nat,
            r is None <==> i >= 5,
    {
        if i == 0 {
            Some(McpTaskStatus::Working)
        } else if i == 1 {
            Some(McpTaskStatus::InputRequired)
        } else if i == 2 {
            Some(McpTaskStatus::Completed)
        } else if i == 3 {
            Some(McpTaskStatus::Failed)
        } else if i == 4 {
            Some(McpTaskStatus::Cancelled)
        } else {
            None
        }
    }

    pub open spec fn code_spec(self) -> Seq<char> {
        match self {
            McpTaskStatus::Working => "working"@,
            McpTaskStatus::InputRequired => "input_required"@,
            McpTaskStatus::Completed => "completed"@,
            McpTaskStatus::Failed => "failed"@,
            McpTaskStatus::Cancelled => "cancelled"@,
        }
    }

    pub fn code(self) -> (r: &'static str)
        ensures
            r@ == self.code_spec(),
    {
        match self {
            McpTaskStatus::Working => "working",
            McpTaskStatus::InputRequired => "input_required",
            McpTaskStatus::Completed => "completed",
            McpTaskStatus::Failed => "failed",
            McpTaskStatus::Cancelled => "cancelled",
        }
    }

    pub open spec fn parse_spec(s: Seq<char>) -> Option<Self> {
        if s == "working"@ {
            Some(McpTaskStatus::Working)
        } else if s == "input_required"@ {
            Some(McpTaskStatus::InputRequired)
        } else if s == "completed"@ {
            Some(McpTaskStatus::Completed)
        } else if s == "failed"@ {
            Some(McpTaskStatus::Failed)
        } else if s == "cancelled"@ {
            Some(McpTaskStatus::Cancelled)
        } else {
            None
        }
    }

    pub fn parse(s: &str) -> (r: Option<Self>)
        ensures
            r == Self::parse_spec(s@),
    {
        if str_eq(s, "working") {
            Some(McpTaskStatus::Working)
        } else if str_eq(s, "input_required") {
            Some(McpTaskStatus::InputRequired)
        } else if str_eq(s, "completed") {
            Some(McpTaskStatus::Completed)
        } else if str_eq(s, "failed") {
            Some(McpTaskStatus::Failed)
        } else if str_eq(s, "cancelled") {
            Some(McpTaskStatus::Cancelled)
        } else {
            None
        }
    }
}

/// `code` and `parse` are inverse: parsing a code gives its state back, and a parsed state's
/// code is the parsed text.
pub proof fn theorem_mcp_task_status_codes(x: McpTaskStatus, s: Seq<char>)
    ensures
        McpTaskStatus::parse_spec(x.code_spec()) == Some(x),
        McpTaskStatus::parse_spec(s) matches Some(y) ==> y.code_spec() == s,
{
    reveal_strlit("working");
    reveal_strlit("input_required");
    reveal_strlit("completed");
    reveal_strlit("failed");
    reveal_strlit("cancelled");
    assert("working"@.len() != "input_required"@.len());
    assert("working"@.len() != "completed"@.len());
    assert("working"@.len() != "failed"@.len());
    assert("working"@.len() != "cancelled"@.len());
    assert("input_required"@.len() != "completed"@.len());
    assert("input_required"@.len() != "failed"@.len());
    assert("input_required"@.len() != "cancelled"@.len());
    assert("completed"@.len() != "failed"@.len());
    assert("completed"@[1] != "cancelled"@[1]);
    assert("failed"@.len() != "cancelled"@.len());
}

/// `privacy_request.status`. Moves: proposal.
#[derive(Clone, Copy)]
pub enum PrivacyRequestStatus {
    Received,
    Verified,
    InProgress,
    Completed,
    Refused,
    Withdrawn,
}

impl PrivacyRequestStatus {
    pub open spec fn index_spec(self) -> nat {
        match self {
            PrivacyRequestStatus::Received => 0,
            PrivacyRequestStatus::Verified => 1,
            PrivacyRequestStatus::InProgress => 2,
            PrivacyRequestStatus::Completed => 3,
            PrivacyRequestStatus::Refused => 4,
            PrivacyRequestStatus::Withdrawn => 5,
        }
    }

    pub fn index(self) -> (r: usize)
        ensures
            r as nat == self.index_spec(),
    {
        match self {
            PrivacyRequestStatus::Received => 0,
            PrivacyRequestStatus::Verified => 1,
            PrivacyRequestStatus::InProgress => 2,
            PrivacyRequestStatus::Completed => 3,
            PrivacyRequestStatus::Refused => 4,
            PrivacyRequestStatus::Withdrawn => 5,
        }
    }

    pub fn from_index(i: usize) -> (r: Option<Self>)
        ensures
            r matches Some(x) ==> x.index_spec() == i as nat,
            r is None <==> i >= 6,
    {
        if i == 0 {
            Some(PrivacyRequestStatus::Received)
        } else if i == 1 {
            Some(PrivacyRequestStatus::Verified)
        } else if i == 2 {
            Some(PrivacyRequestStatus::InProgress)
        } else if i == 3 {
            Some(PrivacyRequestStatus::Completed)
        } else if i == 4 {
            Some(PrivacyRequestStatus::Refused)
        } else if i == 5 {
            Some(PrivacyRequestStatus::Withdrawn)
        } else {
            None
        }
    }

    pub open spec fn code_spec(self) -> Seq<char> {
        match self {
            PrivacyRequestStatus::Received => "received"@,
            PrivacyRequestStatus::Verified => "verified"@,
            PrivacyRequestStatus::InProgress => "in_progress"@,
            PrivacyRequestStatus::Completed => "completed"@,
            PrivacyRequestStatus::Refused => "refused"@,
            PrivacyRequestStatus::Withdrawn => "withdrawn"@,
        }
    }

    pub fn code(self) -> (r: &'static str)
        ensures
            r@ == self.code_spec(),
    {
        match self {
            PrivacyRequestStatus::Received => "received",
            PrivacyRequestStatus::Verified => "verified",
            PrivacyRequestStatus::InProgress => "in_progress",
            PrivacyRequestStatus::Completed => "completed",
            PrivacyRequestStatus::Refused => "refused",
            PrivacyRequestStatus::Withdrawn => "withdrawn",
        }
    }

    pub open spec fn parse_spec(s: Seq<char>) -> Option<Self> {
        if s == "received"@ {
            Some(PrivacyRequestStatus::Received)
        } else if s == "verified"@ {
            Some(PrivacyRequestStatus::Verified)
        } else if s == "in_progress"@ {
            Some(PrivacyRequestStatus::InProgress)
        } else if s == "completed"@ {
            Some(PrivacyRequestStatus::Completed)
        } else if s == "refused"@ {
            Some(PrivacyRequestStatus::Refused)
        } else if s == "withdrawn"@ {
            Some(PrivacyRequestStatus::Withdrawn)
        } else {
            None
        }
    }

    pub fn parse(s: &str) -> (r: Option<Self>)
        ensures
            r == Self::parse_spec(s@),
    {
        if str_eq(s, "received") {
            Some(PrivacyRequestStatus::Received)
        } else if str_eq(s, "verified") {
            Some(PrivacyRequestStatus::Verified)
        } else if str_eq(s, "in_progress") {
            Some(PrivacyRequestStatus::InProgress)
        } else if str_eq(s, "completed") {
            Some(PrivacyRequestStatus::Completed)
        } else if str_eq(s, "refused") {
            Some(PrivacyRequestStatus::Refused)
        } else if str_eq(s, "withdrawn") {
            Some(PrivacyRequestStatus::Withdrawn)
        } else {
            None
        }
    }
}

/// `code` and `parse` are inverse: parsing a code gives its state back, and a parsed state's
/// code is the parsed text.
pub proof fn theorem_privacy_request_status_codes(x: PrivacyRequestStatus, s: Seq<char>)
    ensures
        PrivacyRequestStatus::parse_spec(x.code_spec()) == Some(x),
        PrivacyRequestStatus::parse_spec(s) matches Some(y) ==> y.code_spec() == s,
{
    reveal_strlit("received");
    reveal_strlit("verified");
    reveal_strlit("in_progress");
    reveal_strlit("completed");
    reveal_strlit("refused");
    reveal_strlit("withdrawn");
    assert("received"@[0] != "verified"@[0]);
    assert("received"@.len() != "in_progress"@.len());
    assert("received"@.len() != "completed"@.len());
    assert("received"@.len() != "refused"@.len());
    assert("received"@.len() != "withdrawn"@.len());
    assert("verified"@.len() != "in_progress"@.len());
    assert("verified"@.len() != "completed"@.len());
    assert("verified"@.len() != "refused"@.len());
    assert("verified"@.len() != "withdrawn"@.len());
    assert("in_progress"@.len() != "completed"@.len());
    assert("in_progress"@.len() != "refused"@.len());
    assert("in_progress"@.len() != "withdrawn"@.len());
    assert("completed"@.len() != "refused"@.len());
    assert("completed"@[0] != "withdrawn"@[0]);
    assert("refused"@.len() != "withdrawn"@.len());
}

/// `privacy_breach.status`. Moves: proposal.
#[derive(Clone, Copy)]
pub enum PrivacyBreachStatus {
    Detected,
    Assessed,
    Notified,
    Closed,
}

impl PrivacyBreachStatus {
    pub open spec fn index_spec(self) -> nat {
        match self {
            PrivacyBreachStatus::Detected => 0,
            PrivacyBreachStatus::Assessed => 1,
            PrivacyBreachStatus::Notified => 2,
            PrivacyBreachStatus::Closed => 3,
        }
    }

    pub fn index(self) -> (r: usize)
        ensures
            r as nat == self.index_spec(),
    {
        match self {
            PrivacyBreachStatus::Detected => 0,
            PrivacyBreachStatus::Assessed => 1,
            PrivacyBreachStatus::Notified => 2,
            PrivacyBreachStatus::Closed => 3,
        }
    }

    pub fn from_index(i: usize) -> (r: Option<Self>)
        ensures
            r matches Some(x) ==> x.index_spec() == i as nat,
            r is None <==> i >= 4,
    {
        if i == 0 {
            Some(PrivacyBreachStatus::Detected)
        } else if i == 1 {
            Some(PrivacyBreachStatus::Assessed)
        } else if i == 2 {
            Some(PrivacyBreachStatus::Notified)
        } else if i == 3 {
            Some(PrivacyBreachStatus::Closed)
        } else {
            None
        }
    }

    pub open spec fn code_spec(self) -> Seq<char> {
        match self {
            PrivacyBreachStatus::Detected => "detected"@,
            PrivacyBreachStatus::Assessed => "assessed"@,
            PrivacyBreachStatus::Notified => "notified"@,
            PrivacyBreachStatus::Closed => "closed"@,
        }
    }

    pub fn code(self) -> (r: &'static str)
        ensures
            r@ == self.code_spec(),
    {
        match self {
            PrivacyBreachStatus::Detected => "detected",
            PrivacyBreachStatus::Assessed => "assessed",
            PrivacyBreachStatus::Notified => "notified",
            PrivacyBreachStatus::Closed => "closed",
        }
    }

    pub open spec fn parse_spec(s: Seq<char>) -> Option<Self> {
        if s == "detected"@ {
            Some(PrivacyBreachStatus::Detected)
        } else if s == "assessed"@ {
            Some(PrivacyBreachStatus::Assessed)
        } else if s == "notified"@ {
            Some(PrivacyBreachStatus::Notified)
        } else if s == "closed"@ {
            Some(PrivacyBreachStatus::Closed)
        } else {
            None
        }
    }

    pub fn parse(s: &str) -> (r: Option<Self>)
        ensures
            r == Self::parse_spec(s@),
    {
        if str_eq(s, "detected") {
            Some(PrivacyBreachStatus::Detected)
        } else if str_eq(s, "assessed") {
            Some(PrivacyBreachStatus::Assessed)
        } else if str_eq(s, "notified") {
            Some(PrivacyBreachStatus::Notified)
        } else if str_eq(s, "closed") {
            Some(PrivacyBreachStatus::Closed)
        } else {
            None
        }
    }
}

/// `code` and `parse` are inverse: parsing a code gives its state back, and a parsed state's
/// code is the parsed text.
pub proof fn theorem_privacy_breach_status_codes(x: PrivacyBreachStatus, s: Seq<char>)
    ensures
        PrivacyBreachStatus::parse_spec(x.code_spec()) == Some(x),
        PrivacyBreachStatus::parse_spec(s) matches Some(y) ==> y.code_spec() == s,
{
    reveal_strlit("detected");
    reveal_strlit("assessed");
    reveal_strlit("notified");
    reveal_strlit("closed");
    assert("detected"@[0] != "assessed"@[0]);
    assert("detected"@[0] != "notified"@[0]);
    assert("detected"@.len() != "closed"@.len());
    assert("assessed"@[0] != "notified"@[0]);
    assert("assessed"@.len() != "closed"@.len());
    assert("notified"@.len() != "closed"@.len());
}

/// `privacy_request_step.state`. Moves: proposal.
#[derive(Clone, Copy)]
pub enum PrivacyRequestStepState {
    Pending,
    Done,
    Failed,
    NotApplicable,
}

impl PrivacyRequestStepState {
    pub open spec fn index_spec(self) -> nat {
        match self {
            PrivacyRequestStepState::Pending => 0,
            PrivacyRequestStepState::Done => 1,
            PrivacyRequestStepState::Failed => 2,
            PrivacyRequestStepState::NotApplicable => 3,
        }
    }

    pub fn index(self) -> (r: usize)
        ensures
            r as nat == self.index_spec(),
    {
        match self {
            PrivacyRequestStepState::Pending => 0,
            PrivacyRequestStepState::Done => 1,
            PrivacyRequestStepState::Failed => 2,
            PrivacyRequestStepState::NotApplicable => 3,
        }
    }

    pub fn from_index(i: usize) -> (r: Option<Self>)
        ensures
            r matches Some(x) ==> x.index_spec() == i as nat,
            r is None <==> i >= 4,
    {
        if i == 0 {
            Some(PrivacyRequestStepState::Pending)
        } else if i == 1 {
            Some(PrivacyRequestStepState::Done)
        } else if i == 2 {
            Some(PrivacyRequestStepState::Failed)
        } else if i == 3 {
            Some(PrivacyRequestStepState::NotApplicable)
        } else {
            None
        }
    }

    pub open spec fn code_spec(self) -> Seq<char> {
        match self {
            PrivacyRequestStepState::Pending => "pending"@,
            PrivacyRequestStepState::Done => "done"@,
            PrivacyRequestStepState::Failed => "failed"@,
            PrivacyRequestStepState::NotApplicable => "not_applicable"@,
        }
    }

    pub fn code(self) -> (r: &'static str)
        ensures
            r@ == self.code_spec(),
    {
        match self {
            PrivacyRequestStepState::Pending => "pending",
            PrivacyRequestStepState::Done => "done",
            PrivacyRequestStepState::Failed => "failed",
            PrivacyRequestStepState::NotApplicable => "not_applicable",
        }
    }

    pub open spec fn parse_spec(s: Seq<char>) -> Option<Self> {
        if s == "pending"@ {
            Some(PrivacyRequestStepState::Pending)
        } else if s == "done"@ {
            Some(PrivacyRequestStepState::Done)
        } else if s == "failed"@ {
            Some(PrivacyRequestStepState::Failed)
        } else if s == "not_applicable"@ {
            Some(PrivacyRequestStepState::NotApplicable)
        } else {
            None
        }
    }

    pub fn parse(s: &str) -> (r: Option<Self>)
        ensures
            r == Self::parse_spec(s@),
    {
        if str_eq(s, "pending") {
            Some(PrivacyRequestStepState::Pending)
        } else if str_eq(s, "done") {
            Some(PrivacyRequestStepState::Done)
        } else if str_eq(s, "failed") {
            Some(PrivacyRequestStepState::Failed)
        } else if str_eq(s, "not_applicable") {
            Some(PrivacyRequestStepState::NotApplicable)
        } else {
            None
        }
    }
}

/// `code` and `parse` are inverse: parsing a code gives its state back, and a parsed state's
/// code is the parsed text.
pub proof fn theorem_privacy_request_step_state_codes(x: PrivacyRequestStepState, s: Seq<char>)
    ensures
        PrivacyRequestStepState::parse_spec(x.code_spec()) == Some(x),
        PrivacyRequestStepState::parse_spec(s) matches Some(y) ==> y.code_spec() == s,
{
    reveal_strlit("pending");
    reveal_strlit("done");
    reveal_strlit("failed");
    reveal_strlit("not_applicable");
    assert("pending"@.len() != "done"@.len());
    assert("pending"@.len() != "failed"@.len());
    assert("pending"@.len() != "not_applicable"@.len());
    assert("done"@.len() != "failed"@.len());
    assert("done"@.len() != "not_applicable"@.len());
    assert("failed"@.len() != "not_applicable"@.len());
}

/// Every status machine of the schema.
#[derive(Clone, Copy)]
pub enum Lifecycle {
    DirectoryMosque,
    MediaAsset,
    MediaJob,
    DirectoryMosqueMedia,
    ScheduleSlot,
    SeasonProgram,
    StewardshipRequest,
    CommunityReview,
    CommunityEvent,
    PlatformEventDelivery,
    McpInputRequest,
    McpTask,
    PrivacyRequest,
    PrivacyBreach,
    PrivacyRequestStep,
}

impl Lifecycle {
    pub fn all() -> (r: Vec<Lifecycle>)
        ensures
            r@.len() == 15,
    {
        let mut v: Vec<Lifecycle> = Vec::new();
        v.push(Lifecycle::DirectoryMosque);
        v.push(Lifecycle::MediaAsset);
        v.push(Lifecycle::MediaJob);
        v.push(Lifecycle::DirectoryMosqueMedia);
        v.push(Lifecycle::ScheduleSlot);
        v.push(Lifecycle::SeasonProgram);
        v.push(Lifecycle::StewardshipRequest);
        v.push(Lifecycle::CommunityReview);
        v.push(Lifecycle::CommunityEvent);
        v.push(Lifecycle::PlatformEventDelivery);
        v.push(Lifecycle::McpInputRequest);
        v.push(Lifecycle::McpTask);
        v.push(Lifecycle::PrivacyRequest);
        v.push(Lifecycle::PrivacyBreach);
        v.push(Lifecycle::PrivacyRequestStep);
        v
    }

    pub fn code(self) -> &'static str {
        match self {
            Lifecycle::DirectoryMosque => "directory_mosque",
            Lifecycle::MediaAsset => "media_asset",
            Lifecycle::MediaJob => "media_job",
            Lifecycle::DirectoryMosqueMedia => "directory_mosque_media",
            Lifecycle::ScheduleSlot => "schedule_slot",
            Lifecycle::SeasonProgram => "season_program",
            Lifecycle::StewardshipRequest => "stewardship_request",
            Lifecycle::CommunityReview => "community_review",
            Lifecycle::CommunityEvent => "community_event",
            Lifecycle::PlatformEventDelivery => "platform_event_delivery",
            Lifecycle::McpInputRequest => "mcp_input_request",
            Lifecycle::McpTask => "mcp_task",
            Lifecycle::PrivacyRequest => "privacy_request",
            Lifecycle::PrivacyBreach => "privacy_breach",
            Lifecycle::PrivacyRequestStep => "privacy_request_step",
        }
    }

    pub fn table(self) -> &'static str {
        match self {
            Lifecycle::DirectoryMosque => "directory_mosque",
            Lifecycle::MediaAsset => "media_asset",
            Lifecycle::MediaJob => "media_job",
            Lifecycle::DirectoryMosqueMedia => "directory_mosque_media",
            Lifecycle::ScheduleSlot => "schedule_slot",
            Lifecycle::SeasonProgram => "season_program",
            Lifecycle::StewardshipRequest => "stewardship_request",
            Lifecycle::CommunityReview => "community_review",
            Lifecycle::CommunityEvent => "community_event",
            Lifecycle::PlatformEventDelivery => "platform_event_delivery",
            Lifecycle::McpInputRequest => "mcp_input_request",
            Lifecycle::McpTask => "mcp_task",
            Lifecycle::PrivacyRequest => "privacy_request",
            Lifecycle::PrivacyBreach => "privacy_breach",
            Lifecycle::PrivacyRequestStep => "privacy_request_step",
        }
    }

    pub fn column(self) -> &'static str {
        match self {
            Lifecycle::DirectoryMosque => "status",
            Lifecycle::MediaAsset => "state",
            Lifecycle::MediaJob => "status",
            Lifecycle::DirectoryMosqueMedia => "status",
            Lifecycle::ScheduleSlot => "status",
            Lifecycle::SeasonProgram => "status",
            Lifecycle::StewardshipRequest => "status",
            Lifecycle::CommunityReview => "status",
            Lifecycle::CommunityEvent => "status",
            Lifecycle::PlatformEventDelivery => "status",
            Lifecycle::McpInputRequest => "status",
            Lifecycle::McpTask => "status",
            Lifecycle::PrivacyRequest => "status",
            Lifecycle::PrivacyBreach => "status",
            Lifecycle::PrivacyRequestStep => "state",
        }
    }

    /// Where the moves come from: the rewrite spec, or this design's proposal.
    pub fn source(self) -> &'static str {
        match self {
            Lifecycle::DirectoryMosque => "proposal",
            Lifecycle::MediaAsset => "states from spec; moves proposal",
            Lifecycle::MediaJob => "proposal",
            Lifecycle::DirectoryMosqueMedia => "proposal",
            Lifecycle::ScheduleSlot => "spec",
            Lifecycle::SeasonProgram => "confirm from spec; withdraw proposal",
            Lifecycle::StewardshipRequest => "approve from spec; reject and withdraw proposal",
            Lifecycle::CommunityReview => "approve and edit from spec; reject and remove proposal",
            Lifecycle::CommunityEvent => "proposal",
            Lifecycle::PlatformEventDelivery => "spec",
            Lifecycle::McpInputRequest => "MCP elicitation actions; expire proposal",
            Lifecycle::McpTask => "MCP tasks extension states; moves proposal",
            Lifecycle::PrivacyRequest => "proposal",
            Lifecycle::PrivacyBreach => "proposal",
            Lifecycle::PrivacyRequestStep => "proposal",
        }
    }

    /// The code of state `i`, from the enum of this lifecycle.
    pub fn state_code(self, i: usize) -> Option<&'static str> {
        match self {
            Lifecycle::DirectoryMosque => match DirectoryMosqueStatus::from_index(i) {
                Some(x) => Some(x.code()),
                None => None,
            },
            Lifecycle::MediaAsset => match MediaAssetState::from_index(i) {
                Some(x) => Some(x.code()),
                None => None,
            },
            Lifecycle::MediaJob => match MediaJobStatus::from_index(i) {
                Some(x) => Some(x.code()),
                None => None,
            },
            Lifecycle::DirectoryMosqueMedia => match MosqueMediaStatus::from_index(i) {
                Some(x) => Some(x.code()),
                None => None,
            },
            Lifecycle::ScheduleSlot => match ScheduleSlotStatus::from_index(i) {
                Some(x) => Some(x.code()),
                None => None,
            },
            Lifecycle::SeasonProgram => match SeasonProgramStatus::from_index(i) {
                Some(x) => Some(x.code()),
                None => None,
            },
            Lifecycle::StewardshipRequest => match StewardshipRequestStatus::from_index(i) {
                Some(x) => Some(x.code()),
                None => None,
            },
            Lifecycle::CommunityReview => match CommunityReviewStatus::from_index(i) {
                Some(x) => Some(x.code()),
                None => None,
            },
            Lifecycle::CommunityEvent => match CommunityEventStatus::from_index(i) {
                Some(x) => Some(x.code()),
                None => None,
            },
            Lifecycle::PlatformEventDelivery => match EventDeliveryStatus::from_index(i) {
                Some(x) => Some(x.code()),
                None => None,
            },
            Lifecycle::McpInputRequest => match McpInputRequestStatus::from_index(i) {
                Some(x) => Some(x.code()),
                None => None,
            },
            Lifecycle::McpTask => match McpTaskStatus::from_index(i) {
                Some(x) => Some(x.code()),
                None => None,
            },
            Lifecycle::PrivacyRequest => match PrivacyRequestStatus::from_index(i) {
                Some(x) => Some(x.code()),
                None => None,
            },
            Lifecycle::PrivacyBreach => match PrivacyBreachStatus::from_index(i) {
                Some(x) => Some(x.code()),
                None => None,
            },
            Lifecycle::PrivacyRequestStep => match PrivacyRequestStepState::from_index(i) {
                Some(x) => Some(x.code()),
                None => None,
            },
        }
    }

    /// The state index of a code, from the enum of this lifecycle.
    pub fn parse_state(self, s: &str) -> Option<usize> {
        match self {
            Lifecycle::DirectoryMosque => match DirectoryMosqueStatus::parse(s) {
                Some(x) => Some(x.index()),
                None => None,
            },
            Lifecycle::MediaAsset => match MediaAssetState::parse(s) {
                Some(x) => Some(x.index()),
                None => None,
            },
            Lifecycle::MediaJob => match MediaJobStatus::parse(s) {
                Some(x) => Some(x.index()),
                None => None,
            },
            Lifecycle::DirectoryMosqueMedia => match MosqueMediaStatus::parse(s) {
                Some(x) => Some(x.index()),
                None => None,
            },
            Lifecycle::ScheduleSlot => match ScheduleSlotStatus::parse(s) {
                Some(x) => Some(x.index()),
                None => None,
            },
            Lifecycle::SeasonProgram => match SeasonProgramStatus::parse(s) {
                Some(x) => Some(x.index()),
                None => None,
            },
            Lifecycle::StewardshipRequest => match StewardshipRequestStatus::parse(s) {
                Some(x) => Some(x.index()),
                None => None,
            },
            Lifecycle::CommunityReview => match CommunityReviewStatus::parse(s) {
                Some(x) => Some(x.index()),
                None => None,
            },
            Lifecycle::CommunityEvent => match CommunityEventStatus::parse(s) {
                Some(x) => Some(x.index()),
                None => None,
            },
            Lifecycle::PlatformEventDelivery => match EventDeliveryStatus::parse(s) {
                Some(x) => Some(x.index()),
                None => None,
            },
            Lifecycle::McpInputRequest => match McpInputRequestStatus::parse(s) {
                Some(x) => Some(x.index()),
                None => None,
            },
            Lifecycle::McpTask => match McpTaskStatus::parse(s) {
                Some(x) => Some(x.index()),
                None => None,
            },
            Lifecycle::PrivacyRequest => match PrivacyRequestStatus::parse(s) {
                Some(x) => Some(x.index()),
                None => None,
            },
            Lifecycle::PrivacyBreach => match PrivacyBreachStatus::parse(s) {
                Some(x) => Some(x.index()),
                None => None,
            },
            Lifecycle::PrivacyRequestStep => match PrivacyRequestStepState::parse(s) {
                Some(x) => Some(x.index()),
                None => None,
            },
        }
    }

    pub fn event_code(self, e: usize) -> Option<&'static str> {
        match self {
            Lifecycle::DirectoryMosque => {
                if e == 0 {
                    Some("approve")
                } else if e == 1 {
                    Some("reject")
                } else if e == 2 {
                    Some("suppress")
                } else if e == 3 {
                    Some("restore")
                } else if e == 4 {
                    Some("remove")
                } else {
                    None
                }
            },
            Lifecycle::MediaAsset => {
                if e == 0 {
                    Some("start")
                } else if e == 1 {
                    Some("finish")
                } else if e == 2 {
                    Some("fail")
                } else if e == 3 {
                    Some("expire")
                } else {
                    None
                }
            },
            Lifecycle::MediaJob => {
                if e == 0 {
                    Some("lease")
                } else if e == 1 {
                    Some("finish")
                } else if e == 2 {
                    Some("release")
                } else if e == 3 {
                    Some("fail")
                } else {
                    None
                }
            },
            Lifecycle::DirectoryMosqueMedia => {
                if e == 0 {
                    Some("publish")
                } else if e == 1 {
                    Some("remove")
                } else {
                    None
                }
            },
            Lifecycle::ScheduleSlot => {
                if e == 0 {
                    Some("cancel")
                } else {
                    None
                }
            },
            Lifecycle::SeasonProgram => {
                if e == 0 {
                    Some("confirm")
                } else if e == 1 {
                    Some("withdraw")
                } else {
                    None
                }
            },
            Lifecycle::StewardshipRequest => {
                if e == 0 {
                    Some("approve")
                } else if e == 1 {
                    Some("reject")
                } else if e == 2 {
                    Some("withdraw")
                } else {
                    None
                }
            },
            Lifecycle::CommunityReview => {
                if e == 0 {
                    Some("approve")
                } else if e == 1 {
                    Some("reject")
                } else if e == 2 {
                    Some("edit")
                } else if e == 3 {
                    Some("remove")
                } else {
                    None
                }
            },
            Lifecycle::CommunityEvent => {
                if e == 0 {
                    Some("cancel")
                } else if e == 1 {
                    Some("remove")
                } else {
                    None
                }
            },
            Lifecycle::PlatformEventDelivery => {
                if e == 0 {
                    Some("lease")
                } else if e == 1 {
                    Some("deliver")
                } else if e == 2 {
                    Some("retry")
                } else if e == 3 {
                    Some("dead_letter")
                } else if e == 4 {
                    Some("repeat")
                } else {
                    None
                }
            },
            Lifecycle::McpInputRequest => {
                if e == 0 {
                    Some("accept")
                } else if e == 1 {
                    Some("decline")
                } else if e == 2 {
                    Some("cancel")
                } else if e == 3 {
                    Some("expire")
                } else {
                    None
                }
            },
            Lifecycle::McpTask => {
                if e == 0 {
                    Some("need_input")
                } else if e == 1 {
                    Some("resume")
                } else if e == 2 {
                    Some("complete")
                } else if e == 3 {
                    Some("fail")
                } else if e == 4 {
                    Some("cancel")
                } else {
                    None
                }
            },
            Lifecycle::PrivacyRequest => {
                if e == 0 {
                    Some("verify")
                } else if e == 1 {
                    Some("refuse")
                } else if e == 2 {
                    Some("withdraw")
                } else if e == 3 {
                    Some("start")
                } else if e == 4 {
                    Some("complete")
                } else {
                    None
                }
            },
            Lifecycle::PrivacyBreach => {
                if e == 0 {
                    Some("assess")
                } else if e == 1 {
                    Some("notify")
                } else if e == 2 {
                    Some("close")
                } else {
                    None
                }
            },
            Lifecycle::PrivacyRequestStep => {
                if e == 0 {
                    Some("finish")
                } else if e == 1 {
                    Some("fail")
                } else if e == 2 {
                    Some("retry")
                } else if e == 3 {
                    Some("skip")
                } else {
                    None
                }
            },
        }
    }

    pub fn machine(self) -> (m: Machine) {
        match self {
            Lifecycle::DirectoryMosque => {
                let mut moves: Vec<Move> = Vec::new();
                moves.push(Move { from: 0, event: 0, to: 1 });
                moves.push(Move { from: 0, event: 1, to: 2 });
                moves.push(Move { from: 1, event: 2, to: 3 });
                moves.push(Move { from: 3, event: 3, to: 1 });
                moves.push(Move { from: 1, event: 4, to: 4 });
                moves.push(Move { from: 3, event: 4, to: 4 });
                Machine { states: 5, initial: 0, moves }
            },
            Lifecycle::MediaAsset => {
                let mut moves: Vec<Move> = Vec::new();
                moves.push(Move { from: 0, event: 0, to: 1 });
                moves.push(Move { from: 1, event: 1, to: 2 });
                moves.push(Move { from: 1, event: 2, to: 3 });
                moves.push(Move { from: 0, event: 3, to: 3 });
                Machine { states: 4, initial: 0, moves }
            },
            Lifecycle::MediaJob => {
                let mut moves: Vec<Move> = Vec::new();
                moves.push(Move { from: 0, event: 0, to: 1 });
                moves.push(Move { from: 1, event: 1, to: 2 });
                moves.push(Move { from: 1, event: 2, to: 0 });
                moves.push(Move { from: 1, event: 3, to: 3 });
                Machine { states: 4, initial: 0, moves }
            },
            Lifecycle::DirectoryMosqueMedia => {
                let mut moves: Vec<Move> = Vec::new();
                moves.push(Move { from: 0, event: 0, to: 1 });
                moves.push(Move { from: 0, event: 1, to: 2 });
                moves.push(Move { from: 1, event: 1, to: 2 });
                Machine { states: 3, initial: 0, moves }
            },
            Lifecycle::ScheduleSlot => {
                let mut moves: Vec<Move> = Vec::new();
                moves.push(Move { from: 0, event: 0, to: 1 });
                Machine { states: 2, initial: 0, moves }
            },
            Lifecycle::SeasonProgram => {
                let mut moves: Vec<Move> = Vec::new();
                moves.push(Move { from: 0, event: 0, to: 1 });
                moves.push(Move { from: 0, event: 1, to: 2 });
                moves.push(Move { from: 1, event: 1, to: 2 });
                Machine { states: 3, initial: 0, moves }
            },
            Lifecycle::StewardshipRequest => {
                let mut moves: Vec<Move> = Vec::new();
                moves.push(Move { from: 0, event: 0, to: 1 });
                moves.push(Move { from: 0, event: 1, to: 2 });
                moves.push(Move { from: 0, event: 2, to: 3 });
                Machine { states: 4, initial: 0, moves }
            },
            Lifecycle::CommunityReview => {
                let mut moves: Vec<Move> = Vec::new();
                moves.push(Move { from: 0, event: 0, to: 1 });
                moves.push(Move { from: 0, event: 1, to: 2 });
                moves.push(Move { from: 1, event: 2, to: 0 });
                moves.push(Move { from: 1, event: 3, to: 3 });
                moves.push(Move { from: 0, event: 3, to: 3 });
                Machine { states: 4, initial: 0, moves }
            },
            Lifecycle::CommunityEvent => {
                let mut moves: Vec<Move> = Vec::new();
                moves.push(Move { from: 0, event: 0, to: 1 });
                moves.push(Move { from: 0, event: 1, to: 2 });
                moves.push(Move { from: 1, event: 1, to: 2 });
                Machine { states: 3, initial: 0, moves }
            },
            Lifecycle::PlatformEventDelivery => {
                let mut moves: Vec<Move> = Vec::new();
                moves.push(Move { from: 0, event: 0, to: 1 });
                moves.push(Move { from: 1, event: 1, to: 2 });
                moves.push(Move { from: 1, event: 2, to: 0 });
                moves.push(Move { from: 1, event: 3, to: 3 });
                moves.push(Move { from: 3, event: 4, to: 0 });
                Machine { states: 4, initial: 0, moves }
            },
            Lifecycle::McpInputRequest => {
                let mut moves: Vec<Move> = Vec::new();
                moves.push(Move { from: 0, event: 0, to: 1 });
                moves.push(Move { from: 0, event: 1, to: 2 });
                moves.push(Move { from: 0, event: 2, to: 3 });
                moves.push(Move { from: 0, event: 3, to: 4 });
                Machine { states: 5, initial: 0, moves }
            },
            Lifecycle::McpTask => {
                let mut moves: Vec<Move> = Vec::new();
                moves.push(Move { from: 0, event: 0, to: 1 });
                moves.push(Move { from: 1, event: 1, to: 0 });
                moves.push(Move { from: 0, event: 2, to: 2 });
                moves.push(Move { from: 0, event: 3, to: 3 });
                moves.push(Move { from: 0, event: 4, to: 4 });
                moves.push(Move { from: 1, event: 3, to: 3 });
                moves.push(Move { from: 1, event: 4, to: 4 });
                Machine { states: 5, initial: 0, moves }
            },
            Lifecycle::PrivacyRequest => {
                let mut moves: Vec<Move> = Vec::new();
                moves.push(Move { from: 0, event: 0, to: 1 });
                moves.push(Move { from: 0, event: 1, to: 4 });
                moves.push(Move { from: 0, event: 2, to: 5 });
                moves.push(Move { from: 1, event: 3, to: 2 });
                moves.push(Move { from: 1, event: 1, to: 4 });
                moves.push(Move { from: 1, event: 2, to: 5 });
                moves.push(Move { from: 2, event: 4, to: 3 });
                moves.push(Move { from: 2, event: 1, to: 4 });
                Machine { states: 6, initial: 0, moves }
            },
            Lifecycle::PrivacyBreach => {
                let mut moves: Vec<Move> = Vec::new();
                moves.push(Move { from: 0, event: 0, to: 1 });
                moves.push(Move { from: 1, event: 1, to: 2 });
                moves.push(Move { from: 1, event: 2, to: 3 });
                moves.push(Move { from: 2, event: 2, to: 3 });
                Machine { states: 4, initial: 0, moves }
            },
            Lifecycle::PrivacyRequestStep => {
                let mut moves: Vec<Move> = Vec::new();
                moves.push(Move { from: 0, event: 0, to: 1 });
                moves.push(Move { from: 0, event: 1, to: 2 });
                moves.push(Move { from: 2, event: 2, to: 0 });
                moves.push(Move { from: 0, event: 3, to: 3 });
                Machine { states: 4, initial: 0, moves }
            },
        }
    }
}

} // verus!
