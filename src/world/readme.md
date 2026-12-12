# openswos_world

`World::from_package` turns a world package (`openswos_world_package_resource`) into a
typed, valid world: its identity, its countries, its competitions with the tables that tie
them together, and the rules it reads so far. The rules upstream hardcodes join it as their
files come (docs/WORLD_INVENTORY.md §4; M4 #5c, M5, M7). Its leagues are corrected as
`rules/corrections.json` says (docs/PLAN.md D13); `World::with_fixes` loads it with the
original's when asked (without `BugFixes::LEAGUES`).

| part | from | what it is |
|---|---|---|
| `Countries` | `countries.json` | each country by number (its team file's) and `CN_*` name, with its roster's file; the list in its order |
| `League`, `Cup`, `Tournament`, `Playoff` | `leagues.json`, `cups.json`, `tournaments.json`, `playoffs.json` | the record as read, its links resolved (a league's play-off links, a draw's seeded teams as `TeamId`s), its names resolved to their bytes (`rules/strings.json`) |
| `QualifyingGroup` | `qualifying.json` | its competitions and markers, its countries up to the end byte |
| `LeagueBlock` | `league_blocks.json` | its leagues, play-offs and next block |
| `CareerContest` | `career.json` | the career index's competitions, and their copies' names |
| `CountryTable` | `country_competitions.json` | a slot of upstream's `_competitionsTable`: a country's own leagues and cups, or a region's qualifying group |
| `SeedBucket` | `seed_buckets.json` | the UEFA Cup berths, by country |
| `first_year`, `continent`, `adjective` | `rules/calendar.json`, `rules/country_details.json` | the year the first season starts; each country's continent and adjective |
| `TeamNumbering` | `rules/team_files.json` | each team file's first global team number (a club's global number: its file's base plus its place), the second team files, whether squad numbers are kept |
| `SeasonEnd` | `rules/season.json` | the season end's countries, in its order; a club coach's own country first |
| `Texts` | `rules/strings.json` | the texts the records' names name (a name is its symbol's text, or itself, a byte a character), the names a league's, a cup's and a tournament's resets write first, the default division names and the cup's and tournament's names |
| `is_national_teams`, `is_continental`, `name_prefix` | `rules/competition_classes.json` | the national teams' competitions and the continental suspensions' contests, each played from its record or from the career's copy (`Source`); the adjective a competition's name takes (its record's country's, none for a national teams' one) |
| `own_draw` | `rules/draws.json` | the tournaments whose stages are drawn by their own tables (upstream picks the World Cup and the European Championships by id): each stage's draw (`OwnDraw`: places kept, an order, or the order the best placed's groups set) and how its stages of groups rank |
| `league_split` | `rules/league_splits.json` | a division's split by its country, division and clubs (`competition::league::split::Split`: its matches, groups, places, members, host matrices and weeks within its clubs and days, at most 32 clubs and 48 days, 255 matches a day, 4 groups a stage, a stage table within the bank's 4, head-to-head points in 8 clubs at most; of two the last, as upstream's `LeagueSplit_Init`); none without the file |
| `league_playoffs` | `rules/league_playoffs.json` | each league's play-off rules by country (`competition::league_playoffs::PlayoffRules`: its counts checked against its divisions and play-offs, its rules the rules library's `League` as upstream's `league_playoffs.c` `league_of` makes them; of two of a country the last, as `playoffs_of`); none without the file |
| `uefa_seeds` | `rules/uefa_seeds.json` | the UEFA coefficients' seeds (`competition::uefa_coef::UefaSeeds`: each association a country of the world once, at most the ranking's 64; each club of a team file of the world; the cup-only association a country of the world); none without the file |
| `national_cups` | `rules/national_cups.json` | each world cup's draw (`competition::national_cups::NationalCup`: its record one of the world's cups, its slot 1 or 2, round 1's places its clubs after round 1, a flip mask a later round); none without the file |
| `league_phases` | `rules/league_phases.json` | the contests played as league phases, each its format (`competition::league_phase::PhaseContests`: 4 or 6 pots; of two of an id the first, as upstream's `ours_id`); none without the file |
| `league_groups`, `team_pool` | `rules/league_groups.json`, `rules/team_pools.json` | a country's league with parallel groups (its levels within the rules library's 8, 1 to 9 groups a level) and its off-file pool (its roster one of the package's), each the first of its country's as upstream's lookups; none without the files |
| `Schedules` | `rules/fixtures.json` | the round robins (`competition::schedule`): each size's pairs in playing order and whether it plays real rounds, and the competitions that play their own (`Schedules::of`: a competition's own, else its size's); whether tournament groups may be odd-sized |

References become typed handles (`LeagueRef`, `CupRef`, `CompetitionRef`, `GroupRef`,
`BlockRef`…) into the world that made them; `World::competition` finds a competition by its
id. The records' numbers are kept as read: what they mean is the competition engine's (M5).

**What is checked.** The package is checked whole, and every problem is reported
(`Invalid`), each naming its file and field:

```text
competitions/leagues.json: leagues[1] (_englishLeague).playoff_links[1]: no play-off or league block is called _nowhere
competitions/cups.json: competitions[1] (_cupWinnersCup).team_seed_list[0].country: CN_MARS is not a country of the world
```

- upstream's ten competition files, each at its path with its `type`; no other file in
  `competitions/`. Packages are self-contained (docs/PLAN.md §5.2): World 2026-27's
  download holds only `leagues.json`, and is a world once completed (M4 #5);
- one definition per id, across the six files that define them (upstream's registry, which
  must close: a dangling reference is an error);
- every reference names a record of the kind its place calls for: a league's links a
  play-off or a block, a country table's leagues a league and its cups a cup, a block's
  play-offs a play-off…;
- every country named (seeds by `CN_*` name or number, qualifying groups, berths, a World
  2026-27 league's new country, a country's own table) is one of the world's; a region's
  table slot need not be;
- each record of a type its file holds: `cups.json` holds leagues and cups (its
  qualifying groups, friendlies and tours play as leagues), the play-offs are cups;
- a country listed again must be listed the same, and a table slot listed once.
  Faithful to the original: upstream's list starts with BRAZIL, which it lists again in
  its place;
- the rules files `calendar.json`, `country_details.json`, `team_files.json`, `season.json`,
  `fixtures.json`, `strings.json`, `competition_classes.json` and `draws.json`, each required (no world's
  behaviour is a default): every country with one entry of details and no other number;
  every name, string and adjective a byte a character (Latin-1, no NUL); each class's id a
  competition's or a career copy's; each own draw's ids tournaments, each once, a stage at
  least, every place within the order's 64, a pattern's groups within a byte, each ordering
  every best placed; 256 bases never going down; a second file a country's, numbered as
  no country is; the season end's countries the world's, each once; each round robin every
  pair of its two or more clubs once, real rounds where it says so, a size once; a
  competition's own round robin of the size its record states (a league's divisions, a
  tournament's groups; a cup played as a league draws its groups, a knockout plays none),
  each competition once.

Not checked yet: whether every division has the round robin it plays (World 2026-27's
30-club divisions have none: their split's own days play every day, M5 #9b2b). Which team file a competition plays with (`team_number`): the European
pool's first season joins `rules/europe.json` (M4 #5c), and the custom teams are the
player's.

## The game data (`data`)

`GameData::new(world, teams, pool, tactics)`: the world with its rosters (the package's
`teams/*.json`), the transfer pool and the built-in tactics. A session's table of them
(`PresetTactics::session_table`) keeps the players of four formations on their own sides in
every style (`BugFixes::FORMATIONS`, docs/PLAN.md D13), or takes the release's own.

- `Rosters`: every team typed, with the ids its JSON states, found by identity
  (`TeamId`: upstream `TeamDb_Team`) or by id (`TeamDb_ByUuid`). A team whose stated checksum
  is not its players' is not canonical (upstream src/team_db.c): it plays, but is not
  offered as what its id stands for.
- `PresetTactics`: the twelve presets as OpenSWOS plays them (each required), and the
  other releases given.

Checked: every team converts; no identity and no id (team or player) is held twice; every
country's roster is in the package and holds only the country's teams (rosters no country
names, such as World 2026-27's pools and guests, are allowed); every team a draw of a
competition the world plays starts from and every pool player's team is in the rosters, and
the player in its squad; every preset has its shipped tactics.

`World::is_played`: a competition the career index, a country table or a qualifying group
names, or that a league it plays leads to (a play-off, a block's leagues and play-offs). A
record nothing names is never drawn: World 2026-27 keeps 96/97's European cups, which its
league phases replace, because upstream's world modules copy them as templates.

## Sources

Upstream OpenSWOS: `src/save_format_json.c` (`DataJson_InstallCompetitionGraph`, the
registry, `dj_selftest_graph`), `src/team_db.c` (the team database, canonical teams),
`docs/DATA_INTERNAL_JSON.md`, `docs/TEAM_IDS.md`.

## Tests

A small world (`src/fixture.rs`, the `testing` feature) builds, and each check reports what is
wrong where, all at once; its game data, with teams and pool from `assets/` and the game's
tactics (`data/tactics/`).
