//! Results of matches nobody plays (docs/PLAN.md M5 #8; upstream src/match_sim.c): a team in a
//! match ([`MatchTeam`]), its players' match values and its strength ([`match_value`],
//! [`strength`], M5 #8a), its standing in its competition and its form on the day
//! ([`price_rank`], [`form`]), its players' availability and the status buckets a match gives
//! them ([`available_players`], [`status_buckets`], M5 #8b), the simulated result, its extra
//! time and its shoot-out ([`simulate`], [`extra_time`], [`penalties`], M5 #8c), by the engine's
//! [`tables`]; the countdown of the teams' statuses before a match ([`countdown`]) and a
//! competition's matches simulated, the squads kept ([`Simulation`], M5 #8d); the SWOS 96/97
//! Mod's rules of a world's computer clubs and keepers ([`ModRules`], M8 #6b).
// The original game has no floating point: every decision is integer arithmetic, and
// results must be bit-exact on every platform.
#![deny(clippy::float_arithmetic)]

mod club_form;
mod countdown;
mod formation;
mod mod_rules;
mod pair;
mod play;
mod result;
mod stand_ins;
mod standing;
mod status;
pub mod tables;
mod team;
pub mod user_tactics;
mod value;

pub use club_form::{IN_FORM, RESERVE, TRIALIST, form_after_match, line_up_form};
pub use countdown::countdown;
pub use formation::{FORMATIONS, defensive_order, formation_orders};
pub use mod_rules::{
    HeldOrder, KeeperDraws, KeeperRoll, ModRules, StoppageEra, computer_day, field_available,
    keeper_after_sim, keeper_injury, restore_order,
};
pub use pair::{MatchSide, Pair};
pub use play::{Simulation, Squads};
pub use result::{MatchSquads, Session, Simulated, extra_time, penalties, simulate};
pub use stand_ins::{NONE, StandIns, stand_ins};
pub use standing::{Day, Form, form, price_rank};
pub use status::{
    Availability, ComputerStatuses, GameType, SimRules, available_keepers, available_players,
    available_starters, keepers, status_buckets, substitute_keepers,
};
pub use team::{
    CAREER_LINE_UP, CAREER_RECORD_LEN, CareerLineUp, MatchTeam, PLAYER_LEN, PLAYERS, RECORD_LEN,
};
pub use value::{
    MatchValue, SimError, StatusRules, match_value, nearness, player_price, player_price_and_sum,
    strength, strength_and_sum, unavailable,
};
