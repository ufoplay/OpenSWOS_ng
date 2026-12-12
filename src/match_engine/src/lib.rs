//! The match engine (docs/PLAN.md M6): a match played a frame at a time, bit-exact with
//! upstream's. Today its state's records and their portable encoding (upstream
//! src/sim_state.c): every pointer the match keeps is the identity of what it points at
//! ([`portable::Pointer`]: a sprite, a team, an animation table, a frame-index word…), so the
//! state encodes to the same bytes as upstream's `SimState_SavePortable`.
// The original game has no floating point: every decision is integer arithmetic, and
// results must be bit-exact on every platform.
#![deny(clippy::float_arithmetic)]

pub mod adverts;
pub mod ai;
pub mod animated_patterns;
pub mod animation_data;
pub mod ball_physics;
pub mod ball_possession;
pub mod bench;
pub mod camera;
mod directions;
pub mod display;
pub mod end;
pub mod fade;
pub mod form;
pub mod game_init;
pub mod game_loop;
pub mod game_state;
pub mod game_timers;
pub mod game_types;
pub mod goal_scored;
pub mod goalkeeper;
pub mod headers;
pub mod highlight;
pub mod hud;
pub mod ids;
pub mod input;
pub mod keys;
pub mod kit_variants;
pub mod kits;
pub mod match_setup;
pub mod match_step;
mod pitch;
pub mod player_anim;
pub mod player_positioning;
pub mod player_sprites;
pub mod portable;
pub mod random;
pub mod records;
pub mod referee;
pub mod rules;
pub mod shot_chance;
pub mod sound;
pub mod sprites;
pub mod start;
pub mod state;
pub mod statistics;
pub mod stoppage;
pub mod tackle_foul;
pub mod team_control;
pub mod team_set_up;
pub mod update_players;
