# Runtime data

The files the game loads, committed. Files only the tests read are in `assets/` (see
`assets/README.md`).

```
data/
├── worlds/
│   └── 1996-97/            World 1996-97's package, without rosters (docs/PLAN.md §5.2)
│       ├── competitions/   its competitions, countries and tables
│       └── rules/          its rules (docs/WORLD_INVENTORY.md §4): the career params,
│                           the calendar, the countries' continents, the team numbering,
│                           the season end's countries, the fixture behaviours, a
│                           national coach's seasons, the leagues' corrections
└── tactics/                the built-in tactics, every release (SWOS 2020's improved set
                            written by `just tactics_extract_expert`)
```

`data/worlds/1996-97/` is written by `just world_extract_9697_data` (`world_extract
extract-9697`) from the pinned upstream checkout: never edit it by hand. A test checks it
against a fresh extraction, file for file.

The tactics serve every world, as upstream loads them (from its `data_json/` folder, not
from a world package). The career params are a world's own (docs/WORLD_INVENTORY.md §3.3):
World 1996-97 carries upstream's file, and the completed worlds carry the same file, as
upstream plays them with it.

## What may be committed

- Only files the game loads, under a license that lets us ship them: upstream OpenSWOS's
  GPL data, and our own (e.g. World 1996-97's `rules/`, M4 #4–#5).
- Never original game data. World 1996-97's rosters come from your own copy of the game:
  `world_extract` assembles the full package in `target/cache/worlds/1996-97/` (M4 #5).
- Never the downloaded worlds' data (World 2026-27, Europe 1984-85): it is downloaded into
  `target/cache/`.

Tests read these files where they are (`openswos_test_utils::data_path` and its helpers),
never a copy in `assets/`.

## Provenance

Every committed file is listed here: where it comes from and under which license.

| File | Source | License / notes |
|---|---|---|
| `worlds/1996-97/competitions/*.json` (10 files: all but `national_teams.json`) | Upstream OpenSWOS `bin/data_json/competitions/` at commit `df643c28354d454cfe2788613b38b7b142282d1a` (`just upstream_fetch`; the same since the baseline `ec2ed2be`), unchanged | GPL-3.0-or-later (upstream's data) |
| `tactics/*.json` (20 files: all but `*_expert.json`) | Upstream OpenSWOS `bin/data_json/tactics/` at the same commit, unchanged: the 12 built-in tactics, and the Amiga original's and DOS release's 4-4-2, 4-3-3, 3-4-3 and Sweep | GPL-3.0-or-later (upstream's data) |
| `tactics/*_expert.json` (12 files) | Written by `world_extract extract-expert-tactics` (`just tactics_extract_expert`) from upstream OpenSWOS `src/tactics_expert.c`'s `k_expert` at the pinned commit: SWOS 2020's improved CPU tactics (its released `src/tactics.h`, the "mozq v3" set), the first 370 bytes of each, as upstream compiles them. A test checks them against a fresh extraction | GPL-3.0-or-later (derived from upstream's source) |
| `worlds/1996-97/rules/career_params.json` | Upstream OpenSWOS `bin/data_json/career_params.json` at the same commit, unchanged | GPL-3.0-or-later (upstream's data) |
| `worlds/1996-97/rules/country_details.json`, `team_files.json`, `season.json` | Written by `world_extract extract-9697` from upstream's tables at the same commit, as compiled (read through the oracle): `_countriesTable` (src/strings_data.c), `_teamsCountryNumbers` (src/swos_amiga_data_imports.c), `_careerCompetitionIdRemapTable` (src/competition_data.c); the Copa Libertadores' qualification (`end.copa`: its record by `COMPID_copaLibertadores`, src/career_copa.c's `s_copaEligibleMaster` and expected count, cited in `src/tools/world_extract/src/texts.rs`); the season update's European cups, their seed groups (`_euroCupQualGroupSeedLists_4_6_11`, `_euroCupQualGroupSeedListsReduced_4_6_11`, `_euroCupQualGroupSeedBuckets_15_18_22`, src/swos_amiga_ptr_imports.c) and a national coach's finals' qualifiers (career_eurocups.c's copies, cited in `src/tools/world_extract/src/season.rs`) | GPL-3.0-or-later (derived from upstream's source) |
| `worlds/1996-97/rules/strings.json`, `competition_classes.json` | Written by `world_extract extract-9697` from upstream's tables at the same commit, as compiled (read through the oracle): `_stringSymbols` (src/string_symbols.c, over src/strings_data.c's strings), `_aDiyLeague`, `_aDiyCup`, `_aDiyTournament`, `_aCup_0`, `_aLeague_1` (src/swos_amiga_strings.c), `_divisionStringTable`, `_cupRoundStringTable`, `_nationalTeamCompetitionsAndQualifications1`, `_europeanCupsandNationalTeamCompetitionsAndQualifications` (src/swos_amiga_ptr_imports.c), `_careerContests` (src/competition_data.c); the Copa by `continental_record`'s id (diy_competition.c), the English league's play-offs and cups' second records by the ids career_season.c and career_status.c name; the tournaments the game's loader appends to the career index (`appended_contests`, save_format_json.c's dynamic tournaments: the Copa) (cited in `src/tools/world_extract/src/texts.rs`) | GPL-3.0-or-later (derived from upstream's source) |
| `worlds/1996-97/rules/draws.json` | Written by `world_extract extract-9697`: upstream's own draws (src/diy_competition.c `buildCompSpecificTeamList`, `buildCompSpecificTeamShuffle`), each stage's from its compiled tables (src/swos_data_bulk_imports.c, through the oracle), the ids, counts and rankings its code keeps cited in `src/tools/world_extract/src/draws.rs`, each the package's tournaments of the ids | GPL-3.0-or-later (derived from upstream's source) |
| `worlds/1996-97/competitions/national_teams.json`, `rules/national_seasons.json` | Written by `world_extract extract-9697` from upstream's tables at the same commit, as compiled (read through the oracle): the original's national teams (`_nationalTeams`, its 144 records, and `_nationalityOrdinalsArray`, src/swos_data_bulk_imports.c; `_numNationalTeams`, `_nat_teams_rand_limit1`, `_natTeamsRandLimit2`, src/swos_amiga_data_imports.c), the seasons national teams hire in (`_nationalSelectorSeasonMaskA`, `…B`), the regions' competitions' lists (`_cupPick…`), the qualifying groups (`_worldCupQualifyingGroupsTable`, `_ecQualifyingGroupsTable`) and the cycles' qualifying teams (`_seasonCycleNationalFlagsA`, `…B`, src/competition_data.c), the regions' season kinds (`_careerTeamFlagsByRegionTable`, src/swos_amiga_ptr_imports.c); which region each list and qualification is, and the friendlies' copies, as career_season.c reads them (cited in `src/tools/world_extract/src/national.rs`) | GPL-3.0-or-later (derived from upstream's source) |
| `worlds/1996-97/rules/europe.json` | Written by `world_extract extract-9697`: the European cups' first season's clubs' files, each cup's, in a new career's loading order (src/career_init.c `InitCareer`, src/career_teams.c `LoadSomeEuroCup`'s file names), cited in `src/tools/world_extract/src/extract.rs`; the files themselves are your copy of the game's, which only the assembled package holds | GPL-3.0-or-later (derived from upstream's source) |
| `worlds/1996-97/rules/calendar.json` | Written by `world_extract extract-9697`: a fact upstream keeps in code (src/world.c `kFirstYear`), cited in `src/tools/world_extract/src/extract.rs` | GPL-3.0-or-later (derived from upstream's source) |
| `worlds/1996-97/rules/corrections.json` | Written by `world_extract extract-9697`: the corrections of three leagues upstream keeps in code (src/teamdb.c `TeamDb_ApplyLeagueTweaks`, SWOS 2020's rules), cited in `src/tools/world_extract/src/extract.rs` | GPL-3.0-or-later (derived from upstream's source) |
| `worlds/1996-97/rules/fixtures.json` | Written by `world_extract extract-9697` from upstream's tables at the same commit, as compiled (read through the oracle): the round robins of 2 to 24 clubs (src/fixture_data.c through `_fixtureSchedulePtrTable`, `FixtureRounds_Real`), the European Championships' (`_euroChampFixtureData`, src/swos_data_bulk_imports.c); odd-sized tournament groups refused (diy_competition.c, cited in `src/tools/world_extract/src/extract.rs`) | GPL-3.0-or-later (derived from upstream's source) |
