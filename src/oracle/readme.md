# openswos_oracle

Test-only: upstream OpenSWOS's C, compiled from the pinned checkout, unchanged but for three
corrections (`corrections`, below), behind a safe API, so a ported function can be checked
against the C it ports (docs/PLAN.md §7.3). The only crate with `unsafe` (D3), and only in its
FFI module. No shipped crate depends on it: the differential tests live in its own `tests/`,
which depend on the port.

## How it builds

`build.rs` reads `units.toml`:

- the flags and defines of upstream's SDL build (its Makefile's `CFLAGS` and defaults:
  `-std=gnu11 -fno-strict-aliasing -fno-builtin -O2`, the data modules, `SWOS_TEST_RULES`,
  `SWOS_WORLDS`, the JSON saves, `-include include/swos_platform.h`), 64-bit as upstream's
  `X86_64=1`, macOS and aarch64 builds, plus `-fexceptions` (below);
- the units the tests call, each with the functions bindgen binds (every one with the
  `C-unwind` ABI), its globals by name, the constants it sees (enumerators, macros) by
  pattern, and the types its tests read that nothing bound reaches (a record behind a
  `void *`) by name. A global the unit defines with a value bindgen can evaluate would come out a
  Rust `const`: `build.rs` declares it the `static mut` it is, bindgen's type kept, and
  fails on a listed global that is not there;
- the headers whose `static inline` functions the tests call: bound, not compiled. bindgen
  writes a wrapper for each function, compiled with the units;
- upstream's data files (its globals and tables), which the linker pulls in as the units need
  them; the globals a data file lists are bound, for `tables`;
- a unit's functions renamed (`renamed`: src/match_sim.c's `CalculateViewResult`,
  `ExtraTimeSecondPhaseScoring`, `PenaltyShootoutScorerPair`; src/career_status.c's
  `InitInGameTeams_WithMatchParam`): the unit compiled apart with defines that rename them
  `upstream_*` and bound so, so a stub of the name may call upstream's (the competitions'
  tests get their set results and no countdown, or upstream's simulation when a test asks:
  `ffi::stubs::UPSTREAM_SIMULATION`, armed for a call by `ffi::sim_play`);
- a unit's `corrections`: what the port fixes with no switch, the bugs that leave a match or a
  career without an end and upstream's slips in the market's picks and the job offers
  (docs/PLAN.md §5.5; src/ai.c's two, src/referee.c's one, src/transfer_market.c's picks,
  src/job_offers.c's two, src/career_init.c's one, src/diy_competition.c's two). Each is a text
  of the file, there once, and what takes its place: the unit is compiled from a copy in
  `OUT_DIR` with them made, the checkout left as it is, and the build fails when upstream
  changed the text;
- the functions the stubs replace (`replaced`: the team loader `VerifyTeamLoaded`, which
  src/career_teams.c defines; the career's updates after a match; the tactics' release): a generated
  header force-included in every unit makes upstream's definitions weak (`#pragma weak`), so
  the stub is what links and upstream's files stay as they are.

They are compiled with `cc` into a static library. The linker keeps only what is reached
from what the tests call (`cc`'s function sections, rustc's dead-code stripping), so a large
unit such as `src/diy_competition.c` is bound a function at a time, and only what those
functions reach must exist (the stubs). Upstream's SDL build has headers include `<SDL.h>`
for the types they name: `build.rs` writes a shim declaring them, so no SDL install is
needed. The checkout is
`OPENSWOS_UPSTREAM_DIR`, by default `target/cache/upstream/OpenSWOS` (`just upstream_fetch`);
bindgen needs libclang. Without the checkout the crate builds unavailable
(`cfg(oracle_unavailable)`): its API and tests are compiled out, and `tests/available.rs`
reports a skip (a failure under `OPENSWOS_STRICT_TEST_DATA=1`).

## Externs, globals, halts

- **Stubs.** Every extern a compiled unit references that the oracle does not compile is
  defined in Rust (`ffi::stubs`), with upstream's value: a global (`#[unsafe(no_mangle)]
  static mut`) or a function.
- **One test at a time.** The C globals are the process's: `Oracle::lock()` takes a global
  lock and resets every global the units touch to upstream's value; all calls go through the
  `Oracle` it returns.
- **Halts.** Upstream halts the game in `PanicHaltLoop`. Its stub panics with the reason code;
  the C is compiled with `-fexceptions`, so the panic unwinds through it to the safe wrapper,
  which returns the code as an error.
- **Undefined behaviour stays out.** A safe wrapper never makes a call upstream would make
  undefined (e.g. a save past the save stack's end): it returns an error instead.

## The units

The FFI module has one module a unit (`ffi::rng`, `ffi::math`, `ffi::style`) over bindgen's declarations
(`ffi::bindings::<file name>`, e.g. `random_c`, `math68k_h`).

| unit | API | what |
|---|---|---|
| `src/random.c` | `rng` | `Rand`, `Rand2`, `GetRandomWord`, the second generator's save stack; both generators' state, the random table, a recording's fixed value |
| `src/game_utils.c` | `rng` | `Randomize2`, the session's seed in `_randomSeed` |
| `src/math68k.c` | `math` | `CalculateDeltaXAndY`, the movement scale in its two globals |
| `include/math68k.h` (header) | `math` | `M68kShiftLeft32`, `M68kShiftLeft16` |
| `src/strings_data.c`, `src/swos_amiga_strings.c`, `src/swos_amiga_data_imports.c`, `src/competition_data.c`, `src/career_comp_copies.c`, `src/fixture_data.c`, `src/swos_data_bulk_imports.c`, `src/swos_amiga_ptr_imports.c`, `src/string_symbols.c` (data) | `tables` | the 96/97 tables `world_extract` writes into World 1996-97's package: each country's entry in `_countriesTable` (continent, name, adjective), `_teamsCountryNumbers`, the season end's countries (`_careerCompetitionIdRemapTable`), the round robins of 2 to 24 clubs (src/fixture_data.c, through `_fixtureSchedulePtrTable`, each with `FixtureRounds_Real`) and the European Championships' (`_euroChampFixtureData`), the compiled strings by name (`_stringSymbols`), the default names (`_aDiyLeague`, `_aDiyCup`, `_aDiyTournament`, `_divisionStringTable`, `_aCup_0`, `_aLeague_1`), the national teams' and continental track's lists (each record by its `compId`, a career copy told apart through `_careerContests`). Always built: without the checkout each is `Unavailable`, so the tool builds everywhere. The only use of the oracle outside its tests (docs/PLAN.md §4) |
| `src/world_data.c` | `tables` | World 2026-27's baked install (`WorldData2627_InstallBaked`, `World_Current` stubbed to answer World 2026-27, `LeaguePhase_InstallCups` recorded) and its accessors: what it leaves in the tables (the round robins included), its league phases' and its 101 national and league cups' records field by field, its 38 split divisions' tables (`WorldData2627_LeagueSplits`, as many bytes as each states), its 35 leagues' play-off rules (`WorldData2627_LeaguePlayoffs`, each spec as many bytes as upstream's walk gives) and Argentina's promedio history (`WorldData2627_Promedio`), its 4 leagues with parallel groups (`WorldData2627_LeagueGroups`) its 6 pools (`WorldData2627_TeamPools`) and its UEFA coefficients' seeds (`WorldData2627_UefaSeeds`) (`world_2627`). It writes 96/97's tables for good, so it runs once a process and is remembered; afterwards `Oracle::lock` panics: a process that installs a world serves nothing else |
| `src/diy_competition.c` (with `src/selected_teams.c`, `src/career_team_buffers.c` as data) | `table`, `draw`, `running` | the DIY competition engine, a function at a time as M5 ports it: the league table's sort (`DIY_SortLeagueTableByStandings`) over `_diyCompetitionStart`'s rows, the teams named in `_selectedTeams`; the teams' values (`GetAveragePlayerPrice`, `DIY_ComputeAverageTeamStrengthTier`) and the draws (`DIY_ShuffleTeamOrderList`, `DIY_ShuffleTeamGridPairs`, `DIY_ShuffleLeagueTeamOrder`, `DIY_ShuffleTeams`, `DIY_SortAndShuffleTeamsByValue`, a tournament's state built in Rust); a league started (`InitDIYCompetitionFromTableEntry`, from a league's or a type-0 cup's C record built in Rust, with the national teams' and continental track's lists and the default division names set for the call; or from a compiled record, a country table's league or a career contest's template or copy, with upstream's own tables: `start_compiled_division`); a cup started (`InitDIYCupFromRecord`, from a cup's or a play-off's C record built in Rust, with the two lists set for the call; or from a compiled record, a country table's cup, a career knockout's template or copy, or a play-off, bound by name: `start_compiled_cup`); a tournament's state (`_diyFileBufferCopy`) read field by field through bindgen's declaration of `DIYTournamentState`, reset (`InitDIYTournament`) and its stages counted (`DIYTournament_RecalculateMatchesPerTeam`), a tournament started (`InitDIYLeagueFromRecord`, from a tournament's C record built in Rust, with the two lists set and `World_Current` answering the world asked; or from a compiled record, a career contest's template or copy, or the World Cup or the European Championships, bound by name; the Copa Libertadores has no compiled record in upstream's SDL build, which loads it from the JSON as the tests build it) (`tournament`); stubbed: a world's league phase's and state championships' stage starts and knockout draws (none), a cup played (`cup_play`: `ProcessDIYKnockoutMatchResultAndCareerUpdates`, `DIY_PlayCupMatchAndAdvance`, `DIY_UpdateCompetitionProgress`, `GetNextCupRoundStringIndex`, `GetCupRoundStringIndex`; its results the simulation's stubs', which record what they are asked; a world's tie and next-round hooks none), a league played (`play`: `DIY_GetCurrentFixtureTeamPtrs`, `DIY_AdvanceLeagueProgressAfterMatch`, `DIY_PlayOrSimulateLeagueFixture` simulated with its result given cached (`_cachedViewResultTeam1Goals`), `DIY_UpdateLeagueQualifiers`, `DIY_UpdatePromotionRelegationScratchCounts` with `_diyLeagueScratchBuffer`; the match engine's and the career's calls stubbed, the simulation's never reached, a world's league phase and state championships none), a world's league phase's and state championships' own stage matches (none), a world's league phase, its national cups' and classic European cups' draws (none), the team loader (`VerifyTeamLoaded`: `_selectedTeams`' record of the number's ordinal, the career club's for country 0xFF, so upstream derives the identities and the controls the tests give), the session's pitch and view month, `StringCopy`; a league's and a cup's matches simulated by upstream (`sim_play`: no result given, the squads written once into `_selectedTeams` and `_careerTeam` and kept by the matches, `Oracle::set_simulation`, `squads`; the loader's team numbers assigned to the selected teams by a test, `assign_teams`, as a tournament's teams share ordinals, cleared by the lock); `_diyCompetitionStart` read field by field through bindgen's declaration of `DIYCompetitionEx` (`running`) |
| `src/league_split.c` | `split`, `league`, `play` | a world division's split, a function at a time as M5 #9b ports it: its start (`LeagueSplit_Init`, both of `InitDIYCompetitionFromTableEntry`'s calls), and for the league's play its days, count, freeze, head-to-head points and order (`LeagueSplit_Pair`, `LeagueSplit_Count`, `LeagueSplit_AfterResult`, `LeagueSplit_Sort`), its zones (`LeagueSplit_ZoneFind`, `_ZoneOfTeam`, `_ZoneScale`, `_ZoneRecord`, `_InZones`, called on an image: `Oracle::zone_find` and the others), the calendar's walk (`LeagueSplit_Walking`); what it keeps outside the competition read and written (`Oracle::split_statics`, `set_split_statics`: `g_leagueSplitH2H`, and its statics `s_simH2H`, `s_pend`, `s_end`, `s_walking`, `s_zone` through the oracle's accessors: the unit's `statics` in `units.toml`, build.rs compiling the file unchanged through an include that adds each one's address), all 0 after the lock; the world's splits a stub's (`World_LeagueSplits`: the tables a test gives, `Oracle::set_league_splits`; none after the lock), World 2026-27's own read from src/world_data.c with `World_Current` answering it for the read alone (`Oracle::world_2627_league_splits`: no install); the stage tables a split keeps league_playoffs.c's; stubbed: its stage title (`WorldPlayoff_StageEnded`, the career's: its arguments recorded, `Oracle::stage_knockout_due`) |
| `src/league_playoffs.c` | `split` | a world's play-offs and play-outs, a function at a time as M5 #9b ports it: a league's stage tables (`LeaguePlayoffs_StageTable`, `LeaguePlayoffs_KeepStage`, `LeaguePlayoffs_ResetStages`, `g_leagueStages` read: `Oracle::stage_banks`), reset at the lock; a country's season end (`LeaguePlayoffs_Begin`, `_KeepTable`, `_Decide`, `_TopTable`: `Oracle::decide`, with World 2026-27's tables read from src/world_data.c by the stubs for the call alone, `Oracle::world_2627_season_tables`; the promedio, the SEASON WINNERS page, the pools and the slots entering read back, then `LeagueGroups_Apply` on the decision); stubbed: what its season end reaches in other units (the cups' places, the league cup's winner, the Serie D cup's arrivals: recorded or as the test gives; the career's play-off as the test gives; its titles' and stage titles' contests: none); the selected teams' records may be given test team words (`Oracle::set_team_words`, the number's bytes swapped) |
| `src/team_pool.c` | `season_end` | a world's pools: `TeamPool_Swap`, `_Assign`, `_SwapsDone`, `_Area` (`g_teamPool` read back), reset at the lock |
| `src/league_phase.c` | `league_phase` | a world's league phase: the pots, the draw and how far it relaxed, the draw's rules, the table (`LeaguePhase_Pots`, `_Draw`, `_Relaxed`, `_Check`, `_Rank`); its hooks in the engine compiled renamed `upstream_*`, the oracle's stubs of their names answering the other units none, or upstream's in a league-phase world a test sets (`Oracle::set_phase_world`: `s_installed` set through the oracle's accessor, the season, the coefficients, the pot keys, the prized club); stubbed and recorded: the coefficients', prizes' and records' calls (`UefaCoef_*`, `UefaPrize_*`, `CupRecord_LeaguePhaseEnd`: `Oracle::phase_calls`); a tournament's record built with a league-phase cup's 36 seeds |
| `src/league_groups.c` | `season_end` | the leagues with parallel groups: `LeagueGroups_Enter`, `LeagueGroups_Apply`; its statics `s_enter`, `s_entering` read through the oracle's accessors (the unit's `statics`) |
| `src/world_cups.c` | `national_cups` | a world's national and league cups: `WorldCups_KeepPlace`, `_Plays`, `_Entrants`, `_Padded`, `_LeagueCupEurope` and, compiled renamed `upstream_*` (the oracle's stubs of their names answering the cup engine's tests none), `_CupMade`, `_ArrangeNextRound`, `_TieDecided`, `_LeagueCupWinner`, `_RoundStringIndex`; World 2026-27's cups served by the stub `World_Cups` from src/world_data.c while its tables are on, with no install; around each call (`Oracle::world_cup_entrants`, `cup_plays`, `cup_keep_place`, `cup_answers`, `in_world_cup`, a `CupsSetup`) the real lists `s_real` written from the package's (through the oracle's accessor), `g_worldCups` written and read back, the season's moves (`_diyLeagueSeasonStateTable`), the career club (`_careerTeam`'s, `_currentDivisionIndex`, `_gameType`) set, each record's list put back after; stubbed: a classic world's cup clubs (none), a slot's team (`World_SlotTeam`, as src/world.c), the other components' round names (none) |
| `src/tackle_foul.c` | `match_call` | the cards and the tackles: `TryBookingThePlayer`, `TrySendingOffThePlayer`, `SendPlayerAway`, the tackles by `TACKLE_FUNCTIONS` (`MatchFn::Tackle`), `PlayerBeginTackling`, the game's length (`_gameLengthInGame`) and the card's chance (`_playerCardChance`) set by the setup; stubbed: the contest log (`g_contestLogOn` 0, `ContestLog_Down`), a mod's injuries, reds and tackles (`ModMatch_NoInjuries`, `_StraightReds`, `_NoTackles` 0) (a team by its info's code), run on a loaded match state set up by a `MatchSetup` (the competition's track `_plgD3Param`, the tweaks, a world's rules through the stub `WorldRules_On`, the testers' rule `TestRules_Force`); the team last booked (`_lastTeamBooked`) set and read with the overlay's flag (`MatchExtra`); stubbed: a gameplay mod's events (`ModMatch_Event`, `ModMatch_PlayerIndex`) |
| `src/headers.c` | `match_call` | the headers: `SetJumpHeaderHitAnimTable`, `PlayerHittingJumpHeader`, `SetStaticHeaderDirection`, `PlayerHittingStaticHeader`, `AttemptStaticHeader`, `PlayerAttemptingJumpHeader`, run on a loaded match state; stubbed: a mod's header event (`ModMatch_Header`) |
| `src/game_timers.c` | `match_call` | the ball out of play (`CheckIfBallOutOfPlay`), run on a loaded match state; stubbed: a mod's match (`ModMatch_Active` 0) |
| `src/goal_scored.c` | `match_call` | a goal scored (`GoalScored`, a team and the scorer's slot), run on a loaded match state; stubbed: src/blitter.c's `Text2Sprite` (the text measured in the `MatchSetup`'s font: its answer and width, the drawing the view's), src/display.c's `HWSprite_LoadFromSpriteGraphics` (nothing), a mod's header (`ModMatch_WasHeader` 0) |
| `src/goalkeeper.c` | `match_call` | the goalkeepers: `ShouldGoalkeeperDive`, `GoalkeeperDeflectedBall`, `GoalkeeperClaimedTheBall`, `CheckIfGoalkeeperClaimedTheBall`, `GoalkeeperJumping`, run on a loaded match state (the stronger keepers tweak set before the style is applied); stubbed: a mod's keeper (`ModMatch_KeeperDiveSpeed` the speed, `ModMatch_KeeperHighDive` -1) |
| `src/referee.c`, `src/game_hud.c` | `match_call` | the referee (`ActivateReferee`, `SetRefereeToLeavingState`, `UpdateReferee`, `UpdateBookedPlayerNumberSprite`) and the HUD's sprites (`UpdateControlledPlayerNumbers`, `MarkPlayer`), run on a loaded match state; stubbed: src/shirt_numbers.c's `ShirtNumber_Sprite` (upstream's mapping, whether 17 to 99 were made the `MatchSetup`'s), a mod's mark offset (`ModMatch_MarkOffset` 0) |
| `src/sfx_crowd.c` | `match_call` | the crowd and the sounds: its 24 functions without an argument (`MatchFn::Sound`, by `SOUND_FUNCTIONS`) and `HandleKickSampleAndCrowd`, run on a loaded match state; the audio's flag (`_audioDbgFlagA`) set and read with the extra, a recording's fixed value (`_replayFixedRandom`) set by the setup; stubbed and recorded: the audio's calls (`AudioChannelQueueNextWaveIfEnabled`, `AudioApplyPresetToChannels`, `AudioSetChannelVolume`, `Audio_DosEvent`: `Oracle::audio_calls`), the arcade's silence (`_gArcadeSfxSuppressed` 0) |
| `src/player_anim.c` | `match_call` | the players' animation: `SetPlayerAnimationTable`, `SetPlayerAnimationTableAndPictureIndex` (a table by its index of the 33), `MovePlayers`, run on a loaded match state |
| `src/move_camera.c`, `src/camera.c` | `match_call` | the camera: `MoveCamera`, `Sim_DrawCameraX`, `Sim_DrawHeight`, `Sim_DrawCameraY`, run on a loaded match state in a `MatchSetup`'s view (`_sim_view_width`, `_sim_view_height`, `_sim_draw_width`); stubbed: src/display.c's `SetCameraCoordinates` (its simulation half, upstream's: the whole parts set, x within 336), the pitch drawn (`DrawChunkyPitch`), the clock (`Platform_NowMs` 0), a `.SRP` loaded (`ReplayV2_Loaded` 0) |
| `src/stoppage.c` | `match_call` | stoppage time: `Stoppage_Reset`, `_Delta`, `_MinuteRoll`, `_Check`, `_Whistle`, `_DeadBall`, `_ClockOnes`, `_ClockPlus`, `_GoalMinute`, run on a loaded match state in a `MatchSetup`'s world (stubs `WorldRules_World`, `World_FirstYear`), game type (`_gameType`) and training match (`_trainingGame`); stubbed: the arcade (`_gArcadeMode` 0) and an online match (`NetplayMatch_IsLive` 0, `NetplayMatch_HostSwitches` -1) |
| `src/ai.c` | `match_call` | the computer's play: `AI_SetDirectionTowardOpponentsGoal`, `AI_Kick`, `AI_DecideWhetherToTriggerFire`, `FindClosestPlayerToBallFacing` (a sprite answered by its slot, upstream's `0xFFFFFFFF` as -1), `AI_SetControlsDirection` (whether the computer plays each game team, `_team1Computer` and `_team2Computer`, the `MatchSetup`'s), run on a loaded match state |
| `src/ball_possession.c` | `match_call` | the possession: `GetBallDestCoordinatesTable` (a table answered by its index of the 8 bound), `GetClosestNonControlledPlayerInDirection`, its play by `POSSESSION_FUNCTIONS` (`MatchFn::Possession`), `CalculateIfPlayerWinsBall`, run on a loaded match state; stubbed: an online match (`NetplayMatch_Enabled` 0), the contest log's lines |
| `src/ball_physics.c` | `match_call` | the ball's physics: `ResetBothTeamSpinTimers`, `GetPlayerPointerFromShirtNumber` (answering the record's team and place), `UpdateControllingPlayer`, `UpdateBallWithControllingGoalkeeper`, `UpdatePlayerWithBall`, `SetThrowInPlayerDestinationCoordinates`, `CalculateNextBallPosition`, `UpdateBallVariables`, `CalculateBallNextGroundXYPositions`, `ApplyBallAfterTouch`, `UpdateBall`, `DoGoalkeeperSprites`, run on a loaded match state, the pitch's ball factors set from upstream's tables by the `MatchSetup`'s pitch; `sim_state.c`'s bindings of `_topTeamInGame`, `_bottomTeamInGame` |
| `src/team_control.c` | `match_call` | a team's players: `UpdateControlledPlayer`, `UpdatePlayerBeingPassedTo` (a team by its info's code), run on a loaded match state |
| `src/match_setup.c`, `src/game_init.c`, `src/referee.c` | `match_call` | the setup's leaves (`SetBallPosition`, `ResetBothTeamsPlayerPassingKicking`, `StopAllPlayers`, `RemoveReferee`, `InitAnimatedPatterns`), the transitions by `TRANSITION_FUNCTIONS` (`MatchFn::Transition`: `InitTeamsData`, the match's, the halves' and extra time's starts and ends, the kick-off, the shoot-out's start and `NextPenalty`; who plays each team the `MatchSetup`'s, `_topTeamPtr` and `_bottomTeamPtr` the game's records; stubbed: a mod's short stoppages, kick-off team, takers and events, `ModMatch_*` 0 or nothing), the match's set-up (`MatchFn::InitGameRestoreTeams`: the teams as they kicked off the `MatchSetup`'s `kick_off`, `_topTeamSaved`, `_bottomTeamSaved` and long_bench.c's `s_kickoff` through its accessor; the pitch's type `_pitchNumberAndType`, its palettes palette_data.c's; answered: `_playerCardChance` and `_gameRandValue`; stubbed: the Jaguar's shadow, `JagGfx_PitchApplied`, and a mod's sides and kick-off, nothing) and the referee's table (`InitRefereeAnimationTable`, a table by its index of the 33: `sim_state.c`'s bindings of them), run on a loaded match state, a game style applied (`Gameplay_SetStyle`, `ApplyGameStyle`) |
| `src/fade.c` | `match_call` | the fades: the vertical blank's ticks (`MatchFn::FadeVBlank`: `FadeOutTick`, `FadeInTick`) and the waits (`FadeOutToBlack`, `FadeIn`, `FadeOutAndIn`, compiled `upstream_*`: the oracle's stubs of their names, which the other units call, run them, `FadeOutAndIn` counted), run on a loaded match state, no fade-out under way (`_fadeCommand`); the waits' vertical blank its fade ticks (`RunInt3HandlerThrottled`), their yield (`SDL_Delay`, declared by the SDL shim) nothing, the window never closed (`_quitToDos`, the oracle's storage); the palettes (`ApplyFadeStep`) stubbed |
| `src/sprites.c` | `match_call` | the draw list: `SortSprites`, `InitDisplaySprites`, `Sprite_AnimVisible`, `Sprite_WalkedOff` (a sprite by its slot of `_teamSpritesTable`), run on a loaded match state |
| `src/game_state.c` | `match_call` | the match's flow's small steps, run on a loaded match state (`Oracle::match_call`, `MatchFn`: the state loaded through `SimState_LoadPortable`, the function called, the state saved back): `ResetGoalAttempt`, `AllowStatistics`, `StatisticsOff`, `ClearSaveFlagForGoalSprites`, `BumpPlayersLastPlayedHalfAtHalfStart`, `BumpPlayersLastPlayedHalfAtHalfEnd`, `InitCurrentGoalHighlight` |
| the match engine's units (`src/ai.c` to `src/update_players.c`, as data; `src/long_bench.c`) and the career's data files they read | (linked) | the engine, linked as data until a test calls its functions (M6 #2); `long_bench.c` a unit, whether the match has a long bench set through its static `s_places`; what the engine references outside it and the oracle compiles no definition of stubbed (`ffi::engine`: the highlight ring, the pitch's tiles mirror); the oracle's earlier stubs of engine functions kept (`replaced`: `SetupPlayers`, `InitializeInGameTeamsAndStartGame`, `LongBench_LeagueMatch`, `LongBench_FrOrder`) |
| `src/sim_state.c` (with `src/sprite_data.c` as data) | `match_state` | the match state's registry: its regions (`g_simStateRegions`: names, sizes, flags, layouts' runs, `SimState_RegionPortableSize`, `SimState_LayoutError`: `Oracle::sim_regions`), its portable load and save (`SimState_LoadPortable`, `SimState_SavePortable`) with its checksum (`SimState_Hash`: `Oracle::sim_load_save`), its layout hash (`SimState_LayoutHash`); stubbed: a mod's words and whether it keeps them (`g_modMatchWords`, `ModHooks_MatchWordsUsed`) |
| `src/uefa_coef.c`, `src/uefa_access.c` | `uefa_coef` | a world's UEFA coefficients: `UefaCoef_Reset`, `_AssociationRank` and, compiled renamed `upstream_*` (the oracle's stubs of their names recording the league phase's calls), `_StageStart`, `_Result`, `_PhaseEnd`, `_Draw`, `_PotKey`, `_Club`, `_On`; the season's close (`close_season`, its ranking `s_rankC`, `s_rankN`, through the oracle's accessors); `g_uefaCoef` written from a test's state and read back around each operation (`Oracle::uefa_coef`, a `CoefSetup`); stubbed: the world's seeds (`World_UefaSeeds`), its league phases (`World_LeaguePhaseCups`), its second files (`World_FileCountry`), the title holders set, the qualifying ties' points (`uq_coef`, src/uefa_access.c's renamed, the test's into `UQ_CP`); the qualifying (`UefaQual_*`) is the career's (M7) |
| `src/career_teams.c` | `stage` | the career's side of a tournament: `DIY_AdvanceToNextCompetitionSlot` (a stage's end, through diy_competition.c's `DIY_BuildSeededBracketAndUpdateScores`, `DIY_AdjustWorldCupBracketScores`, `DIY_CopyTeamGridFromCompToDIY`, then `DIY_LoadCurrentCompetitionSlot`; the own draws' tables and the draws' scratch `_diyTeamShuffleScratch` bound), no career game (`_gameType` 0: `DIY_PostLoadCompetitionDispatch` linked, not run); stubbed: a world's stage-end hooks (`LeaguePhase_GroupsEnd`, `Conti_GroupsEnd`, `States_GroupsEnd`, `States_KnockoutEnd`: none) and the career walk's (`LeaguePhase_Showing`; `LeagueSplit_Walking` league_split.c's); its `VerifyTeamLoaded` replaced by the stub (`replaced`) |
| `src/match_sim.c` (with `src/tactics_data.c`, `src/simulation_data.c`, `src/player_data.c`, `src/career_unavailable_players.c`, `src/career_team_scalars.c` as data), `src/menus.c` | `sim`, `sim_result` | the simulation of a match nobody plays, a function at a time as M5 #8 ports it: a player's price for his place (`GetPlayerPrice`, with diy_competition.c's `CountNearnessFactor`), his match value (`UpdatePlayerPositionAndReturnRole`), the team's strength (`ComputeOldPlayerSkillForViewResult`), over a selected team's record in `_selectedTeams[0]` or the career club's in `_careerTeam` with its line-up (`_currentMatchPlayers`, `_careerNumPlayers`), the session's tactics table pointed at the test's records for each call (`_teamTacticsTable`, restored after); the engine's price tables read for `the_engine_s_tables_are_upstream_s`; a team's rank in its league (`CalcTeamPriceRankPercentOffset`, the competition in `_diyCompetitionStart`, the teams' prices the stubbed loader's), its form (`CalcTeamViewOffset`, the day's globals set), its players' status buckets (`InitPlayerRemapTableForTeam`, the stand-ins' table the test's or none, `_gameType` set); a simulated match, its extra time and its shoot-out (`CalculateViewResult`, `ExtraTimeSecondPhaseScoring`, `PenaltyShootoutScorerPair`, compiled renamed `upstream_*` and called in turn over the oracle's own sides' records, the formations' orders by src/menus.c's `InitializeTacticsPositions`, `sim_result`); stubbed: a world's computer clubs' line-ups and keeper injuries (`WorldRules_CpuLineupsBegin`, `WorldRules_CpuLineupsEnd`, `WorldRules_GkAfterSim`: none), the career's answer whether statuses apply (`ShouldApplyRandomPlayerStatusAfterSim`: the test's); the career club's form after a match upstream's own (`Career_ApplyPostMatchPlayerStatModsIfCareerTeam`, the test's `_playerFormModifiers`, a wages' divisor of 1); stubbed: the user's tactics records (`_teamTacticsUSERA` to `F`) |
| `src/career_status.c`, `src/test_rules.c` | `sim`, `sim_result` | whether a player is available (`IsPlayerInjured`), the squad's available players and goalkeepers (`GetNumberOfAvailablePlayers`, `GetNumberOfAvailableSubstitutes`; `GetNumberOfSubstitutes`, `GetNumberOfSubstitutesInSelectionList`, `GetNumberOfAvailableStartingPlayers`), under the testers' rule (`TestRules_Force`) and a training game's flag (`_trainingGame`); the countdown of a simulated match's teams' statuses (`InitInGameTeams_WithMatchParam`, compiled renamed `upstream_*`, over the oracle's own sides' records, the competition's track in `_diyCompetitionStart`, `_gameType` set); the career's updates after a match replaced by the stubs; stubbed: whether a computer club's statuses count down before a match (`WorldRules_CpuCountdown`: the kind kept, in a DIY or a preset competition), the replay rig's queries (`ReplayTest_Armed`, `ReplayTest_Running`, `Rollback_Enabled`: none), a world's computer clubs' kinds of statuses (`WorldRules_CpuOpen`, `WorldRules_CpuAny`: as the test sets them), a friendly club's long bench (`LongBench_FrOrder`, `SquadExtras_BenchRecord`: none), a world's league in zones (`LeagueSplit_ZoneFind`, `LeagueSplit_ZoneOfTeam`, `LeagueSplit_ZoneScale`: league_split.c's, of the splits a test gives), the career's globals (`_currentSeasonShowing`, `_newRandomSeedCopy`, `_isNationalSelector`, `_primaryCompetitionBuf`) and the menus' current team (`_numPlayers`, `_playerPositions`) |
| `src/fixture_rounds.c` | `tables` | a world's odd round robins as real rounds (`FixtureRounds_Install`, which World 2026-27's install calls; `FixtureRounds_Real`, each round robin's `rounds`): it writes upstream's `_fixtureSchedulePtrTable` (src/swos_amiga_ptr_imports.c), which the readers point at fixture_data.c's tables first |
| `src/swos_rules_post.c`, `src/swos_rules_cups.c`, `src/swos_rules_groups.c`, `src/swos_rules_cupd.c`, `src/swos_rules_dplay.c`, `src/swos_rules_check.c`, `src/swos_rules_gplay.c` (`src/rules/`, MIT: `src/rules/LICENSE-MIT`) | `rules_library`, `knockouts` | the rules library as upstream builds it, a file at a time as M5 #9a ports it: the season's moves (`sr_final_moves`, `sr_b_teams`) over a library state the oracle owns (zeroed, its tables, moves and wants written), a cup's clubs (`sr_cup_entrants`), parallel groups (`sr_pg_season`), the grouped cup's season end (`sr_cupd_end_reset`, `sr_cupd_keep_place`, `sr_cupd_note_arrival`) and later rounds (`sr_cupd_make`, its buffer filled first so a side it did not write shows); the fixed tiers' brackets (`sr_italy`, a season of the career club's results, `sr_out_held`, `sr_playoff_held`) and the checks (`sr_league_check`, `sr_spec_check`, the error's field read as a string); the knockouts (`sr_knockouts`) over seasons one after another on one state, the stage bank, promedio history and SEASON WINNERS page kept between them, the host's callbacks answering from the season's tables, then the career club's contests on that state (`sr_club_playoff`, `sr_contest_entrants`, `sr_contest_seed`, `sr_contest_tie`), a play-off's bytes and a group contest's shape (`sr_spec_at`, `sr_group_shape_of`) (`knockouts`); the season's check (`sr_season_check`); each unit's own copy of the library's types built from one setup (`league!`, `state!`, `tables!`) |
| `src/rnc.c` | `unpack` | upstream's RNC decoders (`RncDecompressV1`, `RncDecompressV2`), for World 2026-27's packed pool: the header is checked in Rust (signature, method, sizes against the file), the stream is trusted (the checksum-pinned download's) |
| `src/dos_gameplay.c` | `style` | `Gameplay_SetStyle`, `ApplyGameStyle`, and everything they set: the style's flags, frame rate and name, the formations selected (the stub of `TacticsData_SelectRelease` records it), the keepers', ball's and timers' constants, the movement scale; the tweaks `Tweaks_On` reports (stubbed) |

## Tests

`just test_oracle` (256 cases a property, strict) and `just test_oracle_long` (20,000), after
`just upstream_fetch`. Each port's crate is checked against the C it ports:

- `tests/rng.rs`, `openswos_rng`: the same table; random sequences of draws, reseeds, fixed
  values, saves and restores give the same values and states on both sides; the save that
  fills the stack halts both (the halt unwinding back through the C); the lock resets it
  all.
- `tests/table.rs`, `openswos_core::competition::table`: random tables in up to 4 groups,
  small counts and two-letter names (ties down to the names' bytes, prefixes), counts across
  the word (goal differences that wrap), ordered as `DIY_SortLeagueTableByStandings` orders
  them.
- `tests/draw.rs`, `openswos_core::competition::{draw, value}`: any team's average price,
  the selected teams' average (up to the 160 the oracle holds, past the word's sign), any
  competition's strength; from any state of the second generator, every shuffle (an
  order past 256 places, the grid's pairs, a league's places, a tournament's teams) and the
  seeded draw (random prices, ties included, in groups or quarters) give the same order and
  leave the same state.
- `tests/running.rs`, `openswos_core::competition::running`: any image, every field the
  port reads (both views of each union, every array's elements, the standings rows, a split
  league's state over the rows from 32 on) is the one the C struct reads: the port's offsets
  are the compiler's.
- `tests/league.rs`, `openswos_core::competition::league`: from any image, any division of a
  league's record or a type-0 cup's of 1 to 64 clubs (random fields and names, national or
  not, continental or not, any pitch, any teams' prices, any state of the second generator,
  the world's splits random: of its division, with its own cycles only or one or two stages,
  their weeks or not, and of others), started alike byte for byte (the C's name pointer
  aside), and an odd division without real rounds refused as upstream halts; every division of World 1996-97's leagues upstream compiles (each country table's,
  each career cup played as a league from its record and from its copy), resolved from the
  committed package (`WorldDivision`: the names, the adjective, the classes), started as
  upstream starts its compiled record with its own tables.
- `tests/tournament.rs`, `openswos_core::competition::tournament`: any image, every field
  the port reads is the one the C struct reads (the header checked as `tests/running.rs`
  checks it, `tests/header/mod.rs`); from any state the reset writes the same bytes; from any
  state of valid stages (random counts, groups, plays, legs and penalties, any months, teams
  and prices), the stages are counted alike, both images after compared; from any images,
  any tournament's record (random ids, the own draws' as often as the rest, the seeds' order
  and the seeded draw each on half the time, groups or a knockout first, seeds among the
  state's teams), started alike, both images byte for byte (the name pointers aside), odd
  groups refused as upstream halts, cases the port refuses (where upstream runs past its
  memory) not run; every tournament of World 1996-97 (the career's eleven from their
  records and copies, the World Cup, the European Championships, the Copa from the JSON:
  25), resolved from the committed package (`WorldTournament`), the state's teams its seeds
  backwards, started alike.
- `tests/sim.rs`, `openswos_core::sim` (M5 #8a): the engine's tables are upstream's compiled
  ones; any team record, every field the port reads is the one the C struct reads; from any
  team (a selected team's record or the career club's and its line-up), any tactics (spots
  past the grid now and then, a time in four the players following the ball) and any status
  rules, a player's price for his place, his match value and the team's strength alike, the
  record after byte for byte; any nearness and any availability alike; England's 93 teams
  (`assets/TEAM/TEAM.008`), as selected teams and as the career club, their values and
  strengths alike with upstream's compiled tactics.
- `tests/sim_status.rs`, `openswos_core::sim`'s standing, form and statuses (M5 #8b): any
  league (its teams and places mostly the league's), team and prices, the rank alike, a team
  not in its league refused as upstream halts (0x6006); any record and day, the form; any
  team, mode and rules, its available players and goalkeepers; any team, stand-ins' table or
  none, game, computer statuses and second generator (pinned at the odds' edges now and then,
  the squads mostly fit, a keeper last of the eleven now and then), the status buckets and the
  generator after; England's 93 teams too. What it shares with `tests/sim.rs` is
  `tests/sim_setup/mod.rs`.
- `tests/sim_result.rs`, `openswos_core::sim`'s simulated result (M5 #8c): any tactics'
  formations' defensive orders (`InitializeTacticsPositions`); from any league, two sides
  (selected teams or the career club, mostly clean, now and then any), any setup, tactics,
  rules, game, computer statuses, career's answers, day and second generator (pinned now and
  then), a match (`upstream_CalculateViewResult`), its extra time and its shoot-out alike, the
  records after byte for byte, the scorers and the generator; a side not in its league as
  upstream halts (0x6006); England's 19 pairs of teams over 32 seeds each. The countdown
  before a simulated match (M5 #8d, `upstream_InitInGameTeams_WithMatchParam`): from any two
  sides (either the career club), track, training game, game, computer statuses and second
  generator (pinned now and then), both records and the generator after alike, cases the
  port refuses (a line-up place naming no record) not run.
- The competitions simulated to their end (M5 #8d): every division of World 1996-97's
  country leagues (88, `tests/play.rs`), every knockout (62, `tests/cup.rs`) and every
  tournament (25, `tests/stages.rs`) started alike, then played through by
  `openswos_core::sim::Simulation` on one side and upstream's simulation on the other
  (`Oracle::set_simulation`, no result given): England's real teams cycled as the squads,
  numbered by a tournament's own teams (`assign_teams`), a career club among a league's and a
  cup's teams, the session varied by competition (the kind of game, the computer clubs'
  statuses, whether statuses apply, the day); after each match the competition, the
  tournament's state, every squad and the second generator alike, and the parts of a tie
  asked. What they share is `tests/simulated/mod.rs` (and the given results' source of the
  competitions' checks, `tests/given/mod.rs`).
- `tests/stages.rs`, `openswos_core::competition::tournament::next_stage`: tournaments played
  through as the career plays them, every match (the league's and the cup's play, their
  results given), every stage's end and every next stage (`DIY_AdvanceToNextCompetitionSlot`,
  `Oracle::next_stage`, the draws' scratch filled first so an order read from it shows)
  alike, both images byte for byte (the name pointers aside) and the second generators;
  random tournaments (`tournament()`: stages that mostly follow each other, noise now and
  then, the own draws' ids among them; at some stage ends the teams through made 1 and the
  next bracket doubled on both sides), steps the port refuses (where upstream runs past its
  memory) not run, the World Cup's missing pattern matched with upstream's halt (0x8034);
  every tournament of World 1996-97 (25) played through to its end. What it shares with
  `tests/tournament.rs` (the records, the teams, World 1996-97's tournaments started on both
  sides) is `tests/tournaments/mod.rs`.
- `tests/play.rs`, `openswos_core::competition::league`'s play: from any league under way
  (random groups, places, rows of selected teams or the career club, progress and counts,
  the European Championships' own round robin among them, any tournament's state, any teams'
  names), a match's result recorded alike, both images byte for byte; any table's qualifiers
  and season's moves alike (the moves counted in the scratch by the teams' global numbers);
  every division of World 1996-97's country leagues (88), started as upstream starts its
  compiled record, played through its season alike, match by match, then its moves.
- `tests/split.rs`, `openswos_core::competition::league::split`'s play: a split division of
  2 to 32 clubs (past 24, no round robin: its split plays every day), its split random (its
  stages and their points rules, places, members, matrices, weeks; days before within the
  engine's season, empty days among those after; other splits before it), started by the
  port, the state upstream keeps outside the competition random, then played (each match's
  result given) or walked as the career calendar walks a season (its fixture and progress
  alone) through the season on both sides, the image and the statics compared after each
  match, and every league's stage tables and the stage knockout due with them, and the zones
  as the career judges its club on the image (each place, record code, club and count); World
  2026-27's
  split divisions (upstream's own 38 tables, decoded): each of a stage (34, its odd one aside)
  played and walked alike.
- `tests/league_phase_play.rs`, the league phase in the engine: World 2026-27's three European
  cups' records (four pots, six pots) played through as the career plays them, the clubs'
  countries few or many, the coefficients kept or not, pot keys given, the prizes paid or not:
  the start (the matchdays, the pots, the draw), every match (the pairs, the away figures, the
  disciplinary points drawn by the second generator, the table), the stage's end (the final
  table, the play-off ties, the round of 16's seeds), the knockouts drawn in their order and
  played to the final, both images, the second generators and the calls out alike at every
  step.
- `tests/uefa_coef.rs`, `openswos_core::competition::uefa_coef`: random seeds (or none), a
  world with league phases or not, World 2026-27's second team files; a fresh state or a
  random one (up to the 1024 clubs); runs of operations (a league phase's clubs drawn,
  results, its end, knockouts drawn, pot keys, a club's coefficient, an association's rank,
  the season's close with random holders and qualifying points, a reset), each answer and
  the whole state alike after each.
- `tests/display.rs`, `openswos_core::match_engine::display`: the draw list sorted (any count,
  wrapping ones included; its entries sprites, depths often equal), built from at most 78
  visible sprites; the animation gate's sprites; a player walked off (the leaving states and
  others, near his exit point or not).
- `tests/result_clock.rs`, `game_state`'s result panel and clock: the panel at each timer's
  start, counted down and hidden, in several views up to wider than the HUD's box (the first
  team's name's width drawn: `MatchSetup::team1_name_width`); the
  clock at the halves', the game's and extra time's minutes, the last minute's play-on, the
  winners, away goals, extra time and the shoot-out, both views' clocks.
- `tests/adverts.rs`, `adverts`: the adverts reset, shown, hidden and their frame (training, in
  play, the camera's sight's edge, after a goal, the keeper holding the ball, full time, the
  draws at the chance's and the picks' edges, the slide's lines and pause), the corner flags by
  the camera in three views, the spinning S held or turned, the player indicator about the S's
  lower place, a draw one pixel wider than the Amiga's.
- `tests/player_name.rs`, `hud`'s name: every corner and one past them, the result up or not,
  the scorer and the booked player blinking, the last player before the goalkeeper, the last
  player who played the ball in play and out of it (his team with the ball or not, its
  controlled player or none), the nobody's-ball counters at their edges, the name tables'
  ordinals (a long bench's substitutes' and past them), the players' ordinals about the tables'
  edges, both releases' views, views up to wider than the HUD's box, the camera across the
  pitch. The oracle's `Platform_RequestScreenshot` does nothing.
- `tests/keys.rs`, `keys`, `match_step`: every key's command and keys of none in the flags' and
  the game's states the guards read; the match left by either game team (humans or none, played
  or not, the walk-out's goals over the session's formations, which the oracle's call reckons as
  upstream's menus do); the keyboard's queue read (`MatchSetup::keys`, `Oracle::key_queue`); the
  bench's button and keys pressed, held and deferred; the clock and the frame's ticks. The
  oracle's `FadeOutAndIn` counts its fades and runs upstream's, `EscConfirm_Wanted` says no, and
  `_custom` is its own storage.
- `tests/frame.rs`, `game_loop`: a match kicked off on a random state from random teams (a long
  bench or not, any game's length, training or not, both releases), then up to 24 frames of
  random sticks, fire, bench buttons and keys, an event set at one of them (the pause, the
  statistics up, an instant replay under way, the game's end); each frame run from our state on
  both sides (`MatchFn::Step`: netplay's frame step, the highlights asked for set:
  `MatchSetup::go_into_highlights`), the state (the HUD sprites' places too), the frame's result,
  the cues, the keyboard's queue and the .HIL's scenes alike; an instant replay asked for played
  through inside its frame, upstream's. A case stops once a player, the ball or the referee leaves
  the span upstream's deltas are defined in. The frame's pause is held once its keys are read (the
  oracle's `Platform_VBlank` unwinds outside a replay: `STEP_PAUSED`); the frame's drawing,
  recorder, mods, arcade, the replay's drawing hooks and the highlights' playback (its end's
  flags cleared) are the oracle's stubs'.
- `tests/kits.rs`, `kits`: two team files' kits (every pattern, colours mostly the eleven,
  look-alike stripes, one-colour kits, the same kit twice), chosen or not (`MatchFn::Kits`:
  `SetTeamSecondaryColors`, `SetInGameTeamsPrimaryColors`, `SetInGameTeamsFirstKits`).
- `tests/team_set_up.rs`, `team_set_up`: a player's in-game record from a random file record at
  any place (`MatchFn::InGamePlayer`: his short name, faces, position, cards, injuries, whether
  he may play by the track, a training match, the testers' rule and the bench), his full name and
  second face (`MatchFn::PlayerNameAndFace`), and a whole team from a random team file
  (`MatchFn::InGameTeam`, `MatchSetup::team_build`: a random line-up and tactics, the picks, the
  menus' current team or another, a training game, equal teams or a career's); the team is found
  by its number as the menus' current team (`GetPlayerAtIndex` reads `_playerPositions`), a long
  bench's places (`LongBench_InitPlace`) the oracle's halting stub's.
- `tests/start.rs`, `start`: the match's start from two random team files (`MatchFn::StartMatch`,
  `MatchSetup::start_build`: upstream's `InitializeInGameTeamsAndStartGame`, renamed
  `upstream_*`, up to its match's sequence, which the oracle's `ShowMatchSequence` stub plays as
  `StartMatchSequence` does to `InitGameSaveTeams` and unwinds): the kits chosen or not, the
  picks, a training game's names, the selected teams and equal teams, the pitch by month, drawn
  or chosen, the substitutes, the track, the game's type and length, a friendly, a training
  game, the testers' rule, the value's mode, the sticks held; the state, the answers, the teams
  as they kicked off (`Oracle::kick_off_teams`) and the files after (`Oracle::form_teams`) alike.
  The stadium's menu, the music, the kits' screen (`Uniform_Kits`: the files' kits, chosen as
  the case says), the pitch's file (`LoadPitchMap`: the state's fans) and its pictures
  (`FixupAndColorPitchFile`: its simulation half kept) are the oracle's stubs'; the team loader
  finds the form's teams by their numbers.
- `tests/after_match.rs`, `after_match`: each step of the match's end on two random team files
  from the random in-game teams (`MatchFn::AfterMatch`, `MatchSetup::end_build`): the countdown
  (`InitInGameTeams_PlayerControlled`), the goals into a column, the injuries, the cards; the
  players' record indices, substitutions, injuries, cards and goals drawn; a computer club's
  statuses kept or not (`WorldRules_CpuOpen`'s stub), the cards drawn or not
  (`ShouldApplyRandomPlayerStatusAfterSim`'s), every game type, a training game, a recording's
  fixed value; the state and the files after (`Oracle::form_teams`) alike.
- `tests/whole_match.rs`, the Level-2 whole-match differential: a whole match from two random
  team files on both sides, each on its own (`MatchFn::WholeMatch`: `StartMatch`'s start, its
  match's sequence played through `InitGameRestoreTeams` and upstream's `GameLoop`, each frame
  stepped by the script set with `Oracle::set_match_script` through the recording rig's hooks
  `ReplayTest_FrameStart`, `ReplayTest_FrameEnd`, the oracle's: its input applied, its ticks
  advanced, its state kept after its end, read with `Oracle::played_frames`); ours started with
  `start` and `Match::kick_off`, then stepped; every frame's states alike. The match's end
  (`ModMatch_Ended`'s stub) and the script played out unwind; the menus after it, the
  recorder, the audio and the netplay calls are stubs'.
- `tests/career_state.rs`, the career's state: random values of every field of upstream's save's
  scalar table (`s_career_scalars`, through the `save_format_json.c` unit's statics: each field
  set and read by name where the table says it lies, in its order, a string cut as its loader
  cuts it; `Oracle::set_career_scalars`, `career_scalars`) and of the club's record
  (`_careerTeam`), set in upstream's globals and read back as `core::career::state::CareerState`,
  loaded again and read back as themselves; the markets' records (a pool of 432 or more, five
  offers, queues of 5 to 20) set and read back as themselves (`Oracle::set_career_markets`,
  `career_markets`); the career's contests' copies (each's team list of its template's length,
  the two copies' team counts) set and read back as themselves (`Oracle::set_career_contests`,
  `career_contests`: the copies made from their templates, as a career's start does). The
  career's storage files are data units; the globals the oracle's stubs
  already hold are `replaced` (weak).
- `tests/career_calendar.rs`, the career's calendar: a random calendar (entries of a few matches,
  keys mostly in order, flags and counts random, the current one any), one call on both sides:
  room for an entry, a random league's, cup's or tournament's entries (a career's game or a
  season's), an entry's and an element's offsets, the finished flag, the next day (its season's
  end and record now and then), a slot's entries retired (`Oracle::calendar_call`, the buffer
  whole: `set_calendar`, `calendar`): the offset, the buffer and the career after alike, each
  halt alike.
- `tests/career_bid.rs`, the club's bids: a random career (its markets holding some of the selling
  club's players, its tries, the month and the seeds), random bids (one or two wanted, none to two
  offered, the cash about the values): `EvaluateTransferOfferNegotiation` (`Oracle::career_bid`:
  the bid set in `_offerOrdinals`, the verdict read from `_teamWillingToSellOrExchange`, its
  screen `_playerTransferMenu` the oracle's) alike, the chairman's message, the career and the
  generator after.
- `tests/career_europe.rs`, the European cups' qualification set up: random seed groups'
  orders (upstream's, through its seed tables' pointers, `Oracle::set_european_seeds`), clubs,
  jobs accepted and national managers, the second generator: `Career_PrepareEuropeanCupQualificationState`
  (`Oracle::career_prepare_qualification`) alike: each cup's countries and qualified, the
  groups' orders and the generator after.
- `tests/career_auto_advance.rs`, the career's competitions advanced: every division of World
  1996-97's leagues started as upstream starts its compiled records, advanced twice on both sides
  as a loaded career's (what runs and the calendar varied by division), its matches simulated:
  `Career_AutoAdvanceLeagueFixtures` (`Oracle::auto_advance`; the DIY menus' launchers the
  oracle's stubs, `ShowDiyLeaguesTournamentMenu` sorting the league's table as upstream's does,
  both recording the menus shown) alike: the competition, the tournament's state, the menus, the
  career's last matches and simulated flag, the squads and the generator.
- `tests/career_copa.rs`, the Copa Libertadores: random sequences of countries (the Copa's,
  again, others; a team in the pool already), each its grid's champion and runner-up:
  `Career_PrepareCopaLibertadoresQualificationState`,
  `Career_ProcessCompetitionForCopaLibertadoresQualification` and the counts
  (`Oracle::copa_qualify`) alike, each halt; its slot (`Oracle::update_copa`), the career's own
  every other case. Every test binary's first lock installs the tournaments upstream's loader
  appends to the career index (`ffi::appended`: the Copa, from the checkout's
  `bin/data_json`), as the game does.
- `tests/career_european_slots.rs`, the European cups' slots at the season's end: each cup's
  career copy of World 1996-97 advanced on both sides, its list the record's seeds turned by the
  case (their files synthetic), the club outside or among its teams:
  `Career_UpdateEuroCupCompetitionSlot`, `…CupWinnersCup…`, `…UefaCup…`
  (`Oracle::update_european_slot`) alike, every other case the cup the career's own (its slot
  prepared on ours, `_quaternaryCompetitionPtr` its copy). The season end's
  tests share `tests/season_harness` (World 1996-97, the synthetic files, the career set on both
  sides, ours played, each side compared).
- `tests/career_national_qualifiers.rs`, a national coach's finals' qualifiers: World 1996-97's
  championship and World Cup qualifiers (upstream's lists of copies and places, the two counts
  the career keeps), their copies' lists synthetic national teams turned case by case, the
  seasons' flags varied: `Career_UpdateEuropeanChampionshipCompetitions`,
  `Career_UpdateWorldCupCompetitions` (`Oracle::update_national`) alike: the finals' copies'
  lists in the career, the competition, the tournament's state, the menus; now and then a
  group or a region's tournament the career's own (its slot prepared on ours).
- `tests/career_own_season_end.rs`, the career's own competitions at a season's end: the club's
  country of World 1996-97 ended on both sides, its own competitions' slots prepared on ours as
  a season leaves them (each advanced from its record, its image in its slot, the club's
  division's selection parked; `season_harness::play_prepared`): England with the club in each
  division (its play-off its own, the manager sacked now and then), countries whose cups the
  club plays (Japan's league cup among them): `Career_ProcessCompetitionForNextSeason` with the
  career's pointers set (`Oracle::end_country`'s `OwnRecords`) alike.
- `tests/career_parked_slots.rs`, the parked selection and the slots: random selections, parked
  teams (`Oracle::set_parked_teams`, `Career_ParkedTeams`' buffer) and counts:
  `SaveSelectedTeams`, `RestoreSelectedTeams` (`Oracle::park_selected_teams`) alike, each halt;
  random slots of each type, competitions and states: `Career_LoadCompetitionSlotStateFromBuffer`,
  `Career_StoreCompetitionSlotStateToBuffer` (`Oracle::slot_call`) alike.
- `tests/career_season_end.rs`, a country's season end: each country of World 1996-97's
  advanced on both sides from synthetic team files of its league's divisions (the listed cups'
  files besides), the career club outside or in its league, stale qualified teams' caches:
  `Career_ProcessCompetitionForNextSeason` (`Oracle::end_country`; the career's competitions'
  pointers none; the world components' hooks the oracle's no-ops, `ModHooks_CompetitionFinished`
  recorded) alike: the last competition, the tournament's state, the menus, the caches, the
  scratch, the finishes told, the career and the second generator; an unbalanced scratch's
  halt.
- `tests/career_season_record.rs`, the manager's record of the season shown: a random career at
  a season's end (the trophies' test's slots and competitions in play, `tests/class_harness`'s
  ids and classes; the club's players' goals often alike, their names ended; the record's 40
  rows random, their lines named or not; a world's components' answers random, the oracle's
  stubs': `SuperCup_RecordLine`, `WorldPlayoff_TitleWon`, `LeaguePhase_IsCup`,
  `Conti_TrophyBit`), a career's game or a season's: `Career_FillCurrentSeasonInfo`
  (`Oracle::fill_season_record`) alike, each halt alike; a promotion or a relegation stored
  (`Career_StorePromotionRelegationInSeasonInfo`) and a job offer accepted (`AcceptJobOffer`, a
  new one or a shown one) alike. The career's harness sets and reads the rows
  (`Oracle::set_season_records`, `season_records`: as many as the last set, the lines' names
  each a pointer at its own copy).
- `tests/career_season_update.rs`, the season's update: World 1996-97's whole season update
  on both sides (`Oracle::update_season`: `Career_AdvanceToNextSeason_UpdateCompetitions`),
  every season country's synthetic team file (its league's divisions, as many clubs more as its
  numbering's slots hold), the European cups' copies listing last season's clubs (each cup its
  own), the Copa's its countries', the finals' qualifiers national teams, the season shown a
  career's (its matches' day of it); a club coach of England (last season's animations due), of
  Brazil (teams in the pool), of England its league its own, a national coach outside a finals'
  season and in one, an African one in it: the last competition, the
  tournament's state, the menus, the caches, the seed groups' orders, the scratch, the finishes
  told, the career and the second generator alike. The season harness compares a career's
  generator scalars as ours' generator (the save writes them from it).
- `tests/career_season_scratch.rs`, the season end's divisions' scratch: a random competition
  under way (its league's table of the career's teams, its cup's grid, ties and teams), a random
  scratch around the loaded file's numbers, a file loaded or none, a country over two files now
  and then (`World_SecondFile` answers the test's second files while World 2026-27's tables are
  off), random weights: `DIY_UpdatePromotionRelegationScratchCounts`,
  `DIY_ApplyPromotionRelegationWeightsToScratch`, `DIY_ValidateLeagueScratchBuffer`,
  `DIY_CopyCompetitionTeamIndexTable`, `DIY_LoadLeagueScratchFromTable`,
  `DIY_SaveLeagueScratchToTable` (`Oracle::scratch_call`) alike: the competition, the scratch,
  the indices gathered and the career after, each halt.
- `tests/career_entrant_caches.rs`, the qualified teams' caches: a random competition under way
  (its league's order and teams, its cup's grid, results and teams, held by the career mostly),
  random entrants: `DIY_CachePrimaryQualifiedTeamsGrid`, `…Secondary…`, `…Tertiary…`,
  `Career_Copy…TeamGridAndTitleHolder` (`Oracle::cache_entrants`) alike: the entrants and the
  competition after, each halt.
- `tests/career_european_entries.rs`, the European cups' entrants: a random qualification under
  way (`Oracle::set_european_qualification`: each cup's eligible countries, its entrants so far in
  its copy's list, the lists' pointers), random qualified teams' records, their numbers and the
  title holders (`Oracle::set_european_entrants`), the transfer market's pool, a country, the
  second generator: `Career_ProcessCompetitionForEuropeanCupQualification` and
  `Career_DrawEuropeanCupTeamsAndCopyGrids` (`Oracle::career_european_entrants`; a classic world's
  knockouts and the other confederations' cups none: `WorldEurope_Active`, `WorldEurope_Places`,
  `Conti_Country` the oracle's stubs) alike: each halt, the qualification, the holders, the
  generator and the career after.
- `tests/career_from_record.rs`, a competition advanced from its record: each World 1996-97
  knockout of the country tables and the career contests, each career tournament (but those
  whose lists their seasons fill) and each country league's division, its teams selected from
  synthetic team files (England's real records renumbered), what runs varied, its matches
  simulated: `Career_AutoAdvanceCupCompetitionFromRecord`, `…LeagueCompetitionFromRecord`,
  `Career_AutoAdvanceInternationalCompetitionFixtures` (`Oracle::advance_from_record`; upstream's
  `VerifyTeamLoaded` the career's held teams', `upstream_VerifyTeamLoaded`) alike: the competition,
  the state, the menus, the generator and the career after.
- `tests/career_init_teams.rs`, a competition's teams readied: random selected teams, clubs,
  loaded careers, clubs staying in their old clubs: `InitTeams` (`Oracle::career_init_teams`)
  alike: the career after.
- `tests/career_national_season.rs`, a national coach's season set up: upstream's regions'
  lists, groups, contests' records and national teams as the world's
  (`Oracle::national_season_tables`, `Oracle::career_contest_templates`), random national teams'
  files (`Oracle::set_world_team_files`), coaches, hosts, seasons' kinds, contests and both
  generators: `Career_SetCupPickList_ForSelectedRegion` (`Oracle::career_national_season`; a
  classic world's groups none, `World_Nationals` the oracle's stub) alike: the tour's region,
  each halt, the generators and the career after (the contests' lists and counts, the season's
  competitions, `_careerCupPickList` by the save's ids in the career harness).
- `tests/career_selection.rs`, a competition's teams selected: random records' specs (listed
  teams, a division's, a cup's or a tournament's drawn), team files, selected teams, transfer
  markets, clubs, games and generators: `Career_InitCompetitionTeamSelection_Dispatch`
  (`Oracle::select_competition_teams`, the regions' weights `Oracle::region_weights`) alike: the
  competition's lists, each halt, the generator and the career after.
- `tests/career_season_review.rs`, the season's review: a random career at a season's end (its
  slots `slot_harness`'s, the competitions in play by upstream's ids, a national manager now and
  then, his nationality, trophies, review), random params, the stage titles
  (`WorldPlayoff_StageWins`, the oracle's stub): `SeasonFinished_ComputeSeasonReview`,
  `ShowChairmanOpinionAboutTheSeason`, `Career_UpdateLastNationalityCall`
  (`Oracle::career_review`; the in-play pointers as the trophies' call sets them; src/career_season.c
  compiled, its `BeginContractNegotiationSequence` the oracle's) alike.
- `tests/career_job_offer.rs`, a job offer made: a random career (its league's slot a random
  competition, `slot_harness`, the stubbed loader giving its teams; its selected teams those
  teams, most of the club's country; the transfer market's; its queues, seasons, sacking, calls,
  board, reputation and phase; a national manager now and then), random params, both
  generators: `Career_MaybeGenerateJobOffer` (`Oracle::career_job_offer`; upstream's national
  teams and hiring masks read, `Oracle::national_jobs`; the clubs outside their leagues
  tabulated) alike, each halt, the career and the generators after.
- `tests/career_job_offers.rs`, the job offers' queues: random queues of new and shown offers
  (clubs held or in a world file, names set, unset or without an end, funds some or none),
  random params and calls (`Oracle::career_job_offers`: src/job_offers.c's queue functions)
  alike: the answer, the career and the second generator after.
- `tests/career_transfer.rs`, buying and selling: a random career (the club's records, players,
  line-up, transfer list, offers, slots and money), its selected teams and the transfer market's,
  a world file of the club's country holding others, the markets and a pool; the other club held
  or only in its file: `Career_RemovePlayerFromTeamInternal`,
  `Career_ConvertPlayerToTrialistFromName`, `Career_RemovePlayerAndAddAsTrialist`,
  `Career_TransferPlayerAndAddReplacedToMarketPool`, `Career_AcceptOffer_SellPlayer`,
  `Career_AcceptOffer_BuyPlayer` (`Oracle::career_transfer`: the deal set in `_offerOrdinals`;
  `SquadExtras_Bought`, `CpuRepl_AfterSale`, `ModHooks_PlayerMoved` the oracle's stubs, heard)
  alike: the messages, the world's calls, each halt, the career and the second generator after.
- `tests/career_team_file.rs`, the world's team files: random held teams, world files of two
  countries (`Oracle::set_world_team_files`: `DataJson_LoadTeamFileForCountry` and
  `World_GlobalBase`, the oracle's stubs, serving them and World 1996-97's first global numbers),
  a file loaded or not, a pool, both games: `GetTeamPointer`, `LoadTeamFile`, `GetPlayerAtIndex`
  (`Oracle::career_team_lookup`; `GetPlayer` the oracle's) alike, the team reached, the player's
  record and the career after (the harness sets and reads the file loaded: `_teamFileBuffer`,
  `_lastLoadedExtNumber`, `_teamsLoaded`).
- `tests/career_pool.rs`, the career pool: a random pool (its players mostly of a few teams',
  placed within a team's, of few phases; its count and those pending now and then past them),
  random selected teams of those few, the view's phase, a season's game now and then; a player
  added, a team's record patched, the selected teams given the pool's players (all, the settled,
  the pending of random phases; a file loaded now and then, which a player added marks stale):
  `AddCareerPoolPlayer`…`DIY_AdvanceFixtureIndex` (`Oracle::career_pool`) alike, the career and
  the record patched after.
- `tests/career_board.rs`, the board's confidence: a random career (its league's slot a random
  competition of the club's, its expected rank, history, trophies' score and flags, division; a
  national team's manager now and then): the confidence, the trophies' score updated, the history
  moved on (`Oracle::career_board`), each's return, the career after and each halt alike.
- `tests/career_chairman.rs`, the chairman: a random career (its league's slot a random
  competition of the club's, its warnings on or off, its places; the other slots in play or not,
  finished or not; the warnings' states and cooldowns, the balance, the expected rank, the
  month and the job offers' bias, the divisor, a lost match, a slot updated; a national manager
  now and then; the review and the trophies), the generators at random states, the tick random:
  the contract not renewed and the warnings after a match alike (`Oracle::career_chairman`: the
  messages shown, `ShowChairmanMessage` the oracle's stub), the career and the generators after.
- `tests/career_finances.rs`, the career's money: random balances (near their most, near zero,
  any), weekly wages and running costs, bills, club statuses, season's totals and key cache
  entries (mostly within the cache, the week near the last one charged), the balance clamped,
  the overdraft's warning lifted, the week's deductions and the season's totals committed (their
  flag now and then set) on both sides (`Oracle::call_career`; a world's weekly income
  `WorldFinance_Charge` and its period's start `WorldFinance_PeriodStart`, the oracle's stubs,
  crediting a random amount each time, counted); the career after alike
  (`Oracle::set_career_season`, `career_season`: the totals the save leaves).
- `tests/competition_place.rs`, a team's place and its dearer teams: a random league, cup or
  tournament (coherent: its teams, order, grid, bracket, stages and current stage's competition;
  now and then wild), in a slot buffer of the oracle's or as the working tournament
  (`_diyFileBufferCopy`, `_diyCompetitionStart`), its teams' records the stubbed loader's
  (`Oracle::find_team_in_competition`, `dearer_teams`): the place or the halt, what the search
  leaves (`_diyFoundTeamIndex`, `_diyCompHasGroupStage`), the dearer teams alike.
- `tests/career_form.rs`, the form after a match: a random club (trialists, reserves, in form or
  not; its modifiers, wages, line-up random), random stand-ins and world facts, the first
  generator at a random state: a player's form after a match and the line-up's
  (`Oracle::career_form`), the career and the generator after alike.
- `tests/career_gate.rs`, the match's money: a random match of the career club's (its
  competition's type word, type, groups, teams, rounds, legs, crowd and league places mostly
  coherent; the tournament's stage; the club home, away or neither), a random career's money and
  random gate params (by upstream's loader), a world's gate saturating or not
  (`Oracle::career_match_money`: `UpdateCareerFinancesAfterMatch` on the oracle's competition
  and side buffers, `WorldFinance_On` and `Ffp_Gate` the oracle's stubs): the career after alike,
  the gates counted, the receipts' index and the gate's factor upstream leaves (`_ballSpeed`,
  `_gateReceiptsFactor`), each halt.
- `tests/career_season_money.rs`, the season's money: a random career at a season's start (its
  four slots random competitions of the club's, `slot_harness`, each in play or not through the
  slot pointers; its wages, divisor, balances, bonuses, division and expected rank random; the
  club's and the other teams' records random) and random value and running costs params: the
  season's financials and the starting balance (the second generator at a random state, which
  the save's scalars hold) alike, each halt alike (`Oracle::career_season_finances`,
  `career_starting_balance`).
- `tests/career_squad.rs`, the squad's statuses: a random career (the current and the secondary
  competitions random ids or none; their slots' match started and the club involved or not; a
  national manager now and then; the club's line-up, statuses and unavailable players' tables
  random): the major tournament's slot, what it allows, the unavailable players' list and the
  buckets cleared (`Oracle::career_squad`; `ShouldApplyRandomPlayerStatusAfterSim`'s stub given
  ours), what each returns and the career after alike.
- `tests/career_teams.rs`, the career's teams: random selected, market's and current teams (their
  numbers a few, repeating), the club's, the counts mostly all: the team the cache holds
  (`Oracle::career_cached_team`: `CareerTeams_FindInCache`) and the market's
  (`career_tmd_team`: `findTeamInTmdBuffer`, a static's address) alike; the teams set and read
  back as themselves (`set_career_teams`, `career_teams`).
- `tests/career_trophies.rs`, the season's trophies and the reputation: a random career at a
  season's end (its four slots random competitions of the club's, each won or not; the
  competitions in play random ids of upstream's or none, their classes as `comp_identity.h`
  says; a national manager now and then, his tournaments' flags and hosts; the European cups'
  slot index and another confederation's trophy tier, `Conti_TrophyTier` the oracle's stub's):
  `UpdateBoardConfidenceModifiers` and `UpdateCareerReputationBonuses` alike
  (`Oracle::career_trophies`: the in-play pointers at records of those ids); a focused property of
  a national manager in a qualifier's grouped table, the club about its qualifying places.
- `tests/career_wages.rs`, the career club's wages: the career's tables as upstream's
  (`Oracle::career_tables`); a random club (prices mostly within the steps, trialists and
  reserves, random modifiers, wages, line-up and players, the wages' divisor), random wage
  params (by upstream's loader) and random world facts of each record (`Oracle::set_wage_facts`:
  the stubs of `SquadExtras_IsOwnExtra` and `BTeam_CalledKind`): a player's form, value and base
  (`Oracle::career_player_value`), his wage reckoned or removed (`CareerFn::UpdateWage`,
  `RemoveWage`), the career after alike. The oracle's `GetPlayer` gives, as upstream's, the
  menus' current team's records for `_currentTeamNumber`, the career club's for
  `_selTeamNumber`.
- `tests/career_market_fill.rs`, the markets' fills and updates: a random career (its selected
  teams, its lists of their players and the pool's, the backlogs, the foreign pool some of the
  transfer pool's, the pool loaded: `_poolplyrLoaded`, its buffer `_sfxInsBankBacking`), random
  params, a career's game or a season's: `FillCareerTeamPlayers`, `UpdateHomeMarketPlayers`,
  `LoadPoolplyrDat`, `FindPoolplyrDatPlayer`, `AddRandomForeignMarketPlayer`,
  `FillForeignMarketPlayers`, `UpdateForeignMarketPlayers` (`Oracle::career_market_fill`; the
  pool's file never read: `LoadFileEx`, `swos_data_exists`, `World_Tag` the oracle's stubs,
  unreached) alike, what each finds, the career and the generator after.
- `tests/career_match_stats.rs`, the career after a match's form and statistics: the form
  deltas' table as upstream's; random clubs, competitions (the working one or another), scores
  and generators: `UpdateCareerPlayersFormAfterMatch` (`Oracle::career_form_after_match`, the
  renamed upstream's; the goals by player record its globals) alike; random statistics, key
  caches, sides, matches, a tour (the working competition's name `_aEuropeanTour`) or not, a
  season or a career: `Career_UpdateStatsAfterMatch` (`Oracle::career_stats_after_match`) alike.
  The key cache's stub is upstream's size (8192 bytes: the harness writes the save's 1870).
- `tests/career_market.rs`, the markets' lists: a random career (its offers, slots, pool, squad
  and the two lists' entries random, now and then the player drawn's; their counts at their
  limits now and then) and random quota and capacities params: each list's function
  (`Oracle::career_market`, src/transfer_market.c a unit, its `_cGetPlayerAtIndexFileIdx` the
  oracle's) alike, what it returns and the career after.
- `tests/career_after_match.rs`, the career after a match: a random career (the chairman's slots
  of `tests/slot_harness`, the roster's club, the selected teams the slots' and some of the
  club's country, both the chairman's loader's and the contest's), both generators random:
  `UpdateCareerAfterMatch` (`Oracle::career_after_match`, the chairman's setting of the slots in
  play and the tick shared with `career_chairman`) alike: the messages, the records told left,
  each halt, the career and the generators after.
- `tests/career_roster.rs`, the club's players leaving and coming: a random career (its 32
  records' positions, names, shirts and forms, half a trialist's or a reserve's; its players 0
  to 32; its line-up, the menus' positions and the training match's players mostly orders of
  its records; the club shown now and then; its transfer list, offers and teams; the primary
  slot's type and counts), random offers' params, the world's squad numbers or not, both
  generators random: each unit (`Oracle::career_roster`: `CheckPlayersLeavingComing`,
  `AddTrialPlayer`, `TrainingMatch_AddTrialPlayerAtPosition`, `RemovePlayerFromTeam`,
  `AddCareerTeamPlayer` (a world's own players' pick and records, `SquadExtras_MarketPick`,
  `SquadExtras_Player`, the oracle's stubs: none), `TrainingMatch_AddTrialPlayerToSelectedTeam`,
  `TrainingMatch_AdjustSelectedTeamRosterForTrialists` (the club, the menus' current team or a
  selected team counted; a random availability's mode, bench and game; a world's B team's
  call-ups, `BTeam_CalledKind`, the oracle's stub, random), `Career_NewPlayerSquadPos`; the
  chairman's messages recorded with their names, `_plNameForMessage`; `World_SquadNumbers` and
  `SquadExtras_OwnLeaving` the oracle's stubs) alike: the messages, the records told left, each
  halt, the career and the generators after. The teams' names are drawn by
  `tests/squad_names`, shared with `tests/career_trialist.rs`.
- `tests/career_trialist.rs`, the club's trialists: a random career (its selected and transfer
  market's teams mostly of the club's country, their players' names one to three words, now and
  then long, a removed player's or led by a space; the menus' current team now and then the
  club) and the second generator at a random state: the club's player made a trialist or one of
  his own club (`Oracle::career_trialist`: `Career_GenerateTrialistForTeamPlayer`,
  `Career_ConvertPlayerToTrialistFromName` with the club its team; `ModHooks_PlayerCreated` the
  oracle's no-op) alike, the career and the generator after, by World 1996-97's numbering.
- `tests/career_offers.rs`, the clubs' offers: a random career (the club's forms, loans, prices
  and statuses; its offers, slots and transfer list; its selected and transfer market's teams of
  World 1996-97's countries, their divisions random; the menus' copy now and then one of them),
  random params, rule A's world or not (`World_Current`), a training game now and then:
  `ProcessOfferExpiryCountdown`, `UpdateAndExpireTransferOffers`, `GenerateRandomTransferOffers`,
  `CreateRandomTransferOfferForPlayer`, `CheckForTransferOffers`, `FindPlayerOnTransferMarket`,
  `AddPlayerToTransferMarket` (`Oracle::career_offers`; upstream's `GetTeamPointer` renamed, the
  stub of its name giving it when a career test asks, `GetPlayer`'s another club's through it;
  the team files never loaded: `_teamFileBuffer`, `_continueMenu`, `ShowFsErrorByCode`,
  `World_GlobalBase` the oracle's, unreached) alike, what each returns, the career and the
  generator after. Upstream's clubs outside their leagues (`Oracle::outside_league`,
  `Team_IsOutsideLeague`) are the world's rule ours takes.
- `tests/career_params.rs`, the career's params: a random world's `career_params.json` (a
  random subset of the knobs in a random order, values at their clamps' edges, a per-division
  knob of none to six values, notes; an empty file) loaded by upstream's
  `DataJson_LoadCareerParams` over its compiled defaults (`Oracle::load_career_params`: the file
  in a test folder, `swos_data_path` the oracle's stub; `src/mjson.c` a unit) and by
  `core::career::params::CareerParams::of`, every field alike; World 1996-97's file, the
  original's values.
- `tests/fade.rs`, `fade`: a vertical blank's fade ticks and the waits for a fade out, in, and
  out and in, from the screen faded in, out or any word, a fade-in at each level, asked for, none
  or any; upstream's fade-out's level after each answered (none under way).
- `tests/bench.rs`, `bench`: a focus a case, the bench closed (the waits, play on or stopped, a
  human's double tap of either team by the frame count or the DOS release's counter, the taps'
  timeout, the bench called, the computer's injury substitutions) or open on each of its menu's
  states and one past them (the camera's wait, a held direction's repeat, the fire's hold; the
  cursor, whom to take off, the substitution made, the formation, the marking, the opponent's
  squad); the game's bench or a long bench, both releases, a training game; the teams' records
  rolled again as upstream rolls them; the cues alike. The opponent's squad's page is set and
  read back (`MatchExtra::opponent_page`); `NetplayMatch_Resimulating` answers no. The bench's
  drawing pass (`MatchFn::DrawBenchAndSubsMenu`) first on each case's state: the menu leaving or
  not, the camera about the bench, views of 336 to 672; its drawing the oracle's stubs'
  (`FillRectangle`, `DrawMenuText`, `DrawMenuTextCentered`, `FormTopSkillsString`,
  `PrintFormatted` nothing; `ModHooks_BenchPoint` no mod's; `_playerFormModifiers` its own
  storage).
- `tests/player_sprites.rs`, `player_sprites`: each player in his own skin or not, the
  players' faces (the goalkeepers' about their faces' edges), face 3's players, any goalkeepers'
  faces' sets, any face 3 offsets (the oracle's `Face3_FrameOffset` answers the call's); the
  goalkeepers' faces of both teams' positions and faces (`MatchFn::DetermineGoalieFaces`,
  `Oracle::goalie_faces`).
- `tests/form.rs`, `form`: either side's eleven from two random team records (any controls),
  their players' record indices (past the records now and then), any of the session's tactics,
  appearance, game's draw, day and session's seed, a friendly or not, the pitch drawn at random
  or not, a recording's fixed draw; the competition cleared (no standing counts). The oracle's
  `GetPlayer` finds the call's two teams by their numbers (`MatchSetup::form`).
- `tests/match_restore.rs`, `match_setup`'s `restore`: the teams at the kick-off another random
  state's (their players' record indices, past the records now and then, and faces), the
  highlight ring's base within it or the random state's, a long bench or not, every game's
  length, a second leg or not, a training game or not, the game played or not, a recording's
  fixed draw, the form and the faces as their own tests draw them, both releases; the last
  goalkeeper who played none (upstream's 64-bit build clears his pointer's low half); the cues
  alike, the card chance and the game's draw answered (`MatchSetup::kick_off`).
- `tests/statistics.rs`, `statistics`: a user's overlay asked for or up, closed by either
  player's fire or held; a shoot-out or not, in play or not, the possession (either team's,
  none), an attempt under way ended or kept, a shot from the goalkeeper's area at the attempt's
  and the posts' edges by the middle line and the ball's way, the team with the ball; the
  overlay's timer at its start, its end and past it. The oracle's `DrawStatistics` draws
  nothing.
- `tests/draw_sprites.rs`, `display`'s sprites' frame: a draw list of any length up to the
  list's, its sprites about the game camera's window's and the view's edges, pictures of random
  geometry, none or one past the table, HUD depths; five views (the Amiga's, the DOS release's,
  wider draws of both, a wider screen); a second frame with an empty list. The oracle's render
  stacks are emptied before the call; its blits, bands' copper lists, HUD layer, looks and mods'
  hooks do nothing.
- `tests/highlight.rs`, `highlight`: a sprite's long, a frame's start (any marker but the
  end's) and end at the ring's places' edges (its start, its end, unaligned); a scene kept with
  none to ten kept and past them, its frame found or not, the ring random or holding a few
  frames; the instant replay started in three views, paused or run. The .HIL's scenes are set
  on both sides (`Oracle::set_hil_scenes`) and compared after (`Oracle::hil_scenes`).
- `tests/animated_patterns.rs`, `animated_patterns`' frame: the crowd's mood (training, the
  kick-off's wait, in play, the keeper holding the ball, out of play, a goal's cheers at their
  phases' edges by the stand in sight and the fans' sides, an instant replay's kept mood, an
  unknown one), the patterns animating or free, the fan tiles at their edges, the camera at the
  stands' sight's edges and across the pitch, a wider view's mirror. The oracle's
  `DrawSprite16Pixels` draws nothing and its mod hook has no tiles of its own.
- `tests/game_timers.rs`, `game_timers`' frame, `input`, `match_setup::game_over`,
  `animated_patterns`: the frame in play, stopped, waiting on the taker (the computer's wait's
  edges), a shoot-out's timer at the next kick's edge, the breaks' results dismissed by fire or
  a stick, every stopped state, every break camera mode and one past them (the ball still or
  not, a goal's replay and highlight, online or not, the card, the players settled or not, the
  wait's edges); the sticks read from any controls (the oracle writes upstream's registers as
  the frame step encodes them); the game over in both releases and three views; the fans
  calmed at the tiles' edges; the states and the cues alike.
- `tests/update_players.rs`, `update_players` and `player_positioning`: a team's 11 players in
  states and roles drawn with weights (each section's states, the timers, the ball distances,
  heights and places at the edges the sections act at), both teams' controls, fires and
  pointers, the restarts, a shoot-out and penalties, the substitution, the booking, full time;
  the match's tactics and the pictures' widths drawn (the oracle points `_teamTacticsTable`'s
  first 18 and `_spriteGraphicsPtr` at its own); cases focused on the goalkeeper in his box, a
  dive's reach, the booking, the substitution, full time's reactions, the restarts and a free
  kick's distance; the states and the sound cues alike. The teams' controls on the same
  cases (`team_control`'s `apply`): the players' sticks, fire blocked, the frame's parity and the
  DOS release's counter, the fire hold's lockout. A player's tactics' place at the ball's areas,
  the restarts and odd ordinals.
- `tests/update_ball.rs`, `ball_physics`' ball frame: the ball at every branch's edges (the
  pitch's sides and ends, the goals' depths, frames, mouths and bars, the woodwork's bands),
  moving or still, bouncing on every pitch, held, hidden; both styles; a diving goalkeeper's
  pictures and frames at their tables' edges.
- `tests/out_of_play.rs`, `openswos_core::match_engine::game_timers`: the ball at the goal
  mouth's, the lines', the thirds' and a near miss's edges, in play or stopped; goals of either
  game team (the scorer the last player or the goalkeeper who last had it, scores at each
  celebration's edges, a shoot-out's), corners, goal kicks, throw-ins, fixed draws.
- `tests/goal_scored.rs`, `openswos_core::match_engine::goal_scored`: goals of either team,
  own goals, penalties, a shoot-out's, scores at 99; the scorer's slot empty, his or past
  others'; names with an initial, without a NUL; random fonts and narrow rows (minutes taking
  the next rows, rows stolen).
- `tests/transitions.rs`, `game_init` and `match_setup`'s transitions: the teams' data (both
  ends played up, neither, every team's controls), the players brought beside the pitch, every
  break, half time, extra time, the kick-off, a shoot-out's start and next kick (its ends at
  their edges, both releases, the takers' wrap), fixed draws.
- `tests/game_state.rs`, `openswos_core::match_engine::game_state`: each function run on a random
  match state on both sides (`tests/match_harness`: random states of the registry's layout, the
  states after alike): the small steps, the halves played over random cards and halves, the
  highlight ring's start from its start or a scene's base within it.
- `tests/possession_play.rs`, the possession's play: passes (team-mates facing the way, botched
  by the tick, the speed bands' edges), kicks (shots at their places' edges), contests (both
  ratings, fixed draws at the chances' edges) and the ball taken (its nudge, a turn's loss),
  speeds (the breaks, the run slower, injuries, onto a pass), the shot-chance table.
- `tests/headers.rs`, `openswos_core::match_engine::headers`: every header on random players (the
  hit's moment at its edges, every turn of the controls and none, every skill, both releases'
  aim, every style's down time).
- `tests/goalkeeper.rs`, `openswos_core::match_engine::goalkeeper`: the dive (the ball at its
  edges, a shoot-out's, open play's frames at exact multiples and under a pixel, every skill,
  every style's keepers and reach, the stronger keepers tweak), deflections, claims and their
  re-check, jumps.
- `tests/tackles.rs`, the tackles: tackled balls (turns, speeds, an opponent near or clear), a
  tackler down, a player injured (every game length, training, quotas, fixed draws at the
  chances' edges, every severity bucket by a generator found for it), the foul test's cards
  (the penalty areas, the last man and its ties, the card's chance) and restarts, a catch, a
  tackle begun.
- `tests/tackle_foul.rs`, `openswos_core::match_engine::tackle_foul`: a booking and a sending-off
  under random rules (the competition's track, the computer's cards by the tweak or a world's
  rule, the testers' rule), human or computer sides, team numbers, quotas, cards before and
  during the match; a player sent away, marked or not.
- `tests/referee.rs`, `openswos_core::match_engine::referee` and `hud`: the referee coming (foul
  places at the pitch's middles, the camera, the view) and leaving, his frame (states, frames,
  walks), the booking's card or number (each table, both releases' second yellow, shirt numbers
  at their edges, made or not), the controlled players' numbers and the mark.
- `tests/sound.rs`, `openswos_core::match_engine::sound`: every sound function on random crowd
  states (timers at their ends, samples, the reaction window, the audio's gate, training, a
  recording's fixed value at the draws' edges), its cues compared with upstream's audio calls.
- `tests/player_anim.rs`, `openswos_core::match_engine::player_anim`: a table set for random teams,
  ordinals and directions, with its picture; both teams animated and moved over the game's
  frame arrays, random frames, delays and timers, steps, a goal's celebration at its edges, a
  break's walk to the players' places (cases ours refuses left out).
- `tests/camera.rs`, `openswos_core::match_engine::camera`: the draw origin and height in random
  views (the original's, the DOS view's, wide draws), the camera set, the camera's move over
  every priority, both releases' aim, training matches, the bench view's window edges.
- `tests/stoppage.rs`, `openswos_core::match_engine::stoppage`: stoppage time reset in random
  worlds (1996-97's game or another, its first year, a career or not, a training match, the
  rule), the clock's step, minute roll and digits, the half's end check (minutes at the halves'
  edges, random phases), the minutes added (events and dead-ball ticks under the caps).
- `tests/ai.rs`, `openswos_core::match_engine::ai`: the attacking side's aim, its tackle, its shot
  (random distances, heights, facings and directions at their edges), the nearest player of
  both teams facing a direction (random states, sendings-away, facings and distances, tied).
- `tests/ai_controls.rs`, the computer's controls: out of play every restart (its grace, both
  styles' results dismissed, the turns, the kicks' aftertouch and spin), in play the shots, the
  kicks on, the looks by the opponents' marking, the man alone, the spun ball; the ball at the
  goal's distances' and the bands' edges, both releases, fixed draws at the masks' edges.
- `tests/ball_possession.rs`, `openswos_core::match_engine::ball_possession`: the destination
  table by every restart and the foul's place at the pitch's middles; a team's nearest player
  facing a direction.
- `tests/ball_physics.rs`, `openswos_core::match_engine::ball_physics`: the ball and a player placed
  by his direction, a player's record, where the ball lands and crosses a goalkeeper's lines
  (random flights over the pitch, at the integrations' edges, every style's gravity), a kick's
  and a pass's aftertouch (random timers, spins, turns, passes, saves and breaks).
- `tests/team_control.rs`, `openswos_core::match_engine::team_control`: the player a team controls
  and the one it would pass to, the teams' tables the game's, over random play states, shoot-outs,
  flags, players' states, pitches, sendings-away, ordinals, positions (often tied, or wrapping)
  and kept distances, the players a team keeps its own, other sprites or none.
- `tests/match_setup.rs`, `openswos_core::match_engine::match_setup` and `referee`: the ball placed,
  the passing and kicking reset, the players stopped (both releases, random states and
  sent-away flags), the referee removed, the crowd's animation reset, each animation table set
  in a direction it has frames for.
- `tests/match_state.rs`, `openswos_core::match_engine::state`: the registry's regions (names,
  portable sizes, tiers) and its layout hash alike; random states (every run's bytes random,
  every pointer a random identity of its kind, a fan tile slot a random tile's; a long bench
  and a mod's words or not; the SIM tier, the VIEW tier or both) loaded and saved back by
  upstream and decoded and encoded by ours, the bytes and the checksums alike; an identity of
  nothing refused by both.
- `tests/national_cups.rs`, `openswos_core::competition::national_cups`: World 2026-27's 101
  cups as its completed package states them, upstream's as its tables state them; each cup's
  clubs this season (the first season's real list, a later one's from a random season's
  moves and kept places, the career club placed where its level is open), whether the career
  club plays it, a kept place, the league cup's winner, the rounds' names, the European
  places; in a cup's image the padded bracket, the cup made (a later season's draw), the real
  bracket's next round, a tie decided, the state and the image alike after each.
- `tests/league_phase.rs`, `openswos_core::competition::league_phase`: the pots of any keys
  (ties among them) and countries; the draw of any field in either format from any seed
  (fields dealt by the pots, fields of few countries only a relaxed draw fits), its matches
  and how far it relaxed; the rules of drawn calendars and of broken ones (clubs replaced,
  a match turned round, two clubs relabelled, two away sides of a matchday swapped, a
  rematch made: every fault reached); the table of any figures over any calendar, running
  or finished.
- `tests/season_end.rs`, `openswos_core::competition::league_playoffs::season_end`,
  `team_pool` and `league_groups`: World 2026-27's 35 leagues as its tables state them, each
  division's final table random (its clubs the groups' sizes where the league has groups),
  the season's offsets, the career club, its contests, the qualifiers' grid and the pools'
  states random; decided alike: the new offsets, the places kept, the grid, the arrivals,
  the animations, the pools and the slots entering, the promedio's history, the SEASON
  WINNERS page, the top table; then every league's groups applied alike.
- `tests/cup.rs`, `openswos_core::competition::cup`: from any image, any cup's or play-off's
  record (random fields, rules and names, national or not, continental or not, any pitch,
  any teams' prices and controls, any state of the second generator), started alike byte
  for byte (the C's name pointer aside), and odd teams refused as upstream halts; every
  knockout of World 1996-97 upstream compiles (each country table's cup, the career's Cup
  Winners' Cup and UEFA Cup from their records and their copies, the play-offs: 62),
  resolved from the committed package (`WorldKnockout`), started as upstream starts its
  compiled record with its own tables.
  A cup played: any tie decided alike (the same parts of its results asked, normal time's
  ground among them; goals and penalties past a byte); any next round alike; any cup's or
  play-off's record started and played through to its winner alike, match by match, then
  each next round (those upstream would play past its bracket refused, and not run); World
  1996-97's 62 knockouts played through alike; the round names alike.
- `tests/math.rs`, `openswos_math`: every angle of the table in every quadrant, at several
  speeds and the styles' scales; any two points at any speed and scale; both shifts.
- `tests/game_style.rs`, `openswos_game_style`: every style, with and without the stronger
  keepers, sets what upstream sets; a number upstream does not know plays the default; the
  lock resets to the Amiga's style.
- `tests/world_2627.rs` (a process of its own), `tables::world_2627`: the install resizes
  (Italy 256, Albania 10), adds (Andorra), renames (Serbia) and switches (squad numbers,
  league phases) as upstream's source states; its round robins (the odd sizes 5 to 23 real
  rounds, 3's the original's; 5's first pair 4 v 1); its league phases' records (the
  Champions League's 36 clubs, LASK first); its 101 national and league cups (the Coppa
  Italia first, 14 league cups, the English cup's 64 clubs past its record); it runs once; the oracle serves nothing else
  afterwards.
- `tests/rules_library.rs`, `openswos_core::competition::rules_library` (M5 #9a1): from random
  tables (the counts past the divisions in use read too), play-offs' moves, leagues, second
  teams (mostly clubs of the tables) and levels, the wants after `sr_final_moves` and after
  `sr_b_teams` alone; random cups' quotas, slots, places, levels and career clubs, the clubs
  `sr_cup_entrants` lists; random chains of single divisions and groups with clubs moving,
  staying and entering, now and then past the limits, the offsets after `sr_pg_season` (or its
  refusal, nothing changed); random season ends and grouped cups, the end and every side
  `sr_cupd_make` writes, and nothing more (M5 #9a1). Random fixed tiers' leagues and tables
  (an upper tier and 2 to 4 groups, points falling by small steps), the moves `sr_italy` makes
  or its refusal; the held rules over any points; random specs (every kind of play-off near the
  limits, a byte overwritten or the bytes cut now and then) and leagues, every fault's code,
  play-off, byte and field (`sr_spec_check`, `sr_league_check`) (M5 #9a2). The season's
  check (`sr_season_check`) of any counts near their limits (M5 #9a3); a play-off's bytes by
  its number (`sr_spec_at`) in random specs, cut or not (M5 #9a4). Inputs the port refuses
  because the C reads or writes past its memory are not run.
- `tests/knockouts.rs`, `knockouts` (M5 #9a3): one league's season ends one after another over
  one state, the port's state after each upstream's (every move, result, stage title, groups'
  figure, the bank, the promedio history, the SEASON WINNERS page): random leagues of a few
  divisions, their specs every play-off kind, entrant and round, random banks, histories,
  hosts, played ties, previews and second teams; and the rules library's packs (World
  2026-27's leagues' specs and shapes, `test_utils::cache::RULES_SPECS`, downloaded; skipped
  without the network) over random tables of their shapes. After the seasons, on the same
  state, calls about the career club's contest (M5 #9a4): its play-off (`sr_club_playoff`: a
  club at a place the spec names mostly) and a contest's entrants and seeded ties
  (`sr_contest_entrants`, `sr_contest_seed`, `sr_contest_tie`: one of the spec's play-offs
  mostly, every division's table). A group contest's shape (`sr_group_shape_of`) of random
  group contests, damaged now and then. A season the port refuses because the C reads past its
  memory, or where it reads a round not played, ends the run before it (the state as before
  it); a contest call the port refuses so, the calls.
  What it shares with `tests/rules_library.rs` (the core's league and tables of the oracle's
  setups) is `tests/rules/mod.rs`.
- `tests/unpack.rs`, `unpack`: World 2026-27's pool unpacks to its 900 records (the download
  cache; skipped without the network); what is no RNC file, or states more than it holds, is
  refused before the C is called.
- `tests/tables.rs`, `tables`: the tables read as upstream's source states them (a country's
  continent, name and adjective; a number without a country; 256 bases never going down; the
  season end's 65 countries; each size's round robin every pair once, real rounds the even
  ones, 4 clubs' as fixture_data.c states; the European Championships' 6 pairs; the
  compiled strings by name; the default names; the lists' records and career copies).
