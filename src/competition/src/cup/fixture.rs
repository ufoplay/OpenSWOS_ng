//! A cup the tests start.

use openswos_rng::Rng;
use openswos_team_resource::TeamControls;

use super::{CupRecord, CupStart, NoComponents, start_cup};
use crate::running::{RunningCompetition, TeamBytes};
use crate::start::{LoadedTeam, Pitch};

/// Two legs, extra time and penalties.
pub const TWO_LEGGED: u8 = 0x94;

/// One leg, extra time and penalties.
pub const ONE_LEG: u8 = 0x54;

/// One leg, no extra time, no penalties: a replay.
pub const REPLAYED: u8 = 0x40;

/// Team `[0, n]` the selected team `n`, the computer's but team 1.
#[must_use]
pub fn teams(team: TeamBytes) -> Option<LoadedTeam> {
    let [_, ordinal] = team;
    Some(LoadedTeam {
        identity: i32::from(ordinal),
        controls: if ordinal == 1 {
            TeamControls::PlayerCoach
        } else {
            TeamControls::Computer
        },
        prices: [ordinal; 16],
    })
}

/// A cup of `count` teams started, its draw kept in order, its rounds' rules `rules`.
///
/// # Panics
///
/// When the cup cannot start.
#[must_use]
pub fn started(count: i8, rules: [u8; 6]) -> RunningCompetition {
    let record = CupRecord {
        comp_id: 109,
        begin_month: 0x40,
        end_month: 0x60,
        seed_reorder: 1,
        num_rounds_override: 0,
        teams: count,
        away_goals_mode: 1,
        substitutes: 0x35,
        round_string_base: 1,
        round_rules: rules.to_vec(),
    };
    let mut competition = RunningCompetition::default();
    for ordinal in 0..8 {
        competition.set_cup_team(usize::from(ordinal), [0, ordinal]);
    }
    let start = CupStart {
        record: &record,
        name: b"FA CUP",
        prefix: None,
        default_name: b"DIY CUP",
        continental: false,
        pitch: Pitch::Seasonal,
    };
    start_cup(
        &mut competition,
        &start,
        teams,
        &mut NoComponents,
        &mut Rng::default(),
    )
    .expect("a cup of no more teams than selected");
    competition
}
