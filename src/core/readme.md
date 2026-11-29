# openswos_core

The game logic of OpenSWOS_ng: the match engine, competitions and career. It is a
deterministic state machine driven by commands and player inputs. It returns events and
never calls a view.

- It has no rendering, audio, input or file-system access.
- It contains no world-specific branches: every rule comes from the loaded world package
  (World 1996-97, World 2026-27, ...).
- It uses no floating point and no hash-ordered collections: results must be bit-exact
  with the original game and identical on every platform.

See `docs/PLAN.md` §4 and §5.

## The world (`world`)

`World::from_package` turns a world package (`openswos_world_package_resource`) into a
typed, valid world: its identity, its countries, its competitions with the tables that tie
them together, and the rules it reads so far. The rules upstream hardcodes join it as their
files come (docs/WORLD_INVENTORY.md §4; M4 #5c, M5, M7).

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
`teams/*.json`), the transfer pool and the built-in tactics.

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

- Unit tests: a small world (`src/fixture.rs`) builds, and each check reports what is
  wrong where, all at once; its game data, with teams and pool from `assets/` and the
  game's tactics (`data/tactics/`).
- `tests/world_1996_97.rs`: World 1996-97's committed package (`data/worlds/1996-97/`,
  upstream's competition files) is a valid world: 66 leagues, 76 cups, 14 tournaments, 7
  play-offs, 76 table slots, 71 countries (72 listed), every reference resolved.
- `tests/real_assets.rs` (`just test_real_assets <game_dir>`): World 1996-97's game data,
  its rosters made from the PC game's `DATA/TEAM.nnn` as `world_extract` makes them,
  with the game's pool and the built-in tactics, is valid: every seeded team and every pool
  player's team is in the rosters, every team canonical.

## The competition engine (`competition`)

The generic engine of docs/PLAN.md M5, unit by unit. Today:

- `schedule`: the round robins a world states. `Schedule` is one cycle's pairs (`Pair`: home
  and away, by place) in playing order, whether it plays real rounds, and how many pairs a
  match day counts; `Schedules::of(competition, teams)` gives a competition's own, else its
  size's (upstream diy_competition.c `getCurrentFixtureTeamPtrs`: the European Championships'
  by id, else `_fixtureSchedulePtrTable[teams - 2]`). The engine has no table of its own.
- `table`: a league table. `Line` is a team's (upstream `DIYTeamStats`: 16-bit counts that
  wrap, the goal difference in a signed word); `record` writes a result into the two lines
  (a win the competition's points, a draw a point each, the goals both ways; the games are
  counted with the progress, `Line::count_game`); `sort_groups` orders each group as
  upstream's `DIY_SortLeagueTableByStandings` does: points, goal difference, goals, the
  name byte for byte, by its exchange sort (not stable, faithfully).
- `career::state`: the career's state (M7 #1), as the save's schema types it: the save's scalars
  (`career_save::CareerScalars`) and the career club's record, fielding the scalars' line-up as
  a `sim::MatchTeam`; the season's totals the save leaves (`SeasonTotals`); the markets and
  offers, upstream's records, and the world's transfer pool as the career holds it (`Markets`,
  M7 #6a, #6e); the other teams, the selected, the transfer
  market's and the current team, the team file loaded, the selection parked (`Teams`, M7 #6c,
  #6c2, #8h2c1: `park_selected`, `restore_selected`); the career's
  contests' copies' team lists and team counts (`Contests`, M7 #8b); the teams looked up by their numbers
  (`CareerState::cached_team`, `held_team`, `cached_prices`); the club's players where
  upstream's `GetPlayer` reaches them (`club_players`: the current team's buffer when it is the
  club, M7 #6d) and the order its `GetPlayerAtIndex` reaches them by (`club_order`: the menus'
  positions then), which the wages follow.
- `career::board`: the board's confidence (M7 #3a): the club's lead over its expected rank
  (`confidence_delta`), the confidence (`confidence_score`), the trophies' score
  (`update_confidence_score`), the history moved on (`push_confidence_history`).
- `career::chairman`: the chairman (M7 #3c): a contract not renewed after a poor season
  (`maybe_not_renewed`), the warnings after a match (`warnings_after_match`), each giving the
  `ChairmanMessage` the view shows.
- `career::finances`: the career's money (M7 #2b): the balance clamped and the club's status
  after it (`clamp_balance`, `clear_overdraft_if_recovered`), the week's deductions
  (`deduct_weeks`: each week since the last one charged, by the key cache's current entry, its
  wages and running costs out of the balance and into the bills and the season's totals, a
  world's weekly income after each through a hook), the season's totals committed once due
  (`commit_balance`, M7 #6h: the world's period begun through a hook).
  `career::state::SeasonTotals` holds the season's totals the save leaves.
- `competition::slot`: a career's competition slot (`CompetitionSlotBuffer`, M7 #2d2a): its
  tournament's state, its current stage's snapshot, and the competition a league's or a cup's
  reads over the same bytes; loaded into the competition under way and stored back by its type
  (M7 #8h2c1, `load`, `store`).
- `competition::place`: a team's place in a competition and its dearer teams (M7 #2d2a;
  upstream `FindTeamInDIY`, `GetMoreExpensiveTeamsCount`): every path (a league's standing, a
  cup's bracket, a tournament's stages), on a career's slot or the working tournament, a world's
  zones for the career league's slot.
- `career::form`: the form after a match (M7 #4b): a club player's (`update_after_match`) and
  the line-up's eleven's (`apply_after_match`, the simulation's stand-ins).
- `career::gate`: the match's money (M7 #2d1): `match_money`, a match's gate receipts by its
  competition (a league's by division, standing, crowd and price; a cup's by its round; a
  tournament's by its stage), into the receipts, the balance and the season's totals; a world's
  club money through `finances::WorldMoney` (`NoWorldMoney`: World 1996-97's). Upstream's halts
  are `GateError::Halt` with its reason.
- `career::season_money`: the season's money (M7 #2d2b): `season_finances` (the expected rank,
  the team value divisor, the club's value, the running costs, the season's totals cleared) and
  `starting_balance` (the value base by rank and chance, the bonuses), the slots in play an
  input.
- `career::squad`: the squad's statuses (M7 #4a): a national team's major tournament and what it
  allows (`major_tournament`, `allows_random_status`, `allows_squad_changes`,
  `applies_random_status`, `sets_up_players`), the unavailable players' list
  (`build_unavailable`), the status buckets cleared (`clear_status_buckets`).
- `career::trophies`: the season's trophies and the reputation (M7 #3b): `update_modifiers` (a
  national manager's qualifications, the trophies won and their bonuses) and `update_reputation`,
  each competition in play a `Class` (the world's), the other confederations' trophy tier an
  input.
- `career::wages`: the career club's wages (M7 #2c): a player's age-adjusted form, displayed
  value and its base (`age_adjusted_form`, `displayed_value`, `value_base`), his weekly wage
  (`update_wage`: a trialist's and a reserve's share, the scale, the params' percent; a world's
  facts of him, `WageFacts`), the club's total by its line-up (`total_wages`), a wage removed
  (`remove_wage`). `career::tables` holds upstream's value indices, value bases and form
  divisors, the trialists' skill tables, a new trialist's positions, a leaving player's
  replacements' orders and a starter's form's changes after a match.
- `career::market`: the markets' lists (M7 #6b): the transfer pool's and the offers' swap slots
  left, the offers removed and pruned, the career contest's and the foreign market's players
  found, added and removed (`List`). `market::fill`: the career contest's fill and updates;
  `market::foreign`: the transfer pool loaded and its players into the foreign market, its fill
  and updates (M7 #6e).
- `career::roster`: the club's players leaving and coming after a match (M7 #5a):
  `leaving_coming` (a trialist joining by the first generator, or a trialist or a reserve
  leaving), `add_trial_player`, `add_trial_player_at` (his free record, squad number, place and
  form modifier), `remove_player` (his offers, transfer listing, goals and wage gone, his place
  taken by his position's order's best, the line-up and the training match's players closed
  up); the chairman's news (`SquadNews`); a world's say (`WorldSquad`, `NoWorldSquad`: its own
  players leaving, the wage facts, the contest's picks among its own players, its B team's
  call-ups). `roster::match_trialists` (M7 #6j): the trialists a match brings in
  (`adjust_for_trialists`: a goalkeeper or an outfield player on loan dropped past the fit a
  match wants, trialists added until it has them; `add_match_trialist`), a new player's place
  (`new_player_place`).
- `career::calendar`: the career's calendar (M7 #8j, the key cache): its entries sorted in
  (`insert_sorted`), a competition slot's built (`build`: a league's match days, a cup's rounds,
  a tournament's stages), an entry's and the current element's offsets, the finished flag, the
  next day (`advance`: a world's components' day, the week's deductions, the season's end and
  record), a slot's entries retired.
- `career::bid`: the club's bids for another club's players (M7 #6g, `evaluate_bid`): the asking
  price, the bid accepted, countered or refused (`Verdict`).
- `career::team_file`: the world's team files as the career reads them (M7 #6c2): a team not
  held read from its file (`team_pointer`), the file loaded once and kept (`load_team_file`,
  `TeamFiles` the world's), a player by his record or his place (`player_of`, `player_at`).
- `career::job_offers`: the job offers' queues (M7 #7a): whether a queue holds a club's offer
  (`holds`), a new one added (`add_new`), one removed (`remove`), the new ones withdrawn now and
  then (`maybe_withdraw`), their names given (`fill_names`), the withdrawn removed
  (`remove_withdrawn`), a new one shown (`show`), one accepted (`accept`, M7 #8i2).
  `job_offers::generate`: a job offer made now and
  then (M7 #7b, `maybe_offer`, the world's national teams and the club's standing a `JobWorld`; a
  club's funds, `starting_balance`).
- `career::europe`: the European cups' qualification set up (M7 #8c, `prepare_qualification`:
  each cup's countries from the world's seed groups, `EuropeanSeeds`, the club's places;
  `Qualification`).
- `career::auto_advance`: the career's competitions advanced (M7 #8f): a league
  (`advance_league`), a cup (`advance_cup`) or a tournament's stages (`advance_stages`) played
  match by match up to the calendar's phase (`phases`: the key cache's), or to its end while an
  advance runs or the season is over (`Running`); the career pool's pending players put on the
  selected teams as the fixtures move on (the results' squads theirs, `CareerSquads`); the menu
  each ends on handed to the caller (`Shown`; the league's table sorted first, as its launcher
  sorts it).
- `career::from_record`: a competition advanced from its record (M7 #8g2, `advance_from_record`):
  a loaded career's cup, league's tournament or international division (`RecordStart`), the
  second generator saved and reseeded by the record and the season, its teams selected (#8g1),
  started from its record, readied (`init_teams`, `InitTeams`) and played (#8f), the results'
  squads and loads the career's (`CareerLoads`), the session put back.
- `career::season_end`: a country's competitions at the season's end (M7 #8h2): the promotion
  play-off a league's division leads to (`division_playoff`, #8h2b1: its links' play-off and
  pairs, for the leagues `rules/competition_classes.json` names; `World::advanced_from`, the cups
  advanced from another record); a country's competitions advanced, none of them the career's
  own (`end_country`, #8h2b2: its divisions, their play-offs, its cups, the qualified teams
  cached, the scratch's moves and checks, the world's components told: `SeasonEndComponents`);
  the career's own of them played in their slots (#8h2c2, `Own`: the parked selection back, the
  slot loaded, its menu shown, the selection parked again; #8h2c3 the career's own European cup
  and qualifier likewise, a tournament's slot's menu `DIY_EditCompetitionSlot`'s data);
  a European cup's slot, not the career's own (`update_european_cup`, #8h3a: its career copy
  advanced from its record, its teams and seeds its copy's list, its title holder cached); a
  national coach's finals' qualifiers (`update_championship`, `update_world_cup`, #8h3b: in a
  finals' season each qualifier's copy advanced, its qualified teams into the finals' copy's
  list; the World Cup's host the primary slot's winner); the Copa Libertadores (#8i1,
  `CopaQualification`, `update_copa`: its countries' champions and runners-up into its copy's
  list and the pool, its slot); the season's update of them all (#8i3b, `update_season`:
  `Career_AdvanceToNextSeason_UpdateCompetitions`, the world's `rules/season.json`, the
  career's competitions in play `InPlay`, the scratch of the season's moves returned).
- `career::season_scratch`: the season end's divisions' scratch (M7 #8h2a, `Scratch`): each
  team's move of division by its global number, loaded from the career's table and saved back;
  a league's promotions and relegations counted (`count_moves`), a play-off's weights applied
  (`apply_weights`), the club's moves noted for its animations; a league's qualified indices
  gathered (`gather_qualified`); the checks' halts (`validate`).
- `career::european_entries`: the European cups' entrants at a season's end (M7 #8e): a
  European country's qualified clubs into the cups' lists and the transfer market's pool
  (`qualify_country`: its champion, its cup's finalist, its next places, a title holder
  skipped), each cup's title holder swapped for a drawn entrant of another country
  (`draw_holders`); the season end's qualified teams' records and the holders (`Entrants`); the
  pool's append and removal (`append_to_pool`, `remove_from_pool`); the qualified teams' caches
  (M7 #8h1: `Entrants::cache_primary`, `cache_secondary`, `cache_tertiary`, `copy_holder`).
- `career::national_season`: a national coach's season set up (M7 #8d, `set_up_season`): the
  season's competitions by his region and the season's kind (`RegionPicks`), an invitation
  tournament now and then a tour; the World Cup's qualifying groups and the other regions'
  qualifications, the grouped region's championship's groups, from the national teams' files
  sorted by price; the friendlies' teams drawn among the world's national teams
  (`NationalWorld`); the season's competitions kept in `CareerState::contests`
  (`state::CupPick`).
- `career::selection`: a competition's teams selected (M7 #8g1, `select_teams`): its record's
  listed teams or its team file's (a league's division's clubs, a cup's and a tournament's drawn
  region by region, `Spec`), their records put among the career's selected teams when the career
  holds none of them; the regions' weights and second files the world's (`SelectionWorld`).
- `career::season_record`: the manager's record of the season shown (M7 #8i2;
  `CareerState::seasons`, `current_season`): filled (`fill_current_season`: the trophies won,
  a world's own by its components, `RecordComponents`; the manager's status, the board's totals,
  the best scorers; the club's result in each competition in play whose line the record names);
  a promotion or a relegation stored (`store_promotion`).
- `career::season_review`: the season's review (M7 #8a): the last national call
  (`update_nationality_call`), the review (`season_review`), the chairman's word
  (`season_opinion`, `chairman_opinion`); `career::national`, the world's national teams.
- `career::transfer`: buying and selling (M7 #6i): a player off the markets
  (`remove_from_team`), bought (`buy_player`), sold (`sell_player`), a deal accepted either way
  (`accept_sale`, `accept_purchase`; `Deal`, `Market`). `career::trialist::convert_other_to_trialist`
  (M7 #6d2): another club's record made a trialist of its own, into the pool.
- `career::pool`: the career pool (M7 #6h): another club's player the career changed into it
  (`add_pool_player`), a team's record patched with its players (`patch_team`), the selected
  teams given them (`apply_all`, `apply_settled`, `apply_pending`: the pending of a range of the
  view's phases).
- `career::contest`: the career contest's pick (M7 #5b): the club's price range
  (`price_range`) and a selected team's player of its country into the contest
  (`pick_contest_player`).
- `career::after_match`: the career after a match (M7 #5b, `after_match`): the balance and the
  overdraft, the chairman's warnings, the contest's picks, the players leaving and coming.
- `career::match_form`: the club's players' form after a match by its score (M7 #5c,
  `form_after_match`: by each player's place, his goals, the change's draw's bounds).
- `career::match_stats`: the career's statistics after a match (M7 #5c, `stats_after_match`:
  the club's games, goals, results and the board's modifiers; the match into the calendar's key
  cache).
- `career::trialist`: the club's trialists (M7 #6d): a team drawn of the club's country
  (`pick_team`), a trialist's origin (`origin`: one player's first name and another's last word,
  his nationality and face), the club's player made a trialist (`generate_trialist`) or one of
  his own club (`convert_to_trialist`: his skills by the club's prices and a random player's).
- `career::offers`: the clubs' offers for the club's players (M7 #6f): counted down, updated,
  drawn, made (`create_offer`: a club of the club's country or abroad that may bid for his price,
  a second player wanted, its own offered in part exchange, the cash and the raises), an unseen
  one found; the world gives whether a club is outside its league and rule A (`OfferWorld`).
  `market::transfer_list`: the club's transfer list.
- `career::params`: the career's params (M7 #2a, D12), `CareerParams::of` a world's
  `rules/career_params.json` over upstream's compiled defaults (src/career_params.c), as
  upstream's `DataJson_LoadCareerParams` reads it: a knob left keeps its default, a per-division
  knob takes its first four values (an empty list the next list's first, as upstream's JSON
  reader finds it), then the loader's clamps (the seasons, the capacities, the modes, the
  chances).
- `value`: a team's average price (its 16 players' price bytes, `average_price`), the selected
  teams' average of theirs (`selected_teams_average`, a game of equal teams' yardstick: totalled
  in a word, sign-extended, as upstream's teams.c does) and a competition's `Strength` (the
  average over all its teams' players, and its tier: four prices a tier, at most 7).
- `draw`: `shuffle`, the one every draw of upstream's makes (from the last place down, each
  swapped with the place `Rand2() × n >> 8`), `shuffled_order`, and `seed_by_value`, the
  seeded draw: ordered by value (a bubble sort, highest first), then each pot shuffled
  (`Pots::Groups`: a pot per group place; `Pots::Quarters`: a knockout's four, left
  unshuffled when a quarter is two teams or fewer). Every draw comes from the second
  generator (`openswos_rng`), in upstream's order.
- `running`: a competition under way (upstream `DIYCompetitionEx`). `RunningCompetition` is
  upstream's image itself (2,640 bytes, its 64-bit build's layout), each field a typed
  accessor at its offset (`num_teams`, `team_entry_offset(place)`, `cup_round_legs(round)`,
  `row(index)`…). Upstream's unions are two sets of accessors over the same bytes (the match
  data's league and cup views; the shuffle order and a cup bracket's scratch), and an index
  past an array's end reaches the bytes after it, as upstream's code does (a league's
  fifteenth team id is `competitionFormat`). So a competition is checked against the C on
  the same image, and a save's image is written back as read.
- `league`: a league started. `start_division` makes a division of a `LeagueRecord` (a
  `leagues.json` league, or a `cups.json` cup played as a league, read through the league's
  layout as upstream reads it) the competition under way, as upstream's
  `InitDIYCompetitionFromTableEntry` does: the reset, the record's fields, the name, the
  derived counts and months, each team's identity and the strength, the places shuffled; a
  division the world splits (`World::splits`, `league::split`) with its own cycles and, with
  a split, its days, their weeks and its split's state (`LeagueSplit_Init`); an even size of
  up to 64 clubs without a round robin (upstream's `FixtureRounds_Real`: a split's own days
  may play every day), an odd one only in real rounds. Its
  texts and classes (the division's name, the country's adjective, the default name, the
  continental track) come in resolved (`DivisionStart`); `WorldDivision::resolve` resolves
  them from a world, for a league or a cup played as one, a division, and the record it is
  played from (`Source`). A league is played, by `LeagueRules` (its round robin, none for a
  size of none, and the world's splits): `fixture` (the next pair, from the round robin its
  groups play or from a split's days, a split's stage frozen as it starts), `advance` (the
  progress after a match, a split's days counted), `play_result` (a match's result asked of
  a `MatchResults` source at upstream's point and recorded: the progress, the table, a
  split's head-to-head points and its stages' ends and starts, and at the season's end the
  qualifiers), `sort_table` (a split's table in its groups), `update_qualifiers` (the winner
  and the play-offs' qualifiers), `season_moves` (the promoted and relegated, by identity).
  What upstream's split keeps outside the competition (its head-to-head points, the stage
  due, the calendar's walk, the stage tables, the stage knockout due, the last zone place
  found) is the caller's `split::SplitState`, one a session. A league in zones by membership
  (`split::zones`) gives the career its club's place and dearer clubs in its zone, scaled to
  the league. A table's teams come as `table::TableTeams` (each
  identity's name, and its team word and global number for a kept table).
- `league_playoffs`: a world's play-offs and play-outs at the season end. Today a league's
  stage tables (`StageBanks`, upstream's `g_leagueStages`): a stage's table kept, an annual
  table summed, a 'keep' stage's table, every bank reset; a split's stages write them. And
  each league's rules (`PlayoffRules`, a world's `rules/league_playoffs.json`). A country's
  season end (`season_end`): its divisions' final tables gathered (`FinalTables`), then
  `decide` (upstream `LeaguePlayoffs_Decide`): every club's place kept, the Italian rules'
  brackets and the knockouts played (`SeasonEndState`: their results, the promedio's
  history, the SEASON WINNERS page; the career club's contests as it played them), the title
  play-offs' champions, each club's move one level written where the season's differs, a
  slot relegated out of the lowest division taking its pool's next identity. What the career
  takes (the places, the champions, the swaps, the pools' refresh, its club's move) is a
  `Decision`.
- `league_phase`: a world's European cups' 36-club league phase (the Mod's lp36.py): its pots
  (`pots`), its draw (`draw`: four pots of 9 or six of 6, its own generator, the country rules
  relaxed when no draw fits), the draw's rules (`check`) and the table of the 36 (`rank`); in
  the engine, a contest of the world's `PhaseContests` whose stage is 2 groups of 18: its
  matchdays (`stage_days`), its start (`stage_start`: the pots by the clubs' prices or pot
  keys, the draw), its pairs (`pair`), its results' away figures and cards (`after_result`),
  its one table (`sort`), its end (`final_table`, `seed_knockouts`: the play-off ties and the
  round of 16's seeds) and its knockouts' order (`knockout_drawn`). The coefficients, prizes,
  records, a team file's country and the season are the caller's `PhaseHost`; a club's prices
  and coefficient its `TableTeams`'. A league-phase cup's record holds 36 seeds
  (`tournament::SeedRoom`).
- `team_pool`: a world's off-file pools (`TeamPools`, upstream's `g_teamPool`): a slot's swap
  for the queue's next identity, a state pool's assignment, the swaps' end (the slots to
  refresh), a slot's area by its identity.
- `league_groups`: the leagues with parallel groups at the season end (`apply`, upstream's
  `LeagueGroups_Apply`): the game's moves made levels' by the rules library, the slots
  entering from below (`Entering`), a swapped slot placed by its identity's area.
- `world_playoff`: the career club's own play-off. Today the stage knockout due as a split
  league's stage ends (`stage_ended`, a `StageKnockout`), for the career to build.
- `cup`: a cup started. `start_cup` makes a `CupRecord` (a `cups.json` knockout, or a
  `playoffs.json` play-off, read through the cup's layout as upstream reads it) the
  competition under way, as upstream's `InitDIYCupFromRecord` does: the reset
  (`InitDIYCup`), the record's fields and its bracket's rounds' rules, the name, the bracket
  (`DIY_InitCupBracketState`: each team's identity and the teams the computer does not
  control, the pairs and rounds, the first round's format, the matches' months with a
  replay's date, the strength), the record's rounds, the pairings shuffled unless the record
  keeps its order. `WorldKnockout::resolve` resolves its texts and classes from a world
  (`CupStart`). A cup is played: `decide` (a tie decided from its match's results, each
  part asked of a `MatchResults` source as it is needed), `play_cup_match` (a match's result
  kept in the bracket,
  the round's and the cup's end, the next round's draw), `next_round` (the second legs, the
  replays, or the winners into the next round), `round_name` and `stage_name` (a round's name
  among the world's `cup_round_name`s). The world's knockout components hear a cup's play
  through `CupHooks` (`cup_made` after the draw, `tie_decided` for each tie decided, a
  two-legged one by its return leg, `round_arranged` after the winners move on,
  `round_sized` after the next round's pairs are halved); a world of none passes
  `NoComponents`.
- `uefa_coef`: a world's UEFA coefficients (upstream's uefa_coef.c, the Mod's uefacoef.py). Its
  seeds (`UefaSeeds`) and its state (`Coefficients`, upstream's `UefaCoefState`: made from the
  seeds at its first use): the league phases' points (`stage_start`, `result`, `phase_end`,
  `draw`, as the league phase's host reports them), a club's coefficient, the pot key, an
  association's rank, and the season's close (`close_season`: the finals' winners, the
  qualifying ties' points the career's qualifying gives, the ranking taken before the season
  enters the 5-season ring). The world around it is a `CoefWorld` (the seeds, whether it plays
  league phases, the numbering: a club's association its file's country).
- `national_cups`: a world's national and league cups (upstream's world_cups.c). Their state
  (`CupsState`: the seasons, the league cup's winner, last season's kept places, `keep_place`);
  a cup's clubs this season (`entrants`, `enter`, `plays`: the real list the first season,
  from the second the rules library's `cup_entrants` over the league's clubs after the
  season's moves and last season's places; in a career the career club placed in a cup open
  to its level), the bracket padded (`padded`), the league cup's winner and European place,
  a round's name's index (its own part). In the engine, `NationalCupHooks`: a later season's
  draw of round 1's clubs with the byes after the real ties, the first season's real bracket
  round by round, the league cup's final's winner. A country's clubs, the season's moves, the
  numbering and the career club are the caller's (`CountryClubs`, `CupSeason`, `CareerClub`).
- `tournament`: a tournament's state and its stages. `TournamentState` is upstream's
  `DIYTournamentState` image (1,120 bytes), each field a typed accessor as `running`'s (the
  same header accessors; the team ids, group map and team order; the six stage slots by
  stage: `slot_num_teams(stage)`, `slot_month(stage, index)`…). `reset` gives it a DIY
  tournament's defaults (`InitDIYTournament`); `recalculate` counts each stage's matches,
  their months and the teams' strength (`DIYTournament_RecalculateMatchesPerTeam`).
  `start_tournament` starts a `TournamentRecord` (a `tournaments.json` record, its seeds the
  world's identities) as upstream's `InitDIYLeagueFromRecord` does: the reset, the seeds
  ordering the first stage, the stages into the slots, the stages counted, then the first
  stage loaded into the competition under way (`DIY_LoadCurrentCompetitionSlot`): a stage of
  groups as a league (its draw: kept, shuffled, or seeded into pots and dealt into the
  groups; each team's group), a knockout as a cup (kept, shuffled, or seeded into quarters
  and each pair's home side drawn; its bracket). `WorldTournament::resolve` resolves its
  texts, classes, own draw and odd groups from a world (`TournamentStart`). `next_stage`
  moves it on after a stage as upstream's `DIY_AdvanceToNextCompetitionSlot` does: a stage
  of groups' teams ranked (`Ranking`: the engine's by place, or a world's by group) or a
  knockout's winners first, into the order the next stage draws from, then that stage
  loaded (any stage: a later stage of groups deals the ranked order on, a later knockout
  keeps it; a world's `OwnDraw` from its tables), or the tournament ended after its last
  (`Advance`).
- `results`: a match's result as a competition asks for it (docs/PLAN.md M5 #8d): a
  `MatchResults` source (normal time, extra time, penalties, each drawn by the competition's
  generator: the simulation's, `sim::Simulation`, or the match engine's, M6), the match's
  `Sides` (the identities) and its `MatchSetup` (the `Venue`, the benches, the goals'
  column).
- `rules_library`: the rules library (docs/PLAN.md M5 #9a; upstream src/rules/, MIT,
  Copyright Davide Lorigliola and Ben Baker: its licence kept beside the port in
  `rules_library/LICENSE-MIT`). A league's final `Tables` and `Levels`; the season's moves
  (`final_moves` by place and the play-offs' `Move`s, `second_team_moves` for the second
  teams); a cup's clubs from the second season by its `Quota`s (`cup_entrants`); parallel
  groups at the season end, by the clubs' areas (`parallel_groups`); a grouped cup's later
  first two rounds (`GroupedCupEnd`, `grouped_cup_rounds`); a league's rules (`League`) and
  their checks (`league_check`, `spec_check`: the first fault a `CheckError`); the fixed tiers'
  brackets (`fixed_tier_brackets`: an upper tier's play-off and play-out, a lower tier of
  groups' play-off, `play_off_held`, `play_out_held`); the pack's knockouts at the season end
  (`Knockouts::season`: every play-off kind, entrant and round, the moves and results, the
  stage titles, the promedio, the SEASON WINNERS page; what the season keeps, `StageBank`,
  `Promedio`, `Winners`, checked by `season_check`; the career club's own through a
  `KnockoutHost`); the career club's own play-off as a contest at its league's end
  (`Knockouts::club_play_off`, `Knockouts::contest`: its entrants and the ties drawn at its
  build; `spec_at`, `group_shape_of`). Refusals are `RulesError`s.
- `start`: what both starts share: the session's `Pitch`, a `LoadedTeam` as upstream's
  loader finds it (its identity, who controls it, its prices), the name written into its
  buffer, the months a competition's matches are played in.

## Simulated results (`sim`)

Results of matches nobody plays (upstream src/match_sim.c), in steps (docs/PLAN.md M5 #8):

- `MatchTeam`: a team in a match, upstream's record as the simulation reads and writes it
  (`TeamFileEx`: a selected team's 684 bytes, the career club's 1,292 with its reserves and
  its own line-up, `CareerLineUp`), each field a typed accessor; an index past an array
  reaches the bytes after it, as the C does. `MatchTeam::from_team` takes a team file's
  record, its global number in the host's order as upstream loads it.
- `match_value` (`UpdatePlayerPositionAndReturnRole`): a player's match value, kept in his
  record: the value kept while the team's are, a goalkeeper's or a substitute's price, an
  outfield player's price for his place in the tactics (`player_price`, `GetPlayerPrice`: his
  skills weighed over the 35 ball areas by their ponders, how much each counts for his
  position and how near it is, shared among teammates and scaled by `nearness`,
  `CountNearnessFactor`, for a team the computer does not play), 0 out of his place, 1 on
  loan, 0 unavailable (`unavailable`, `IsPlayerInjured`, by `StatusRules`: the mode, a
  training game, the testers' rule). `strength` (`ComputeOldPlayerSkillForViewResult`): the
  team's strength for a simulated result, its substitutes counted. The session's tactics come
  in as a table (`TeamTactics`, by the team's tactics byte). Refused (`SimError`) where
  upstream reads past its records, tables or memory or divides by zero.
- `price_rank` (`CalcTeamPriceRankPercentOffset`): how much a league's team's rank by price
  moves its strength (the league's paths of `FindTeamInDIY`, `GetMoreExpensiveTeamsCount`);
  `form` (`CalcTeamViewOffset`): a team's form on a `Day`, each half's.
- `available_players`, `available_keepers` (`GetNumberOfAvailablePlayers`,
  `GetNumberOfAvailableSubstitutes`): a squad's players and goalkeepers out and available;
  `keepers`, `substitute_keepers`, `available_starters` (`GetNumberOfSubstitutes`,
  `GetNumberOfSubstitutesInSelectionList`, `GetNumberOfAvailableStartingPlayers`, M7 #4c): the
  goalkeepers among the first places and among the substitutes, the outfield players out and
  available;
  `status_buckets` (`InitPlayerRemapTableForTeam`): the status buckets a simulated match gives
  its players, drawn by the second generator, by `SimRules` (the status rules, the kind of
  game, `GameType`, the kinds a computer club's records keep: `ComputerStatuses`).
- `simulate` (`CalculateViewResult`): a simulated match between two `MatchTeam`s in a
  competition, by a `MatchSetup` (venue, substitutes, goals' column) and a `Session` (the
  tactics and their formations' orders, `formation_orders`; the rules; the career's answers;
  the day): each side's `stand_ins`, status buckets and cards and injuries (`after_match`),
  strengths, ranks and forms, then the goals and their scorers; `extra_time`
  (`ExtraTimeSecondPhaseScoring`) continues from its `Simulated` state; `penalties`
  (`PenaltyShootoutScorerPair`).
- `countdown` (`InitInGameTeams_WithMatchParam`): before a simulated match, its sides'
  status buckets fall by draws, then their cards or injuries a step (a computer club's only
  where its world opens the kind, in a DIY or a preset competition).
- `Simulation`: a competition's matches simulated, a `MatchResults` source over the `Squads`
  kept by identity (the selected teams, the career club): before each match the countdown
  and the match flags cleared, then the result on the competition's month, its statuses in
  the competition's track; extra time from the last normal time.
- `tables`: the engine's tables a value is reckoned by and a form, a status and a result are
  drawn by (upstream's, the same in every world).

## The match engine (`match_engine`)

A match played a frame at a time (docs/PLAN.md M6), its state upstream's registry's
(src/sim_state.c) and its encoding upstream's portable one, so each unit is checked by
loading a state into upstream, running the function on both sides and comparing the bytes.
Today the state's records and their encoding:

- `portable`: a pointer of the match state is the identity of what it points at
  (`Pointer<T>`: null, upstream's -1 sentinel, or a `Target` of its kind: a sprite, a slot of
  the sprites' table, a team, a shot-chance table, an animation table, a frame-index word, a
  tactics byte, a highlight ring byte), written as upstream's identity word; a fan tile slot
  a pitch tile's (`TileSlot`). A decode refuses what upstream's load refuses.
- `ids`: the 33 animation tables and 268 frame-index arrays the identities number
  (upstream src/sim_state_ids.h); `sprites`: the 82 sprites, each by its first slot of the
  104 of `_teamSpritesTable` (the players are listed twice).
- `state`: the state itself (`MatchState`): the registry's 362 regions in their order, typed
  and grouped as it groups them (`generators`, `clock`, `input`, `flow`, `camera`, `ball`, `ai`,
  `teams`, `sprites` by `SpriteId`, `referee`, `controls`, `bench`, `penalties`, `replay`,
  `crowd`, `adverts`, `animation`, `draw_list`, the VIEW tier's `highlights`, `result`; a long
  bench's places and a mod's words while the match has them, `Shape`; what the match keeps
  outside the registry that it reads back, `Unregistered`: the overlay's flag, which the pause
  copies into its backup; the team last booked, which the referee and the HUD read). Its
  portable encoding
  (`to_portable`, `from_portable` by `Tiers`), its checksum (`hash`: a HUD sprite's display
  fields 0) and the registry's layout hash (`layout_hash`) are upstream's. The regions, their
  codec and the layouts' table are generated from upstream's registry with the sizes its build
  reports.
- `display`: the draw list (upstream's sprites.c): sorted by depth (`sort_sprites`, upstream's
  bubble sort, its bound the count as a signed word less 2) and built from the visible drawn
  sprites (`init_display_sprites`); the animation gate's sprites; a player walked off. The
  match's states are `game_types::GameState`.
- `animation_data`: the original's animation tables (a frame delay and a frame-index array by
  direction) and frame-index arrays' words, generated from upstream's sprite_data.c; `referee`:
  his animation table set (upstream halts on a direction of no frames: an error here).
- `match_setup`: the setup's leaves (upstream's match_setup.c): the ball placed (its height's
  fraction kept), the teams' passing and kicking reset, the players stopped (the Amiga's release
  stops the celebrating and dejected too, the DOS game's the normal ones alone: the
  `GameStyle`'s release), the referee removed, the crowd's animation reset. Its `transitions`:
  the players brought beside the pitch (drawn steps, the second team placed twice when neither
  plays up), the match's start, the second half's (the ends changed), the half's, extra time's
  and the game's ends and starts, half time, the kick-off, the shoot-out's start and its next
  kick (goalkeeper.c's: its ends, the Amiga's winner, the DOS release's players leaving, the
  takers' wrap). `game_init`: the teams' data at each start (upstream's game_init.c
  `InitTeamsData`: the game's first team at the top while it plays up, who plays each team by
  `MatchRules`' team controls). Its `restore`: the match set up (upstream's
  `InitGameRestoreTeams`): the card chance by the game's length, the teams as they kicked off
  (`KickOff`, outside the state), the players' frames and form, the sides drawn, the counters
  cleared, the match started; the card chance and the game's draw answered (`SetUpDraws`);
  refused for a game's length past the card chances'.
- `game_state`'s `result` and `clock`: the clock reset, the result panel hidden, shown, counted
  down (its places in the simulated view: the original's columns centred, the grid across the
  HUD's box, `rules::SimView`), the names' widths copied (`rules::NameWidths`), the match clock (the game's length's step, half time, full
  time and a second leg's away goals, extra time, the shoot-out, the last minute's play-on).
- `hud`'s `name`: the player's name in a corner (upstream's game_hud.c `SetCurrentPlayerName`):
  the scorer's, the booked player's, the last player before the goalkeeper's, the last player
  who played the ball's by the nobody's-ball timer, placed across the HUD's box; refused where
  upstream reads through no team or player, or past the name tables.
- `keys`: the match's keys (upstream's game_loop.c `MainKeysCheck`, menu_system.c `GetKey`): the
  keyboard's queue (`KeyQueue`, outside the state) read, each key's command (the chants' fade
  waited for), the match left; refused where upstream reads past the session's formations.
  `match_step`: a frame's inputs (the bench's button, the keys pressed) and ticks (upstream's
  match_step.c, `ReadTimerDelta`).
- `game_loop`: a match played a frame at a time (upstream's game_loop.c `GameLoop`'s body and
  `GameLoop_Frame`, stepped as netplay_match.c's step): `Match` (the state and what it keeps
  outside it: its rules, form, faces and formations, the keyboard's queue, the .HIL's scenes, the
  draw queue, the audio's flag), `Match::kick_off` (the set-up, the loop's start) and
  `Match::step` (the inputs applied, the frame, its ticks, its end: the camera, the vertical
  blank's fade tick). A frame held paused goes on inside the pause at the next step; an instant
  replay is played through inside the frame that leaves for it (`replay`: its passes, the fire
  that cuts it short, the camera put back; refused where it would wait for ever). The
  highlights' playback, the drawing and the window's quit are the view's.
- `highlight`'s `replay`: an instant replay's frames played back (upstream's highlight.c
  `DrawReplayFrame`, `RestoreCameraPosition`): the camera to each recorded place (the screen's
  back to the simulation's), the crowd's mood and patterns, the camera put back; refused with the
  highlights' flag set (their camera the view's reconstruction).
- `kits`: the teams' kits in the match (upstream's team_colors.c): the files' kits measured, the
  pair worn, the fallbacks, a chosen kit, the match's colours; refused past the colours' tables.
- `team_set_up`: an in-game team built from its team file (upstream's game_init.c
  `InitInGameTeamStructure`, `InitInGamePlayer`, `SetPlayerNameAndFace`): each place's player by
  the line-up (his short name, faces, position, cards, injuries, shirt; past the bench or
  unavailable, skipped), the full name of the player the formation puts there, the player marked
  when picked, a training game's own team and names, the appearance percent in a game of equal
  teams; refused where upstream reads past a table or divides by zero. A long bench's places
  past the 16 are the career's (M7).
- `start`: the match from its two teams (upstream's game_init.c `InitializeInGameTeamsAndStartGame`
  and `InitGameSaveTeams`, game_loop.c `StartMatchSequence`, highlight.c `SetPitchTypeAndNumber`,
  pitch.c `FixupAndColorPitchFile`, their simulation halves): the teams' strengths reckoned into
  their files, the computer's teams, the kits, the in-game teams, the injuries allowed, the
  stadium's waits; the match on, its pitch drawn, the teams kept as they kick off, the pitch's
  fans, the fire's release, the fade-out; refused for a month past the odds or fire held. Then
  `Match::kick_off`.
- `end`: the match's end on its teams' files (upstream's game_init.c end of
  `InitializeInGameTeamsAndStartGame`, `AccumulateMatchGoalsIntoTeamFile`, `UpdatePlayerInjuries`,
  `ApplyPlayerStatusAfterSim`; career_status.c `InitInGameTeams_PlayerControlled`): a training
  game's teams flagged played, their injuries kept; another's statuses counted down, then a
  competition's goals, injuries and cards kept; refused past the team's records.
- `fade`: the fades (upstream's fade.c): the vertical blank's fade ticks, the waits for a fade
  out, in, and out and in as upstream's waits run the ticks (no tick of the match's clocks);
  refused where a fade-out ends with a fade-in and upstream waits for ever. The palettes are the
  view's.
- `bench`: the bench (upstream's bench_subs.c `BenchCheckControls`): the double tap and the call
  that open it, its menu (the substitutes, whom to take off, the formation, the marking, a world's
  opponent's squad), the substitution, the computer's injury substitutions (`places`: a long
  bench's places beside the team); refused where upstream reads through no team or sprite, past
  the places, the formations' orders or the tables, or scans for ever. Its `draw`: what the
  drawing pass writes (`DrawBenchAndSubsMenu`: the camera's lock released as the menu closes, the
  coach's menu state kept, the menus' colours by the kit); refused through no team, or where a
  sending off's menu halts.
- `player_sprites`: the players' pictures' frames by their faces (upstream's player_sprites.c
  `InitializePlayerSpriteFrameIndices`), the goalkeepers' faces' sets they read
  (`DetermineGoalieFaces`: `goalie_faces`); refused where upstream reads or writes past the
  goalkeepers' faces.
- `form`: the players' form (upstream's match_sim.c `ApplyTeamTactics`): each of a team's
  eleven's skills for the match from his record's, his price and draws; rolled from the match's
  set-up's `FormRoll`; refused where upstream reads past the records, the tactics or the price
  steps.
- `statistics`: the match's statistics each frame (upstream's statistics.c
  `UpdateAndDrawStatistics`): a user's overlay held until a fire, the possession, the goal
  attempts and shots on target, the overlay's timer; refused where upstream writes through no
  team's statistics.
- `display`'s `draw`: the sprites' frame (upstream's sprites.c `DrawSprites`' simulation half):
  each listed sprite's `onScreen`, the animation gate, the drawn team sprites recorded into the
  highlight ring, the queue kept from frame to frame (`DrawQueue`); refused where upstream walks
  past the list or reads past the pictures' table (`rules::Pictures`, the view's geometry).
- `highlight`: the highlights' recording (upstream's highlight.c's simulation half): a frame's
  records in the goal ring, a scene kept for the .HIL file (`HilScenes`, the caller's), the
  instant replay's start, pause and run; refused where upstream reads or writes past the ring
  or the scenes, or divides by an empty ring.
- `adverts`: the pitch-side adverts' slide and their draws, the corner flags, the spinning S
  (upstream's adverts.c's simulation half).
- `game_timers`' `frame`: the frame's timers and the break's camera (upstream's game_timers.c
  `UpdateGameTimersAndCameraBreakMode`), a mode a frame; refused where upstream reads through
  the restart's team or panics on a mode of none. `input`: a frame's input of each player
  (`PlayerInput`, match_step.h's controls and key) and the sticks' state read from it (input.c's
  `Player1StatusProc`, `Player2StatusProc`). `animated_patterns`: the fans calmed after a goal;
  its `frame`: the crowd's frame (upstream's animated_patterns.c `DrawAnimatedPatterns`), the
  mood by the play and the stand in sight's fan tiles turned, a wider view's mirror; refused
  where upstream reads through the restart's team's sentinel or halts on a slot past the pitch.
- `update_players`: the players' frame (upstream's update_players.c `UpdatePlayers`), a team
  at a time: its timers, the aftertouch, where the ball is; each player by his state (a slide,
  a header, a throw-in, a goalkeeper's dive, catch or claim, down, booked, celebrating, tackled,
  rolling injured) or his role (the goalkeeper, the controlled player, the receiver, the
  others by the round robin), then his speed, step, facing and animation; who last had the ball
  before a goalkeeper. Upstream's one function of labels is a section per part, the jumps
  between them `Label`s. `player_positioning`: a player without the ball to his place by the
  match's tactics (`TacticsTable`, an input) or, a goalkeeper, in proportion to the ball's;
  refused where upstream reads past the tactics' cells or columns.
- `game_timers`: the ball out of play (upstream's game_timers.c `CheckIfBallOutOfPlay`): a goal
  and its kick-off, a corner, a goal kick, a throw-in, each restart's place, facing and turns;
  refused where upstream reads through a team that last played or statistics that point
  nowhere.
- `goal_scored`: a goal scored (upstream's goal_scored.c): the score, the scorer's record and
  slot, his goals' minutes laid on his rows by the small font's metrics (`rules::ScorerFont`,
  the view's), rows stolen from the scorers below; refused where upstream reads past its
  records or tables, or an unset width (a name wider than its row).
- `rules`: what a match is played by and does not change in play (`MatchRules`: the
  competition's suspensions' track, whether the computer's sides are booked, the testers'
  rule); `tackle_foul`: a booking, a sending-off (the card states' tables, a competition's
  track's own), a player sent away; refused where upstream reads past its tables or records.
  Its `tackles`: the ball tackled, a tackler down, a player tackled and injured, the foul test
  and its cards and restart, a goalkeeper's catch, a tackle begun.
- `goalkeeper`: the goalkeepers (upstream's goalkeeper.c): whether one dives, his deflection,
  his claim and its re-check, his jump. `shot_chance`: the tables a team's shot-chance pointer
  reaches (the goalkeepers' by skill, the outfield's).
- `headers`: the headers (upstream's headers.c): jumping and static headers attempted, aimed and
  hit, the ball sped by the header's skill.
- `team_control`'s `apply`: the teams' controls each frame (upstream's team_control.c
  `UpdateAndApplyTeamControls`): the frame's timers, fire's block, one team a frame by the
  release's alternation, its stick's direction and fire, its players' frame.
- `team_control`: a team's players (upstream's team_control.c): the one it controls (its
  players' ball distances kept, the squares' sum wrapping; its nearest who may play the ball
  while it is out of play for the team, upstream's unsigned compare, the first of equal ones)
  and the one it would pass to (by the distances kept; a shoot-out's shooter); refused where
  upstream reads through the -1 sentinel or past the sprites' table. The ball in play or
  stopped is `game_types::PlayState`; a team's 11 sprites, `SpritesTableSlot::players`.
- `ball_physics`: the ball's physics (upstream's ball_physics.c): the spin timers reset, a
  player's game record, the ball at a player's feet or in a goalkeeper's hands, a player at
  his ball, a throw-in's taker placed; where the ball lands and where it crosses a goalkeeper's
  lines (integrated a frame at a time by the `GameStyle`'s gravity, wrapping as the 68000);
  a kick's or a pass's aftertouch (spin, lift, long passes); refused where upstream reads past
  its tables or through a pointer that is no team.
- `ball_physics`' `update`: the ball's frame (upstream's `UpdateBall`): its picture, its step,
  its friction (the pitch's surface, `rules::PitchSurface`, and the air), gravity and the
  pitch's bounces, a held ball's lift; the pitch's edges while play is stopped, the goals' nets,
  posts and crossbars, the woodwork in play; the ball out of play; its shadow, next place and
  quadrant. The ball in a diving goalkeeper's hands (`DoGoalkeeperSprites`).
- `ai`: the computer's play (upstream's ai.c): the attacking side's aim at the goal, its tackle
  when an opponent on the ball turns away, its shot (facing the goal, near the ball, at a height
  to strike it), the nearest player of both teams facing a direction. Its `controls`, each
  frame a computer side's direction, fire, aftertouch and spin (`set_controls_direction`): out
  of play by the restart (its grace, its taker's turn and kick, a break's result dismissed when
  both sides are the computer's: `MatchRules`' computer teams), in play its man near the ball
  shooting or kicking at the goal, a look for a team-mate by the opponents' marking, the man
  alone (the Amiga's box corridor), a spun ball's turn; refused where upstream reads through a
  sentinel or before its spin tables.
  `ball_possession` (upstream's ball_possession.c), today its leaves: the ball's destinations by
  the restart (`BallDestTable`), a team's nearest player facing a direction. The nearest
  player's scans share `team_control`'s (upstream's unsigned compare, the first of equal ones).
  Its `play`: passes, kicks, the contest for the ball, a player's speed, the shot-chance table.
- `stoppage`: a world's stoppage time (upstream's stoppage.c, the SWOS 96/97 Mod's, MIT): at a
  half's end the half's events and dead-ball ticks give the minutes added, played at the
  10-minute match's pace; its era (`rules::StoppageEra`: the caps, the base, the dead-ball
  rate) is the match's, none without stoppage time. The clock's "+N" picture is the view's.
- `camera`: the match's camera (upstream's move_camera.c, camera.c's and display.c's simulation
  halves): its move each frame by its priorities, aimed with the release's view; its position
  set; the origin and height the simulation's draw width sees. The view a match is simulated
  in is `rules::SimView` (the original's 336 by 272, the DOS view's 320 by 200, a wider draw).
- `player_anim`: the players' animation and movement (upstream's player_anim.c): an animation
  table set by the player's slot (team or goalkeeper, direction), his frames advanced through
  their frame-index words' commands and a goal's celebration, his move towards his
  destination, both teams' players each frame.
- `sound`: the crowd and the match's sounds (upstream's sfx_crowd.c): the crowd's chants and
  their draws, the sound queue's timers, the samples' triggers and their gates; the cues the
  match sends the audio (`Cues`, in the state but not of it: always equal, never encoded),
  which the view drains. `random::rand` is the match's draw (`Rand`, or a recording's fixed
  value).
- `referee`: the referee (upstream's referee.c): his animation table, his coming to a foul and
  leaving, each frame his animation, walk and booking, the card or number over the booked
  player. `hud`: the HUD sprites the match decides (game_hud.c's numbers over the controlled
  players and the player mark; the shirt number sprites, `ShirtNumber_Sprite`).
- `game_state`: the match's flow's small steps (upstream's game_state.c): the goal attempt,
  the statistics' overlay, the goals' save flags, the players' halves played, the highlight
  ring's start (`init_current_goal_highlight`, refused when its base is not the ring or a scene
  from it runs past the ring).
- `records`: a sprite (`Sprite`, 110 bytes; a HUD sprite's display fields hash as 0), a
  team's match info (`TeamInfo`, 144), its game record (the highlights' `TeamGame`, 1018,
  words big-endian), a scorer (`ScorerInfo`, 66), each `Portable` in upstream's layout.
