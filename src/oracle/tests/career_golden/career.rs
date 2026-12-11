//! A golden career played on both sides in lockstep, step by step from the hubs: each day, the
//! career after its match, a sacked manager's season, the season's end, the next season,
//! compared.

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_core::career::continue_career::retire;
use openswos_core::career::europe::EuropeanSeeds;
use openswos_core::career::new_season::primary_country;
use openswos_core::career::session::{self, FlowCall};
use openswos_oracle::play::SeasonOwn;
use season_harness::finishes;

use super::day::{Recorded, career_world, day_on_ours, flow_on_ours, next_season_on_ours};
use super::*;

/// A golden career's run: its manager sacked after the match of its first season's day
/// `sack`, when given (as the chairman sacks him: `_youreSacked` set); its seasons played; its
/// first season the career's last when `retiring` (the manager retired at its end).
pub(super) struct Run {
    /// The first season's day its manager is sacked after.
    pub(super) sack: Option<usize>,
    /// Its seasons played.
    pub(super) seasons: usize,
    /// Its first season the career's last.
    pub(super) retiring: bool,
}

/// How far a golden career went: its seasons ended, its sackings, its manager retired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Went {
    /// Its seasons ended.
    pub(super) seasons: usize,
    /// Its sackings.
    pub(super) sackings: usize,
    /// Its manager retired.
    pub(super) retired: bool,
}

/// Golden club `club`'s career, case `index`, the contests' empty lists `empty`, as `run` says:
/// begun, then each of the autopilot's actions at the hubs on both sides, compared, to its
/// seasons' end (or the career's): NEXT MATCH (the day, the career after its match, a sacked
/// manager's season played out), FINISH SEASON, CONTINUE CAREER (the next season; after the
/// career's last, the manager retired).
pub(super) fn golden_career(
    oracle: &mut Oracle,
    golden: &Golden,
    (club_label, index): ((&str, &[u8]), usize),
    (empty, run): (&[Vec<u8>], &Run),
) -> Went {
    let params = CareerParams::default();
    let last = params.unsigned(UnsignedKnob::NumSeasons).wrapping_sub(1);
    let club = club_of(&golden.files, club_label);
    let setting = golden.setting(club, index, empty);
    let name = format!("{} {}", club_label.0, String::from_utf8_lossy(club_label.1));
    let (mut carried, mut begun) = begin(oracle, golden, (&setting, &name));
    assert_primary_country(oracle, golden, (&carried, club, &name));
    let mut seeds = EuropeanSeeds::of_world(&golden.world).expect("the seed groups");
    oracle.set_european_seeds(
        &seeds
            .cups
            .clone()
            .map(|groups| groups.into_iter().map(|group| group.countries).collect()),
    );
    let (mut season, mut day, mut sackings) = (0, 0, 0);
    for _ in 0..MOST_DAYS * run.seasons {
        let classes = session::played_of(&begun.competitions());
        let at = format!("{name}, season {season}");
        match hub_action(&carried.state, &params) {
            HubAction::NextMatch => {
                let id = format!("{at}, day {day}");
                let mut played = match_day(
                    oracle,
                    (golden, &setting),
                    (&classes, &begun),
                    (&carried, &id),
                );
                if season == 0 && run.sack == Some(day) {
                    played.state.scalars.youre_sacked = 1;
                }
                carried = if played.state.scalars.youre_sacked == 0 {
                    played
                } else {
                    sackings += 1;
                    let id = format!("{id}, sacked");
                    let call = SeasonFlowCall::PostMatch;
                    flow(
                        oracle,
                        (golden, &setting),
                        (&classes, &begun),
                        (&played, &id),
                        call,
                    )
                };
                day += 1;
            }
            HubAction::FinishSeason => {
                let id = format!("{at}, finished");
                let call = SeasonFlowCall::Finished;
                carried = flow(
                    oracle,
                    (golden, &setting),
                    (&classes, &begun),
                    (&carried, &id),
                    call,
                );
                assert_primary_country(oracle, golden, (&carried, club, &id));
            }
            HubAction::ContinueCareer => {
                if run.retiring {
                    carried.state.scalars.current_season_showing = last;
                }
                season += 1;
                if carried.state.scalars.current_season_showing == last {
                    retired(
                        oracle,
                        setting.club,
                        (&setting, (&carried, &format!("{at}, retired"))),
                    );
                    return Went {
                        seasons: season,
                        sackings,
                        retired: true,
                    };
                }
                if season == run.seasons {
                    return Went {
                        seasons: season,
                        sackings,
                        retired: false,
                    };
                }
                let id = format!("{at}, continued");
                (carried, begun) = continued(
                    oracle,
                    (golden, &setting),
                    (&classes, &begun),
                    (&carried, &id),
                    &mut seeds,
                );
                assert_primary_country(oracle, golden, (&carried, club, &id));
                day = 0;
            }
            HubAction::Over => {
                return Went {
                    seasons: season,
                    sackings,
                    retired: false,
                };
            }
        }
    }
    panic!("{name}: the career past {} days", MOST_DAYS * run.seasons);
}

/// Case `id`'s primary competition's country alike on both sides (ours `played`, its club
/// `club`): ours as the save writes it, upstream's `_currentCompetitionPtr`'s.
fn assert_primary_country(
    oracle: &mut Oracle,
    golden: &Golden,
    (played, club, id): (&Played, u16, &str),
) {
    let [country, _] = club.to_be_bytes();
    assert_eq!(
        primary_country(&played.state, &golden.world, country),
        oracle.current_competition_country(),
        "{id}: the primary competition's country"
    );
}

/// Case `id`'s NEXT MATCH day (`Career_NextMatch`) on both sides (ours `carried`, its setting
/// `setting`, its competitions in play `begun`, their classes `classes`), compared, then the
/// career after its match: ours after.
fn match_day(
    oracle: &mut Oracle,
    (golden, setting): (&Golden, &Setting),
    (classes, begun): (&InPlay, &NewSeason),
    (carried, id): (&Played, &str),
) -> Played {
    let session = ((false, false, false, false), season_harness::SEASONAL);
    let mut recorded = Recorded::default();
    let (outcome, mut played) = play_continued(oracle, setting, carried, autopiloted, |ours| {
        day_on_ours(ours, (golden, classes), &mut recorded)
    });
    outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
    played.shown.extend(recorded.shown);
    // A club's career: a simulated match's statuses apply (upstream's stub answers so).
    oracle.set_statuses_apply(true);
    let (advanced, left) = oracle
        .career_day_sequence(session, DaySequence::NextMatch, recorded.script)
        .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    assert!(
        left.is_empty(),
        "{id}: upstream's menus took every choice: {left:?} left"
    );
    compare(oracle, id, played.clone(), advanced);
    after_the_match(oracle, golden, (begun, id), &mut played);
    played
}

/// The career `ours` as upstream's autopilot plays it: the club's matches simulated, the
/// session's day the career's (upstream's simulation reads its globals), a simulated match's
/// statuses applying (a club's career's).
fn autopiloted(ours: &mut Ours<'_, '_>) {
    club_simulated(&mut ours.state);
    let scalars = &ours.state.scalars;
    let (season, seed) = (scalars.current_season_showing, scalars.new_random_seed_copy);
    for session in [&mut ours.simulation.session, &mut ours.preparation.session] {
        session.day.season = season;
        session.day.seed = seed;
        session.statuses_apply = true;
    }
}

/// Case `id`'s season's flow `call` (a sacked manager's season played out after his match,
/// `Career_PostMatchUpdate`; the season finished, `SeasonFinished`) on both sides (ours
/// `played`, its setting `setting`, its competitions in play `begun`, their classes `classes`),
/// compared: ours after it.
fn flow(
    oracle: &mut Oracle,
    (golden, setting): (&Golden, &Setting),
    (classes, begun): (&InPlay, &NewSeason),
    (played, id): (&Played, &str),
    call: SeasonFlowCall,
) -> Played {
    let session_call = match call {
        SeasonFlowCall::PostMatch => FlowCall::PostMatch,
        SeasonFlowCall::Finished => FlowCall::Finished,
        SeasonFlowCall::Retirement => FlowCall::Retirement,
    };
    let (outcome, after) = play_continued(oracle, setting, played, autopiloted, |ours| {
        flow_on_ours(ours, (golden, classes, begun), session_call)
    });
    outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
    oracle.set_statuses_apply(true);
    let session = ((false, false, false, false), season_harness::SEASONAL);
    let advanced = oracle
        .career_season_flow(session, call)
        .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    compare(oracle, id, after.clone(), advanced);
    after
}

/// Case `id`'s next season (`ContinueCareer`'s `ContinueCareerNextSeason`) on both sides (ours `played`, its
/// setting `setting`, its season's competitions in play `begun`, their classes `classes`, the
/// European cups' seed groups `seeds`): the chairman's messages, the finishes told and the seed
/// groups' orders alike, then the career compared: ours after it, its new season.
fn continued(
    oracle: &mut Oracle,
    (golden, setting): (&Golden, &Setting),
    (classes, begun): (&InPlay, &NewSeason),
    (played, id): (&Played, &str),
    seeds: &mut EuropeanSeeds,
) -> (Played, NewSeason) {
    let mut recorded = finishes::Recorded::default();
    let (outcome, after) = play_continued(oracle, setting, played, autopiloted, |ours| {
        next_season_on_ours(ours, (golden, classes, begun), (&mut *seeds, &mut recorded))
    });
    let next = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
    oracle.set_statuses_apply(true);
    let session = ((false, false, false, false), season_harness::SEASONAL);
    let [country, _] = setting.club.to_be_bytes();
    oracle.set_loaded_files(golden.loaded.clone());
    let theirs = oracle.continue_career(session, (country, SeasonOwn::default()), &[]);
    oracle.set_loaded_files(Vec::new());
    let ((advanced, _, finished), shown) =
        theirs.unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    let said: Vec<(u16, Vec<u8>)> = next
        .said
        .into_iter()
        .chain([next.begun.message])
        .map(|message| (message.code(), Vec::new()))
        .collect();
    assert_eq!(said, shown, "{id}: the chairman's messages");
    finishes::assert_finishes(id, &recorded, &finished);
    finishes::assert_seeds(oracle, id, seeds);
    compare(oracle, id, after.clone(), advanced);
    (after, next.begun)
}

/// The career after case `id`'s match day (`UpdateCareerAfterMatch`) on both sides (ours
/// `played`), its competitions in play `begun`'s: the messages shown and the records told left
/// alike, then the career.
fn after_the_match(
    oracle: &mut Oracle,
    golden: &Golden,
    (begun, id): (&NewSeason, &str),
    played: &mut Played,
) {
    let params = CareerParams::default();
    let mut told = Told::default();
    // The career after its match reads no team file.
    let world = career_world(golden, &params, &());
    let done = session::after_match(
        (&mut played.state, &mut played.rng),
        &world,
        (&begun.competitions(), TICK),
        &mut told,
    )
    .unwrap_or_else(|error| panic!("{id}: after the match refused: {error}"));
    let theirs = oracle
        .career_after_match((begun.cups, TICK), &[], false)
        .unwrap_or_else(|code| panic!("{id}: upstream halts after the match with {code:#06x}"));
    let shown = done
        .warning
        .map(|message| (message.code(), Vec::new()))
        .into_iter()
        .chain(done.news.map(|news| (news.message.code(), news.name)))
        .collect();
    assert_eq!(
        theirs,
        RosterOutcome {
            shown,
            leaving: told.0,
            answer: None
        },
        "{id}: after the match"
    );
    compare_career(
        oracle,
        &format!("{id}, after the match"),
        (played.state.clone(), &played.rng, played.entrants.clone()),
    );
}

/// Case `id`'s CONTINUE CAREER after the career's last season (`ContinueCareer`) on both sides
/// (ours `played`, its setting `setting`, its club `club`): the manager retired, the chairman's
/// message and the tactics' table alike, then the career compared.
fn retired(oracle: &mut Oracle, club: u16, (setting, (played, id)): (&Setting, (&Played, &str))) {
    let params = CareerParams::default();
    let mut tactics = core_tactics(&oracle.compiled_tactics());
    let (outcome, after) = play_continued(oracle, setting, played, autopiloted, |ours| {
        retire(
            &mut ours.state,
            &params,
            (TICK, &mut tactics),
            &mut ours.rng,
        )
    });
    let message = outcome
        .unwrap_or_else(|error| panic!("{id}: refused: {error}"))
        .unwrap_or_else(|| panic!("{id}: retired after the career's last season"));
    let session = ((false, false, false, false), season_harness::SEASONAL);
    let [country, _] = club.to_be_bytes();
    let ((advanced, _, _), shown) = oracle
        .continue_career(session, (country, SeasonOwn::default()), &[])
        .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    assert_eq!(
        shown,
        vec![(message.code(), Vec::new())],
        "{id}: the chairman's message"
    );
    assert_eq!(
        core_tactics(&oracle.compiled_tactics()),
        tactics,
        "{id}: the tactics' table"
    );
    compare(oracle, id, after, advanced);
}
