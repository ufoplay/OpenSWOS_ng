# openswos_competition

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
