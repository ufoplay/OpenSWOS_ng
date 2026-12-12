# openswos_core

The game logic of OpenSWOS_ng: the match engine, competitions and career, each its own crate,
re-exported here as one. It is a
deterministic state machine driven by commands and player inputs. It returns events and
never calls a view.

- It has no rendering, audio, input or file-system access.
- It contains no world-specific branches: every rule comes from the loaded world package
  (World 1996-97, World 2026-27, ...).
- It uses no floating point and no hash-ordered collections: results must be bit-exact
  with the original game and identical on every platform.

See `docs/PLAN.md` §4 and §5.

| module | crate | what it is |
|---|---|---|
| `competition` | `openswos_competition` | leagues, cups and tournaments, as a world states them |
| `sim` | `openswos_sim` | the results of the matches nobody plays, the teams and players they read |
| `match_engine` | `openswos_match_engine` | a match played a frame at a time |
| `world`, `data`, `validation` | `openswos_world` | a world package and its game data, typed and validated |
| `played` | `openswos_played` | a competition's fixture played by the match engine |
| `career` | `openswos_career` | the career, its saves |

## Tests

- `tests/world_1996_97.rs`: World 1996-97's committed package (`data/worlds/1996-97/`,
  upstream's competition files) is a valid world: 66 leagues, 76 cups, 14 tournaments, 7
  play-offs, 76 table slots, 71 countries (72 listed), every reference resolved.
- `tests/real_assets.rs` (`just test_real_assets <game_dir>`): World 1996-97's game data,
  its rosters made from the PC game's `DATA/TEAM.nnn` as `world_extract` makes them,
  with the game's pool and the built-in tactics, is valid: every seeded team and every pool
  player's team is in the rosters, every team canonical.
