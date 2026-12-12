//! A match the tests play from blank teams.

use openswos_common::ByteReader;
use openswos_game_style::Amiga50Hz;
use openswos_sim::{Day, MatchTeam, RECORD_LEN};
use openswos_tac_resource::{TACTICS_RECORD_LEN, TeamTactics};

use super::*;
use crate::form::GameTeam;
use crate::state::{LB_EXTRA_LEN, Shape};

/// A match kicked off from blank records and formations, its teams' tables the game's, the
/// game played.
#[must_use]
pub fn kicked_off(rules: MatchRules) -> Match {
    kicked_off_in(rules, 0)
}

/// As [`kicked_off`], the top team's shirt of colour `shirt`.
pub(crate) fn kicked_off_in(rules: MatchRules, shirt: i16) -> Match {
    kicked_off_from(rules, |state| {
        state.teams.top_team_in_game.primary_kit.shirt_colour = shirt;
    })
}

/// As [`kicked_off`], the state first `prepared`.
pub(crate) fn kicked_off_from(rules: MatchRules, prepared: impl FnOnce(&mut MatchState)) -> Match {
    let mut state = MatchState::at_start(Shape::default());
    prepared(&mut state);
    // The game played, as the menus set it before the set-up.
    state.clock.play_game = 1;
    let kick_off = KickOff {
        top: state.teams.top_team_in_game.clone(),
        bottom: state.teams.bottom_team_in_game.clone(),
        long_bench: [0; LB_EXTRA_LEN],
    };
    let team = GameTeam {
        record: MatchTeam::selected(&[0; RECORD_LEN]),
        price_rank: 0,
        appearance: 0,
    };
    let blank = [0; TACTICS_RECORD_LEN];
    let set_up = MatchSetUp {
        rules,
        form: FormRoll {
            teams: [team.clone(), team],
            game_draw: 0,
            friendly: false,
            random_pitch: false,
            day: Day {
                season: 0,
                seed: 0,
                phase: 0,
            },
            random_seed: 0,
        },
        faces: Faces::default(),
        tactics: TacticsTable(std::array::from_fn(|_| {
            TeamTactics::read(&mut ByteReader::new(&blank)).expect("a tactics record")
        })),
    };
    let keys = KeyQueue::of_scancodes(&[1, 2]).expect("two keys");
    Match::kick_off(state, &Amiga50Hz, set_up, (&kick_off, keys)).expect("kicked off")
}
