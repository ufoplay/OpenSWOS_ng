# openswos_sim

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
