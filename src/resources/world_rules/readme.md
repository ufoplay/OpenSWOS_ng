# openswos_world_rules_resource

Reader and writer for a world package's `rules/` files: what upstream OpenSWOS hardcodes or
bakes into C, made data (docs/PLAN.md §5.2, D6). The files are this port's own. The full set
is listed in docs/WORLD_INVENTORY.md §4; each joins this crate with the port that reads it.

`openswos_world_package_resource` reads them into `Rules`, and `openswos_core::World` checks
them. World 1996-97's are committed in `data/worlds/1996-97/rules/`, written by
`world_extract extract-9697` from upstream's compiled tables (docs/PLAN.md M4 #5c).

## Layout

Every file is laid out as upstream lays out its JSON (Python's `json.dump(indent=2)`): two
spaces, characters beyond ASCII escaped, a trailing newline. Codes upstream keeps as bytes are
written as numbers. A behaviour component (docs/WORLD_INVENTORY.md §5) is written by name. A
file reads with its keys in any order and its text laid out in any way. It writes back in this
one layout, so a file this crate wrote writes back byte for byte. A key a file does not have is
an error.

## The files

| file | holds | absent |
|---|---|---|
| `calendar.json` | `first_year`: the year the first season starts (upstream src/world.c `kFirstYear`) | not a world |
| `country_details.json` | `countries[]`: each country's `number`, `continent` (code: 0 Europe, 1 North America, 2 South America, 3 Asia, 4 Oceania, 5 Africa) and `adjective` (a club competition's name starts with it; upstream `_countriesTable`) | not a world |
| `team_files.json` | `bases[256]`: each team file's first global team number (upstream `_teamsCountryNumbers`); `second_files[]`: `{country, file}` for a country over two team files (upstream `World_SecondFile`); `squad_numbers`: whether players keep their own shirt numbers (`World_SquadNumbers`) | not a world |
| `season.json` | `end.countries[]`: the season end's countries, in its order (upstream `_careerCompetitionIdRemapTable`, `World_SeasonCountries`); `end.own_country_first`: a club coach's own country first (career_season.c); `end.copa` (optional): the Copa Libertadores' qualification, its competition, its countries and its entrants (src/career_copa.c) | not a world |
| `strings.json` | `symbols`: each compiled string's text by its symbol's name (upstream `_stringSymbols`); a name of the world is its symbol's text, or itself (`dj_intern_names`); `league_reset_name`, `cup_reset_name`, `tournament_reset_name`: the names a league's, a cup's and a tournament's resets write first (`_aDiyLeague`, `_aDiyCup`, `_aDiyTournament`); `division_names[]`: each division's name for a league whose record names none (`_divisionStringTable`); `cup_name`, `tournament_name`: a cup's and a tournament's when its record names none (`_aCup_0`, `_aLeague_1`); `cup_round_names[]`: a cup's rounds' names, by index (`_cupRoundStringTable`) | not a world |
| `competition_classes.json` | `national_teams[]`: the competitions whose names take no country (`_nationalTeamCompetitionsAndQualifications1`); `continental[]`: the contests of the continental suspensions' track (`continental_record`); each a competition's id or the name of the copy a career plays it in (`career.json`); `promotion_play_offs[]` (optional): the leagues whose divisions play their promotion play-offs at the season's end (`processDiyLeagueQualificationEntry`'s English league); `advanced_from[]` (optional): each cup advanced from another record in its stead (`Career_AutoAdvanceCupCompetitionFromRecord`'s English cups); `appended_contests[]` (optional): the tournaments the game's loader appends to the career index, each in a copy `<id>Copy` (`DataJson_InstallCompetitionGraph`'s dynamic ones: the Copa) | not a world |
| `draws.json` | `own_draws[]`: `{competitions, ranking, stages}`, the tournaments whose stages upstream draws by its own tables, picked by competition id (diy_competition.c `buildCompSpecificTeamList`, `buildCompSpecificTeamShuffle`): how their stages of groups rank (`by_place`, the engine's; `by_group`, `DIY_AdjustWorldCupBracketScores`) and each stage's draw (`{"keep": n}`, the first places in order; `{"order": [...]}`, each place the team of a place before; `{"best_placed": {first, patterns, places}}`, the order the groups of the best placed set: `_diyGroupPatternLookup`, `_diyLeagueTeamShuffleMap`), a stage past the list drawn as its last | not a world |
| `league_splits.json` | `splits[]`: each split division (upstream src/league_split.c; the SWOS 96/97 Mod's tools/split.py, MIT) by `country`, `division` and `clubs`: its `cycles` (the meetings before the split, one more with a split), `days_before` the split, each day after it (`days[]`: its matches `{home, away, matrix}`, `matrix` the host from the stage's matrix), the days' `weeks`, its `stages[]` (each from its `first_day`: its `groups[]` `{first, size, points}` (`kept`, `half_up`, `half_down`, `from_zero`, `head_to_head_half`), `reset`, `keep`, `rows` (a fixture list's), `wins` (the wins tie-break), its `hosts` matrix by slot, its `places` (a permutation of the frozen table), its `members` (groups by membership: zones), the `stage_title` play-off its end builds, the stage `table` it keeps, `annual`). `league_splits::table` reads and writes the Mod's tables (`SP_TAB` entries, upstream's `kWorld2627Splits`) byte for byte, as upstream's scripts/world_split.py lays them out (MIT: `LICENSE-MIT` beside it) | no split |
| `league_playoffs.json` | `leagues[]`: each league's play-off and play-out rules (upstream include/league_playoffs.h `LeaguePlayoffs`, from the SWOS 96/97 Mod's pack.json, MIT): its `country`, `divisions`, each division's `promoted` and `relegated` by place, its `fixed_tiers` (the Italian rules: `upper`, `lower_first`, `lower_groups`), its knockouts' compiled `spec` (bytes, the closing 0 included), its `second_teams` (`ordinal`, `first`) and their `second_top`, `second_play_offs`, `second_leave_lowest`; each play-off's texts (`play_offs[]`: `name`, `short`, `then`, the 12 `rounds`' names, its `record` line), the `combined` stage titles (32 lines), the SEASON WINNERS page's `winners[]` (`division`, `title`, `source`), its `promedio` history at a new career (`ordinal`, `points`, `matches`, two seasons ago first). Optional: none, the original's play-offs (M5 #9b5a) |
| `league_groups.json` | `leagues[]`: each league with parallel groups (upstream include/league_groups.h `LeagueGroups`): its `country`, its `levels[]` top-down (`first` division, each group's clubs in `sizes`, `name`), its `clubs[]` that can play at a level of groups (`slot`, `division` in its file, two `areas` bytes: the Mod's area bytes). Optional: none, every move a division (M5 #9b5b) |
| `team_pools.json` | `pools[]`: each off-file pool (upstream include/team_pool.h `TeamPool`): the `country` it serves, its own team `file`, its `roster` in `teams/`, each club's two `areas` bytes, in the queue's first order. Optional: none, no pool (M5 #9b5b) |
| `uefa_seeds.json` | the UEFA coefficients' seeds (upstream include/uefa_coef.h `WorldUefaSeeds`): `associations[]` (each its league's team file `country` and its last 5 `seasons`, thousandths of points, oldest first, in the pack's order), `clubs[]` (each its `country`, `ordinal` and a season's `units`, eighths of a point), the `cup_only` association. Optional: none, no coefficients (M5 #9b8a) |
| `national_cups.json` | `cups[]`: each world cup's draw (upstream include/world_cups.h `WorldCup`): its record's `id` (`cups.json`), its `country` and `slot` (1 the national cup, 2 the league cup), its `clubs`, round 1's real `ties`, its `europe` place, the first season's `rounds`, each later round's `flips`, round 1's `order1` bracket places, the `quotas` (division, clubs, byes) from the second season, its rounds `numbered_from` a round. Optional: none, the cups' records as they are (M5 #9b7a) |
| `league_phases.json` | `contests[]`: each contest played as a 36-club league phase (upstream src/league_phase.c, `ours_id`): its `competition` id and its `pots`, 4 or 6. Optional: none, no league phase (M5 #9b6b) |
| `fixtures.json` | `odd_tournament_groups`: whether a tournament's groups may be odd-sized; `schedules[]`: each size's round robin, `{teams, rounds, pairs}` (one cycle's `[home, away]` pairs in playing order; `rounds`: every club at most once a match day, which a career league needs: upstream `FixtureRounds_Real`); `competition_schedules[]`: `{competitions, schedule}`, competitions that play their own (upstream `getCurrentFixtureTeamPtrs`: the European Championships') | not a world |

## Tests

Unit tests: each file reads and writes back byte for byte; an unknown key, a missing one, a
value out of its type, an unknown code or behaviour does not read; the files read into their
places and are named when broken. World 1996-97's committed files are checked by
`openswos_world_extract` (against a fresh extraction) and `openswos_core` (a valid world).
