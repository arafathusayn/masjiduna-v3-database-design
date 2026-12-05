# Capacity database

`cap-full.db` (15.93 GiB, not tracked: `.gitignore` ignores `*.db`) is the synthetic database of
the capacity run in section 4 of `jamaat-alarms.md`: 330,000 mosques, one year of weekly slots
(17,160,000 slots and revisions, 102,960,000 time rows), 10,000,000 follows and the 599 zones of
tz 2026f. It holds no real data.

It was built on 2026-12-05, when the reminders tables were still the third launch migration, so
its migration ledger lists `0003_jamaat_reminders` as version 3. Today that file is the proposal
`examples/jamaat_reminders.sql`, applied after `examples/later_features.sql`. A database built
now has the same tables and rows, but a different ledger.

To build a fresh one (it refuses a file that already exists; about 15 minutes on Apple silicon):

```text
cargo run --release -p masjiduna_rcdc --bin rcdc -- --capacity adapters/sqlite/migrations verification/capacity/cap-new.db 330000 52 10000000
```
