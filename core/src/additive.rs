// SPDX-License-Identifier: AGPL-3.0-only
//! Model of the additive-only migration rule, and the migration gate.
//!
//! A schema is a list of tables. A table is a name, an ordered list of columns and a list of
//! rules. A rule is a named CHECK, a unique index or a trigger.
//!
//! A migration may create a table, may add a column that is nullable or has a default, and
//! may add members to a closed value set (`x IN (...)`). Nothing else may change a table:
//! no column or rule of an existing table may be removed, renamed, redefined or added to.
//!
//! The theorems say: after any number of such migrations, every statement that worked against
//! an older schema still works, and every value an old rule accepted is still accepted.
//! `compatible_exec` is the gate. The migration runner calls it with the schema that the engine
//! reports before and after a migration, and applies nothing that the gate refuses.
use vstd::prelude::*;

verus! {

#[derive(Clone, Copy)]
pub struct Column {
    pub name: u64,
    pub ty: u64,
    pub not_null: bool,
    pub has_default: bool,
    pub primary_key: bool,
}

/// A named CHECK, a unique index or a trigger. `def` stands for its exact text. For a closed
/// value set, `def` stands for the text without the members, and `members` lists them.
pub struct Rule {
    pub name: u64,
    pub def: u64,
    pub members: Vec<u64>,
}

pub ghost struct SRule {
    pub name: u64,
    pub def: u64,
    pub members: Seq<u64>,
}

pub open spec fn rule_view(r: Rule) -> SRule {
    SRule { name: r.name, def: r.def, members: r.members@ }
}

/// A table as the engine reports it. Names are numbers that the runner assigns to strings.
/// The runner lists the rules of a table in name order.
pub struct Table {
    pub name: u64,
    pub cols: Vec<Column>,
    pub rules: Vec<Rule>,
    /// The table was declared STRICT.
    pub strict: bool,
}

pub ghost struct STable {
    pub name: u64,
    pub cols: Seq<Column>,
    pub rules: Seq<SRule>,
    pub strict: bool,
}

pub open spec fn table_view(t: Table) -> STable {
    STable { name: t.name, cols: t.cols@, rules: t.rules@.map_values(|r: Rule| rule_view(r)), strict: t.strict }
}

/// The new rule is the old rule, or the same closed set with more members.
pub open spec fn widens(old: SRule, new: SRule) -> bool {
    &&& old.name == new.name
    &&& old.def == new.def
    &&& (old.members.len() == 0) == (new.members.len() == 0)
    &&& forall|k: int| 0 <= k < old.members.len() ==> new.members.contains(#[trigger] old.members[k])
}

/// Every old rule is still there, in the same place, the same or wider. No rule was added.
pub open spec fn rules_kept(old: Seq<SRule>, new: Seq<SRule>) -> bool {
    &&& old.len() == new.len()
    &&& forall|k: int| 0 <= k < old.len() ==> widens(#[trigger] old[k], new[k])
}

/// What a rule accepts. `text_rule` is the unknown meaning of a rule that is not a closed set.
pub open spec fn rule_accepts(text_rule: spec_fn(u64, u64) -> bool, r: SRule, value: u64) -> bool {
    if r.members.len() == 0 {
        text_rule(r.def, value)
    } else {
        r.members.contains(value)
    }
}

/// A value that the old rule accepted is accepted by the new rule, whatever the rules mean.
pub proof fn theorem_wider_rule_accepts_old_values(
    text_rule: spec_fn(u64, u64) -> bool,
    old: SRule,
    new: SRule,
    value: u64,
)
    requires
        widens(old, new),
        rule_accepts(text_rule, old, value),
    ensures
        rule_accepts(text_rule, new, value),
{
    if old.members.len() > 0 {
        let k = choose|k: int| 0 <= k < old.members.len() && old.members[k] == value;
        assert(new.members.contains(old.members[k]));
    }
}

pub open spec fn schema_view(s: Seq<Table>) -> Seq<STable> {
    s.map_values(|t: Table| table_view(t))
}

/// A column that old INSERT statements can ignore.
pub open spec fn addable(c: Column) -> bool {
    !c.primary_key && (!c.not_null || c.has_default)
}

/// `new` is `old` with zero or more addable columns after the old ones.
pub open spec fn extends(old: STable, new: STable) -> bool {
    &&& old.name == new.name
    &&& old.cols.len() <= new.cols.len()
    &&& forall|k: int| 0 <= k < old.cols.len() ==> new.cols[k] == old.cols[k]
    &&& forall|k: int| old.cols.len() <= k < new.cols.len() ==> addable(#[trigger] new.cols[k])
    &&& rules_kept(old.rules, new.rules)
}

pub open spec fn has_extension(t: STable, new: Seq<STable>) -> bool {
    exists|j: int| 0 <= j < new.len() && extends(t, #[trigger] new[j])
}

/// Every old table is still there, with every old column unchanged and in place.
pub open spec fn compatible(old: Seq<STable>, new: Seq<STable>) -> bool {
    forall|i: int| 0 <= i < old.len() ==> has_extension(#[trigger] old[i], new)
}

pub proof fn lemma_extends_reflexive(t: STable)
    ensures
        extends(t, t),
{
}

pub proof fn lemma_extends_transitive(a: STable, b: STable, c: STable)
    requires
        extends(a, b),
        extends(b, c),
    ensures
        extends(a, c),
{
    assert forall|k: int| 0 <= k < a.rules.len() implies widens(#[trigger] a.rules[k], c.rules[k]) by {
        let (x, y, z) = (a.rules[k], b.rules[k], c.rules[k]);
        assert(widens(x, y) && widens(y, z));
        assert forall|m: int| 0 <= m < x.members.len() implies z.members.contains(#[trigger] x.members[m]) by {
            assert(y.members.contains(x.members[m]));
            let j = choose|j: int| 0 <= j < y.members.len() && y.members[j] == x.members[m];
            assert(z.members.contains(y.members[j]));
        }
    }
}

pub proof fn lemma_compatible_reflexive(s: Seq<STable>)
    ensures
        compatible(s, s),
{
    assert forall|i: int| 0 <= i < s.len() implies has_extension(#[trigger] s[i], s) by {
        lemma_extends_reflexive(s[i]);
    }
}

pub proof fn lemma_compatible_transitive(a: Seq<STable>, b: Seq<STable>, c: Seq<STable>)
    requires
        compatible(a, b),
        compatible(b, c),
    ensures
        compatible(a, c),
{
    assert forall|i: int| 0 <= i < a.len() implies has_extension(#[trigger] a[i], c) by {
        let j = choose|j: int| 0 <= j < b.len() && extends(a[i], #[trigger] b[j]);
        assert(has_extension(b[j], c));
        let k = choose|k: int| 0 <= k < c.len() && extends(b[j], #[trigger] c[k]);
        lemma_extends_transitive(a[i], b[j], c[k]);
    }
}

pub enum Migration {
    CreateTable(STable),
    AddColumn(u64, Column),
    /// Add one member to the closed set that is rule number `at` of a table.
    AddMember(u64, int, u64),
}

/// The additive-only rule for one migration.
pub open spec fn permitted(m: Migration) -> bool {
    match m {
        Migration::CreateTable(_) => true,
        Migration::AddColumn(_, c) => addable(c),
        Migration::AddMember(_, _, _) => true,
    }
}

pub open spec fn add_member(t: STable, table: u64, at: int, member: u64) -> STable {
    if t.name == table && 0 <= at < t.rules.len() && t.rules[at].members.len() > 0 {
        let r = t.rules[at];
        STable {
            name: t.name,
            cols: t.cols,
            rules: t.rules.update(at, SRule { name: r.name, def: r.def, members: r.members.push(member) }),
            strict: t.strict,
        }
    } else {
        t
    }
}

pub open spec fn add_column(t: STable, table: u64, c: Column) -> STable {
    if t.name == table {
        STable { name: t.name, cols: t.cols.push(c), rules: t.rules, strict: t.strict }
    } else {
        t
    }
}

pub open spec fn apply(s: Seq<STable>, m: Migration) -> Seq<STable> {
    match m {
        Migration::CreateTable(t) => s.push(t),
        Migration::AddColumn(table, c) => Seq::new(s.len(), |i: int| add_column(s[i], table, c)),
        Migration::AddMember(table, at, member) => Seq::new(s.len(), |i: int| add_member(s[i], table, at, member)),
    }
}

proof fn lemma_widens_reflexive(r: SRule)
    ensures
        widens(r, r),
{
}

proof fn lemma_add_member_extends(t: STable, table: u64, at: int, member: u64)
    ensures
        extends(t, add_member(t, table, at, member)),
{
    let n = add_member(t, table, at, member);
    assert forall|k: int| 0 <= k < t.rules.len() implies widens(#[trigger] t.rules[k], n.rules[k]) by {
        if n.rules[k] != t.rules[k] {
            let old = t.rules[k];
            assert(n.rules[k].members == old.members.push(member));
            assert forall|m: int| 0 <= m < old.members.len() implies n.rules[k].members.contains(#[trigger] old.members[m]) by {
                assert(old.members.push(member)[m] == old.members[m]);
            }
        }
    }
}

pub proof fn lemma_permitted_step_is_compatible(s: Seq<STable>, m: Migration)
    requires
        permitted(m),
    ensures
        compatible(s, apply(s, m)),
{
    let after = apply(s, m);
    assert forall|i: int| 0 <= i < s.len() implies has_extension(#[trigger] s[i], after) by {
        match m {
            Migration::AddMember(table, at, member) => {
                lemma_add_member_extends(s[i], table, at, member);
            },
            _ => {},
        }
        assert(extends(s[i], after[i]));
    }
}

pub open spec fn all_permitted(ms: Seq<Migration>) -> bool {
    forall|k: int| 0 <= k < ms.len() ==> permitted(#[trigger] ms[k])
}

pub open spec fn run(s: Seq<STable>, ms: Seq<Migration>) -> Seq<STable>
    decreases ms.len(),
{
    if ms.len() == 0 {
        s
    } else {
        run(apply(s, ms[0]), ms.subrange(1, ms.len() as int))
    }
}

/// Any number of permitted migrations, in any order, leaves the schema compatible.
pub proof fn theorem_additive_migrations_stay_compatible(s: Seq<STable>, ms: Seq<Migration>)
    requires
        all_permitted(ms),
    ensures
        compatible(s, run(s, ms)),
    decreases ms.len(),
{
    if ms.len() == 0 {
        lemma_compatible_reflexive(s);
    } else {
        let rest = ms.subrange(1, ms.len() as int);
        assert(permitted(ms[0]));
        assert forall|k: int| 0 <= k < rest.len() implies permitted(#[trigger] rest[k]) by {
            assert(rest[k] == ms[k + 1]);
        }
        lemma_permitted_step_is_compatible(s, ms[0]);
        theorem_additive_migrations_stay_compatible(apply(s, ms[0]), rest);
        lemma_compatible_transitive(s, apply(s, ms[0]), run(s, ms));
    }
}

/// An old SELECT names a table, a column position and the column it expects there.
pub open spec fn select_works(s: Seq<STable>, table: u64, pos: int, expect: Column) -> bool {
    exists|i: int|
        0 <= i < s.len() && (#[trigger] s[i]).name == table && 0 <= pos < s[i].cols.len() && s[i].cols[pos]
            == expect
}

/// An old SELECT still finds the same column, with the same type, in the same place.
pub proof fn theorem_old_select_still_works(
    old: Seq<STable>,
    new: Seq<STable>,
    table: u64,
    pos: int,
    expect: Column,
)
    requires
        compatible(old, new),
        select_works(old, table, pos, expect),
    ensures
        select_works(new, table, pos, expect),
{
    let i = choose|i: int|
        0 <= i < old.len() && (#[trigger] old[i]).name == table && 0 <= pos < old[i].cols.len()
            && old[i].cols[pos] == expect;
    assert(has_extension(old[i], new));
    let j = choose|j: int| 0 <= j < new.len() && extends(old[i], #[trigger] new[j]);
    assert(new[j].name == table && new[j].cols[pos] == expect);
}

/// Every column the INSERT must supply is among the first `supplied` columns.
pub open spec fn insert_complete(t: STable, supplied: int) -> bool {
    &&& 0 <= supplied <= t.cols.len()
    &&& forall|k: int| supplied <= k < t.cols.len() ==> addable(#[trigger] t.cols[k])
}

/// An old INSERT names a table and supplies its first `supplied` columns.
pub open spec fn insert_works(s: Seq<STable>, table: u64, supplied: int) -> bool {
    exists|i: int| 0 <= i < s.len() && (#[trigger] s[i]).name == table && insert_complete(s[i], supplied)
}

/// An old INSERT is still complete: every column added since then is nullable or defaulted.
pub proof fn theorem_old_insert_still_works(old: Seq<STable>, new: Seq<STable>, table: u64, supplied: int)
    requires
        compatible(old, new),
        insert_works(old, table, supplied),
    ensures
        insert_works(new, table, supplied),
{
    let i = choose|i: int|
        0 <= i < old.len() && (#[trigger] old[i]).name == table && insert_complete(old[i], supplied);
    assert(has_extension(old[i], new));
    let j = choose|j: int| 0 <= j < new.len() && extends(old[i], #[trigger] new[j]);
    assert forall|k: int| supplied <= k < new[j].cols.len() implies addable(#[trigger] new[j].cols[k]) by {
        if k < old[i].cols.len() {
            assert(new[j].cols[k] == old[i].cols[k]);
        }
    }
    assert(insert_complete(new[j], supplied));
}

// ---------------------------------------------------------------------------------------
// The rule is not vacuous: the forbidden changes are not compatible.
// ---------------------------------------------------------------------------------------
pub open spec fn col(name: u64, not_null: bool, has_default: bool) -> Column {
    Column { name, ty: 1, not_null, has_default, primary_key: false }
}

/// Dropping a column is not compatible.
pub proof fn witness_drop_column_is_refused()
    ensures
        !compatible(
            seq![STable { name: 1, cols: seq![col(1, true, false), col(2, false, false)], rules: Seq::empty(), strict: true }],
            seq![STable { name: 1, cols: seq![col(1, true, false)], rules: Seq::empty(), strict: true }],
        ),
{
    let old = seq![STable { name: 1, cols: seq![col(1, true, false), col(2, false, false)], rules: Seq::empty(), strict: true }];
    let new = seq![STable { name: 1, cols: seq![col(1, true, false)], rules: Seq::empty(), strict: true }];
    assert(!extends(old[0], new[0]));
    assert(!has_extension(old[0], new));
}

/// Dropping a table is not compatible.
pub proof fn witness_drop_table_is_refused()
    ensures
        !compatible(seq![STable { name: 1, cols: seq![col(1, true, false)], rules: Seq::empty(), strict: true }], Seq::<STable>::empty()),
{
    let old = seq![STable { name: 1, cols: seq![col(1, true, false)], rules: Seq::empty(), strict: true }];
    assert(!has_extension(old[0], Seq::<STable>::empty()));
}

/// Renaming a column, or changing its type or nullability, is not compatible.
pub proof fn witness_changed_column_is_refused()
    ensures
        !compatible(
            seq![STable { name: 1, cols: seq![col(1, false, false)], rules: Seq::empty(), strict: true }],
            seq![STable { name: 1, cols: seq![col(1, true, false)], rules: Seq::empty(), strict: true }],
        ),
{
    let old = seq![STable { name: 1, cols: seq![col(1, false, false)], rules: Seq::empty(), strict: true }];
    let new = seq![STable { name: 1, cols: seq![col(1, true, false)], rules: Seq::empty(), strict: true }];
    assert(old[0].cols[0] != new[0].cols[0]);
    assert(!extends(old[0], new[0]));
    assert(!has_extension(old[0], new));
}

/// Adding a NOT NULL column without a default is not compatible.
pub proof fn witness_required_new_column_is_refused()
    ensures
        !compatible(
            seq![STable { name: 1, cols: seq![col(1, true, false)], rules: Seq::empty(), strict: true }],
            seq![STable { name: 1, cols: seq![col(1, true, false), col(2, true, false)], rules: Seq::empty(), strict: true }],
        ),
{
    let old = seq![STable { name: 1, cols: seq![col(1, true, false)], rules: Seq::empty(), strict: true }];
    let new = seq![STable { name: 1, cols: seq![col(1, true, false), col(2, true, false)], rules: Seq::empty(), strict: true }];
    assert(!addable(new[0].cols[1]));
    assert(!extends(old[0], new[0]));
    assert(!has_extension(old[0], new));
}

/// Adding a nullable column is compatible.
pub proof fn witness_nullable_new_column_is_accepted()
    ensures
        compatible(
            seq![STable { name: 1, cols: seq![col(1, true, false)], rules: Seq::empty(), strict: true }],
            seq![STable { name: 1, cols: seq![col(1, true, false), col(2, false, false)], rules: Seq::empty(), strict: true }],
        ),
{
    let old = seq![STable { name: 1, cols: seq![col(1, true, false)], rules: Seq::empty(), strict: true }];
    let new = seq![STable { name: 1, cols: seq![col(1, true, false), col(2, false, false)], rules: Seq::empty(), strict: true }];
    assert(extends(old[0], new[0]));
    assert(has_extension(old[0], new));
}

/// Removing a member from a closed set is not compatible.
pub proof fn witness_narrowed_set_is_refused()
    ensures
        !widens(SRule { name: 1, def: 1, members: seq![10u64, 11u64] }, SRule { name: 1, def: 1, members: seq![10u64] }),
        widens(SRule { name: 1, def: 1, members: seq![10u64] }, SRule { name: 1, def: 1, members: seq![10u64, 11u64] }),
{
    let old = SRule { name: 1, def: 1, members: seq![10u64, 11u64] };
    let new = SRule { name: 1, def: 1, members: seq![10u64] };
    assert(old.members[1] == 11u64);
    assert(!new.members.contains(11u64));
    let wide = SRule { name: 1, def: 1, members: seq![10u64, 11u64] };
    assert(wide.members[0] == 10u64);
}

/// Adding a rule to an existing table, or removing one, is not compatible.
pub proof fn witness_changed_rule_list_is_refused()
    ensures
        !rules_kept(Seq::<SRule>::empty(), seq![SRule { name: 1, def: 1, members: Seq::empty() }]),
        !rules_kept(seq![SRule { name: 1, def: 1, members: Seq::empty() }], Seq::<SRule>::empty()),
        !rules_kept(
            seq![SRule { name: 1, def: 1, members: Seq::empty() }],
            seq![SRule { name: 1, def: 2, members: Seq::empty() }],
        ),
{
    let a = seq![SRule { name: 1, def: 1, members: Seq::empty() }];
    let b = seq![SRule { name: 1, def: 2, members: Seq::empty() }];
    assert(!widens(a[0], b[0]));
}

// ---------------------------------------------------------------------------------------
// The gate.
// ---------------------------------------------------------------------------------------
pub fn contains_exec(v: &Vec<u64>, x: u64) -> (r: bool)
    ensures
        r == v@.contains(x),
{
    let mut i: usize = 0;
    while i < v.len()
        invariant
            i <= v.len(),
            forall|k: int| 0 <= k < i ==> v@[k] != x,
        decreases v.len() - i,
    {
        if v[i] == x {
            return true;
        }
        i += 1;
    }
    false
}

pub fn widens_exec(old: &Rule, new: &Rule) -> (r: bool)
    ensures
        r == widens(rule_view(*old), rule_view(*new)),
{
    if old.name != new.name || old.def != new.def || (old.members.len() == 0) != (new.members.len() == 0) {
        return false;
    }
    let mut k: usize = 0;
    while k < old.members.len()
        invariant
            k <= old.members.len(),
            forall|k2: int| 0 <= k2 < k ==> new.members@.contains(#[trigger] old.members@[k2]),
        decreases old.members.len() - k,
    {
        if !contains_exec(&new.members, old.members[k]) {
            return false;
        }
        k += 1;
    }
    true
}

pub fn rules_kept_exec(old: &Vec<Rule>, new: &Vec<Rule>) -> (r: bool)
    ensures
        r == rules_kept(old@.map_values(|r: Rule| rule_view(r)), new@.map_values(|r: Rule| rule_view(r))),
{
    let ghost so = old@.map_values(|r: Rule| rule_view(r));
    let ghost sn = new@.map_values(|r: Rule| rule_view(r));
    if old.len() != new.len() {
        return false;
    }
    let mut k: usize = 0;
    while k < old.len()
        invariant
            old.len() == new.len(),
            k <= old.len(),
            so == old@.map_values(|r: Rule| rule_view(r)),
            sn == new@.map_values(|r: Rule| rule_view(r)),
            forall|k2: int| 0 <= k2 < k ==> widens(#[trigger] so[k2], sn[k2]),
        decreases old.len() - k,
    {
        if !widens_exec(&old[k], &new[k]) {
            assert(!widens(so[k as int], sn[k as int]));
            return false;
        }
        assert(widens(so[k as int], sn[k as int]));
        k += 1;
    }
    true
}

pub fn column_same(a: &Column, b: &Column) -> (r: bool)
    ensures
        r == (*a == *b),
{
    a.name == b.name && a.ty == b.ty && a.not_null == b.not_null && a.has_default == b.has_default
        && a.primary_key == b.primary_key
}

pub fn addable_exec(c: &Column) -> (r: bool)
    ensures
        r == addable(*c),
{
    !c.primary_key && (!c.not_null || c.has_default)
}

pub fn extends_exec(old: &Table, new: &Table) -> (r: bool)
    ensures
        r == extends(table_view(*old), table_view(*new)),
{
    if old.name != new.name || old.cols.len() > new.cols.len() {
        return false;
    }
    let mut k: usize = 0;
    while k < old.cols.len()
        invariant
            old.cols.len() <= new.cols.len(),
            k <= old.cols.len(),
            forall|k2: int| 0 <= k2 < k ==> new.cols@[k2] == old.cols@[k2],
        decreases old.cols.len() - k,
    {
        if !column_same(&old.cols[k], &new.cols[k]) {
            return false;
        }
        k += 1;
    }
    while k < new.cols.len()
        invariant
            old.cols.len() <= k <= new.cols.len(),
            forall|k2: int| 0 <= k2 < old.cols.len() ==> new.cols@[k2] == old.cols@[k2],
            forall|k2: int| old.cols.len() <= k2 < k ==> addable(#[trigger] new.cols@[k2]),
        decreases new.cols.len() - k,
    {
        if !addable_exec(&new.cols[k]) {
            return false;
        }
        k += 1;
    }
    rules_kept_exec(&old.rules, &new.rules)
}

pub fn has_extension_exec(t: &Table, new: &Vec<Table>) -> (r: bool)
    ensures
        r == has_extension(table_view(*t), schema_view(new@)),
{
    let ghost st = table_view(*t);
    let ghost sn = schema_view(new@);
    let mut j: usize = 0;
    while j < new.len()
        invariant
            j <= new.len(),
            st == table_view(*t),
            sn == schema_view(new@),
            forall|j2: int| 0 <= j2 < j ==> !extends(st, #[trigger] sn[j2]),
        decreases new.len() - j,
    {
        if extends_exec(t, &new[j]) {
            assert(extends(st, sn[j as int]));
            return true;
        }
        assert(!extends(st, sn[j as int]));
        j += 1;
    }
    false
}

/// The migration gate: true exactly when the new schema is compatible with the old one.
pub fn compatible_exec(old: &Vec<Table>, new: &Vec<Table>) -> (r: bool)
    ensures
        r == compatible(schema_view(old@), schema_view(new@)),
{
    let ghost so = schema_view(old@);
    let ghost sn = schema_view(new@);
    let mut i: usize = 0;
    while i < old.len()
        invariant
            i <= old.len(),
            so == schema_view(old@),
            sn == schema_view(new@),
            forall|i2: int| 0 <= i2 < i ==> has_extension(#[trigger] so[i2], sn),
        decreases old.len() - i,
    {
        if !has_extension_exec(&old[i], new) {
            assert(!has_extension(so[i as int], sn));
            return false;
        }
        assert(has_extension(so[i as int], sn));
        i += 1;
    }
    true
}

// ---------------------------------------------------------------------------------------
// Every table of the schema is STRICT. The gate requires it of the schema after a migration.
// ---------------------------------------------------------------------------------------
pub open spec fn all_strict(s: Seq<STable>) -> bool {
    forall|i: int| 0 <= i < s.len() ==> (#[trigger] s[i]).strict
}

pub fn all_strict_exec(s: &Vec<Table>) -> (r: bool)
    ensures
        r == all_strict(schema_view(s@)),
{
    let ghost ss = schema_view(s@);
    let mut i: usize = 0;
    while i < s.len()
        invariant
            i <= s.len(),
            ss == schema_view(s@),
            forall|i2: int| 0 <= i2 < i ==> (#[trigger] ss[i2]).strict,
        decreases s.len() - i,
    {
        if !s[i].strict {
            assert(!ss[i as int].strict);
            return false;
        }
        i += 1;
    }
    true
}

/// The whole gate: every old table is extended, and every table is STRICT.
pub open spec fn admitted(old: Seq<STable>, new: Seq<STable>) -> bool {
    compatible(old, new) && all_strict(new)
}

pub fn admitted_exec(old: &Vec<Table>, new: &Vec<Table>) -> (r: bool)
    ensures
        r == admitted(schema_view(old@), schema_view(new@)),
{
    compatible_exec(old, new) && all_strict_exec(new)
}

/// A table that is not STRICT is refused, even when nothing old changed.
pub proof fn witness_non_strict_table_is_refused()
    ensures
        !admitted(
            Seq::<STable>::empty(),
            seq![STable { name: 1, cols: seq![col(1, true, false)], rules: Seq::empty(), strict: false }],
        ),
{
    let new = seq![STable { name: 1, cols: seq![col(1, true, false)], rules: Seq::empty(), strict: false }];
    assert(!new[0].strict);
}

} // verus!
