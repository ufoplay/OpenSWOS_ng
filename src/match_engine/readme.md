# openswos_match_engine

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
  rule, `fixes`: the original's bugs it is played without, the goalkeeper's duel and skill,
  the computer's kick at the goal, the "(OG)" marks, the DOS second yellow card, the contested
  ball and the fire button; docs/PLAN.md §5.5); `tackle_foul`: a booking, a sending-off (the card states'
  tables, a competition's track's own), a player sent away; refused where upstream reads past
  its tables or records.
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
  sentinel or before its spin tables. A man the pitch's edge holds turns back to the ball, and
  one in the corridor goes to a still ball his mate off the pitch leaves, always (docs/PLAN.md
  §5.5: the original's stand for ever).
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
  player. Leaving, he is gone once where he leaves to, always (docs/PLAN.md §5.5: the original
  may wait for him for ever). `hud`: the HUD sprites the match decides (game_hud.c's numbers over the controlled
  players and the player mark; the shirt number sprites, `ShirtNumber_Sprite`).
- `game_state`: the match's flow's small steps (upstream's game_state.c): the goal attempt,
  the statistics' overlay, the goals' save flags, the players' halves played, the highlight
  ring's start (`init_current_goal_highlight`, refused when its base is not the ring or a scene
  from it runs past the ring).
- `records`: a sprite (`Sprite`, 110 bytes; a HUD sprite's display fields hash as 0), a
  team's match info (`TeamInfo`, 144), its game record (the highlights' `TeamGame`, 1018,
  words big-endian), a scorer (`ScorerInfo`, 66), each `Portable` in upstream's layout.
