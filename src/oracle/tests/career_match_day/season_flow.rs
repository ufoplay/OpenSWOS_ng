//! `openswos_core::career::season_flow` against upstream's src/career_status.c
//! `Career_HandleRetirement`, `Career_PostMatchUpdate` and src/menus.c `SeasonFinished`: England's
//! top division as the match days' test prepares it (its calendar recorded, a job taken: no
//! offer made), the manager's year closed, a sacked manager's season played to its end by the
//! computer (an offer withdrawn, an opponent the player's), the season finished: the
//! competition, the tournament's state, the menus shown, the career and both generators after
//! alike.

use openswos_common::BugFixes;
use openswos_core::career::match_day::DayPlay;
use openswos_core::career::new_season::loaded::Loaded;
use openswos_core::career::season_end::InPlay;
use openswos_core::career::season_flow::{
    FlowError, FlowWorld, NoFlowComponents, handle_retirement, post_match_update, season_finished,
};
use openswos_core::career::season_record::RecordComponents;
use openswos_core::career::state::JOB_OFFER_LEN;
use openswos_core::career::trophies::{Class, Played};
use openswos_core::competition::super_cup::TieKind;
use openswos_oracle::play::SeasonFlowCall;

use super::*;

/// The cases: each call over the match days' test's clubs.
const FLOW_CASES: usize = 6;

/// The text a tie of three or more scorers gives (upstream's `_aSeveral`).
const SEVERAL: &[u8] = b"SEVERAL";

/// A world of none of its own trophies.
struct Base;

impl RecordComponents for Base {
    fn super_cup_won(&self, _: TieKind) -> bool {
        false
    }

    fn title_won(&self) -> bool {
        false
    }

    fn league_phases(&self) -> bool {
        false
    }

    fn conti_trophy_bit(&self) -> Option<u8> {
        None
    }
}

/// The call of case `index`.
fn call_of(index: usize) -> SeasonFlowCall {
    match index % 3 {
        0 => SeasonFlowCall::Retirement,
        1 => SeasonFlowCall::PostMatch,
        _ => SeasonFlowCall::Finished,
    }
}

/// The first selected team other than club `club` made the player's (its selection's record and
/// its parked one): its number.
fn player_opponent(ours: &mut Ours<'_, '_>, club: u16) -> u16 {
    let number = |record: &[u8; RECORD_LEN]| u16::from_be_bytes([record[0], record[1]]);
    let counted = usize::from(ours.state.scalars.num_selected_teams_inner);
    let teams = &mut ours.state.teams;
    let opponent = teams
        .selected
        .iter_mut()
        .take(counted)
        .find(|record| number(record) != club)
        .expect("an opponent");
    opponent[CONTROLS_AT] = TeamControls::PlayerCoach as u8;
    let opponent = number(opponent);
    teams
        .parked
        .records
        .iter_mut()
        .filter(|record| number(record) == opponent)
        .for_each(|record| record[CONTROLS_AT] = TeamControls::PlayerCoach as u8);
    opponent
}

/// A shown offer of club `team` withdrawn: of no funds.
fn withdrawn(team: u16) -> [u8; JOB_OFFER_LEN] {
    let mut offer = [0; JOB_OFFER_LEN];
    let [low, high] = team.to_le_bytes();
    offer[0] = low;
    offer[1] = high;
    offer
}

/// Case `index`'s sacked manager's career: an opponent the player's (its fixtures with the club
/// kept in the key cache only while the club stays the player's), with an offer of it withdrawn.
fn sacked(ours: &mut Ours<'_, '_>, index: usize) {
    ours.state.scalars.youre_sacked = 1;
    let opponent = player_opponent(ours, club_of(index));
    let offers = &mut ours.state.markets.job_offers;
    *offers.first_mut().expect("an offer's room") = withdrawn(opponent);
    ours.state.scalars.num_job_offers = 1;
}

/// Ours' `call` on the prepared career.
fn flow_on_ours(ours: &mut Ours<'_, '_>, call: SeasonFlowCall) -> Result<(), FlowError> {
    let params = CareerParams::of(None);
    let jobs = JobWorld {
        national: &[],
        picks: 0,
        hiring: (0, 0),
        outside_league: |_: u8, _: u8| false,
        confidence: |_: &CareerState| Ok(0),
        place: |_: &CareerState, _: u16| Ok(0),
        test_national: None,
    };
    let played = Played {
        current: Class::Other,
        secondary: None,
        tertiary: None,
        european: None,
        conti_tier: None,
        fixes: BugFixes::UPSTREAM_RIGS,
    };
    // The league its only competition in play (upstream's pointers none: the league's slot).
    let loaded = Loaded {
        in_play: InPlay::default(),
        cups: [false; 2],
    };
    let world = FlowWorld {
        params: &params,
        reader: ours.play.reader,
        jobs: &jobs,
        played: &played,
        loaded: &loaded,
        records: &Base,
        several: SEVERAL,
    };
    let schedule = |competition: &RunningCompetition| WORLD.round_robin(competition).cloned();
    let none = |_: &RunningCompetition| false;
    let mut play = DayPlay {
        schedule: &schedule,
        splits: WORLD.splits(),
        phases: NO_PHASES,
        host: &mut *ours.play.host,
        hooks: &mut *ours.play.hooks,
        stages: StageRules {
            reset_names: ResetNames {
                tournament: &[],
                league: &[],
                cup: &[],
            },
            own_draws: WORLD.own_draws(),
            splits: WORLD.splits(),
            phases: NO_PHASES,
        },
        wages: &params,
        tour: &none,
    };
    let shown = &mut ours.shown;
    let mut show = |_: &mut RunningCompetition, menu| shown.push(menu);
    let playing = (&mut ours.competition, &mut ours.tournament);
    match call {
        SeasonFlowCall::Retirement => {
            handle_retirement(&mut ours.state, &world, &mut play, &mut ours.rng)
        }
        SeasonFlowCall::PostMatch => post_match_update(
            &mut ours.state,
            playing,
            &world,
            (&mut play, &mut *ours.simulation),
            (Game::Career, &mut show),
            &mut ours.rng,
        ),
        SeasonFlowCall::Finished => season_finished(
            &mut ours.state,
            playing,
            &world,
            (&mut play, &mut *ours.simulation, &mut NoFlowComponents),
            (Game::Career, &mut show),
            &mut ours.rng,
        )
        .map(|_| ()),
    }
}

#[test]
fn the_season_s_flow_is_upstream_s() {
    let mut oracle = Oracle::lock();
    for index in 0..FLOW_CASES {
        let call = call_of(index);
        reset_primary(&mut oracle);
        let (outcome, played) = play_prepared(
            &mut oracle,
            &setting(index),
            |ours| {
                prepare(ours, index, true);
                if call == SeasonFlowCall::PostMatch {
                    sacked(ours, index);
                }
            },
            |ours| flow_on_ours(ours, call),
        );
        let id = format!("case {index} ({call:?})");
        outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        let session = ((false, false, false, false), SEASONAL);
        let advanced = oracle
            .career_season_flow(session, call)
            .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
        let primary_after = played.rng.primary;
        compare(&mut oracle, &id, played, advanced);
        assert_primary_alike(&oracle, &id, primary_after);
    }
}
