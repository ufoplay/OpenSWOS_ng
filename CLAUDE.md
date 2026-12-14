# OpenSWOS_ng

A Rust port of [OpenSWOS](https://github.com/benbaker76/OpenSWOS) (C). The plan, its
decisions (D1–D12) and the milestones are in [docs/PLAN.md](docs/PLAN.md). Read it before
starting a task.

## Commands (everything goes through `just`)

- `just check_code`: fmt check, clippy `-D warnings`. Must pass.
- `just test`: all tests.
- `just upstream_fetch`: the upstream checkout at the pinned commit, in `target/cache/upstream/OpenSWOS`.
- `just upstream_status` / `just upstream_check` / `just upstream_sync`.
- `just upstream_mark <globs...> [--area A] [--status S] [--rust PATH]... [--function F]... [--note TEXT]`.

## Rules

- Tools are written in Rust only (`src/tools/`).
- **No `unsafe`**, except in the test-only `src/oracle` crate (FFI to upstream C).
- **No magic numbers.** Every literal other than `0`/`1` is a `const` with a doc comment
  giving its meaning, unit and upstream provenance. Checked during review.
- **Idiomatic port.** Enums with `TryFrom<u8>` instead of ints, exhaustive matches (no
  `_` arm on enums), newtypes. In the game logic (`competition`, `sim`,
  `match_engine`, `world`, `played`, `career`: "core", re-exported by `openswos_core`) and its
  foundations (`rng`, `math`, `game_style`): no globals, no floats, no
  `HashMap`/`HashSet`.
- **Bit-exact with upstream.** Integer widths mirror the C and wrap only where the C wraps.
  RNG call order is preserved. Quirks are kept and commented `Faithful to the original:`.
- **Bugs are fixed by default**, each with a `BugFixes` switch (D13). Those that leave a match
  or a career without an end are always fixed, with no switch, and corrected alike in the
  oracle's copy of the C (`corrections` in `src/oracle/units.toml`).
- **Rules are data (D6).** `core` holds no world ids and no `if original` branches. A rule
  the original hardcodes becomes World 1996-97 package data, or a behaviour component that
  the data selects.
- Game-style differences (Amiga 50 Hz / DOS 70 Hz) go through the `GameStyle` trait (D1).
- Resources round-trip byte-identically.
- Every function has tests. Core functions also get a differential proptest against
  upstream C (the oracle).
- Port one unit at a time; the definition of done is in docs/PLAN.md §10. After porting an
  upstream file, update the ledger:
  `just upstream_mark <file> --status done --rust <our files>`.

## Data

- Files the game loads at runtime (upstream's GPL data, our World 1996-97 package) go in
  `data/`, listed in `data/README.md`. Files only the tests read go in `assets/`, listed
  in `assets/README.md`. Tests read runtime data from `data/`, never from a copy.
- `data/worlds/1996-97/` is written by `just world_extract_9697_data` from the pinned
  upstream checkout: never edit it by hand (a test compares it with a fresh extraction).
- Commit no original game data beyond the small curated test set in `assets/`, and list
  every file there in `assets/README.md` with its provenance. Never in `data/`.
- Never commit World 2026-27 or Europe 1984-85 data, or the RGD recordings. They are
  downloaded into `target/cache/`. Their SHA-256 digests are not their data
  (`assets/WORLD_2026_27/completion.json`).
- Upstream is GPL-3.0-or-later, and so is this repo. Code ported from MIT sources
  (swos-competition-engine, the SWOS 96/97 Mod) keeps its notice.
