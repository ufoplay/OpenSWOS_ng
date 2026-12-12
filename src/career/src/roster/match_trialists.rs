//! The trialists the club's matches bring in (docs/PLAN.md M7 #6j; upstream src/transfer_market.c
//! `TrainingMatch_AddTrialPlayerToSelectedTeam`, `TrainingMatch_AdjustSelectedTeamRosterForTrialists`,
//! `Career_NewPlayerSquadPos`): before a career's match or a training game, a goalkeeper on loan
//! dropped when a team has more than two fit (an outfield player when more than 16), then
//! trialists brought into the club until it has two goalkeepers and the outfield players the
//! match needs fit, while it has fewer than 30 players.

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_rng::{Rng, scaled};
use openswos_team_resource::PlayerFlags;

use super::removal::remove_from_roster;
use super::{
    POSITION_SHIFT, Roster, RosterError, TRIAL_ROOM, TRIAL_SHIRT, WorldSquad, checked,
    free_squad_number, insert_place, ordered, record_of,
};
use crate::state::{CareerState, HeldTeam};
use crate::trialist::generate_trialist;
use crate::wages::update_wage;
use openswos_sim::{
    CareerLineUp, MatchTeam, StatusMode, StatusRules, available_keepers, available_starters,
};

/// The goalkeepers fit past which one on loan is dropped, and the least a match wants (`2`).
const KEEPERS: u16 = 2;

/// The outfield players fit past which one on loan is dropped (`16`).
const MOST_OUTFIELD: u16 = 16;

/// The goalkeeper's position, the outfield positions a trialist is drawn of
/// (`(Rand2() × 7 >> 8) + 1`).
const GOALKEEPER: u8 = 0;

/// See [`GOALKEEPER`].
const OUTFIELD_DRAWS: u32 = 7;

/// The starters (`11`; a training game's sides 22).
pub(crate) const STARTERS: u16 = 11;

/// The bench past the eleven a match lets keep one goalkeeper only (`baseCount - 11 <= 2`).
const SHORT_BENCH: u16 = 2;

/// The trialists' count's mode of Career+ (`trialist_count_mode` 1): a match counts injured and
/// suspended players out, a training game none.
const CAREER_PLUS: u16 = 1;

/// Where a new player of the club goes in its order (`Career_NewPlayerSquadPos`): a trialist's
/// place, after the starters and the primary slot's bench, at most after its players.
///
/// # Errors
///
/// [`RosterError::Entries`] when the primary slot is not a slot's bytes.
pub fn new_player_place(state: &CareerState) -> Result<u16, RosterError> {
    Ok(insert_place(state)?.min(state.scalars.career_num_players))
}

/// A trialist of position `position` joins the club for a match
/// (`TrainingMatch_AddTrialPlayerToSelectedTeam`): the first record the line-up does not field
/// his, kept for the training match (`TrainingMatch_SaveSelectedPlayerId`), marked a trialist,
/// his shirt 16, a free squad number when the club's record is the career's
/// (`free_squad_number`), his position (its bits only: the trialist's mark overwritten, as
/// upstream's), made a trialist (`generate_trialist`); last in the line-up, one more player; his
/// wage. His record.
///
/// # Errors
///
/// [`RosterError::Players`] past the line-up's last place, [`RosterError::Record`] when the
/// line-up fields all the club's records; as the trialist's and the wage's. The state is left
/// (the generators moved).
pub fn add_match_trialist<W: WorldSquad>(
    state: &mut CareerState,
    roster: &mut Roster<'_, W>,
    position: u8,
    rng: &mut Rng,
) -> Result<usize, RosterError> {
    let mut next = state.clone();
    let players = checked(&next)?;
    let fielded = &next.scalars.current_match_players[..players];
    let free = (0..=u8::MAX)
        .find(|record| !fielded.contains(record))
        .expect("a byte the line-up does not hold");
    let slot = record_of(free)?;
    let count = next.scalars.career_num_players;
    *next
        .scalars
        .training_match_saved_players
        .get_mut(players)
        .ok_or(RosterError::Players(count))? = free;
    let mut team = next.club_players()?;
    team.set_position_and_face(
        slot,
        team.position_and_face(slot) | PlayerFlags::TRIALIST.bits(),
    );
    team.set_shirt(slot, TRIAL_SHIRT);
    next.set_club_players(&team)?;
    let club = next.club_team()?;
    if next.scalars.sel_team_number == u16::from_be_bytes([club.country(), club.ordinal()]) {
        free_squad_number(&mut next, roster.numbering, slot)?;
    }
    let mut team = next.club_players()?;
    team.set_position_and_face(slot, position << POSITION_SHIFT);
    next.set_club_players(&team)?;
    generate_trialist(&mut next, roster.numbering, slot, rng)?;
    next.scalars.current_match_players[players] = free;
    next.scalars.career_num_players = count + 1;
    let facts = roster.world.wage_facts(&next, slot);
    update_wage(&mut next, roster.params, slot, facts)?;
    *state = next;
    Ok(slot)
}

/// The club's squad made ready for a match by trialists
/// (`TrainingMatch_AdjustSelectedTeamRosterForTrialists`), its counts of `team`'s players
/// (upstream's `teamPtr`) under `rules`, its bench `bench` (twice in a training game); none for a
/// national team's manager. A match's counts by the params' mode (Career+'s: a match's players out
/// for their cards and injuries, a training game's none; else the rules'). Not in a training
/// game: past two goalkeepers fit, the club's last goalkeeper on loan (not a world's B team's
/// call-up) dropped; past 16 outfield players fit, its last outfield player on loan. Then while
/// the club has fewer than 30 players: a trialist goalkeeper while fewer than two are fit (one
/// enough with a bench of 11 to 13), a trialist of a position drawn (1 to 7) while fewer
/// outfield players are fit than the eleven (22 in a training game) and the bench less two.
///
/// # Errors
///
/// As [`add_match_trialist`]'s, a count's (`RosterError::Counts`) and a removal's; the state
/// is left (the generators moved).
pub fn adjust_for_trialists<W: WorldSquad>(
    state: &mut CareerState,
    roster: &mut Roster<'_, W>,
    (team, rules, bench): (HeldTeam, StatusRules, u16),
    rng: &mut Rng,
) -> Result<(), RosterError> {
    if state.scalars.is_national_selector != 0 {
        return Ok(());
    }
    let mut next = state.clone();
    let training = rules.training;
    let bench = if training { bench << 1 } else { bench };
    let mode = if roster.params.unsigned(UnsignedKnob::TrialistCountMode) == CAREER_PLUS {
        if training {
            StatusMode::Injuries
        } else {
            StatusMode::Both
        }
    } else {
        rules.mode
    };
    let rules = StatusRules { mode, ..rules };
    if !training {
        if keepers_fit(&next, team, &rules)? > KEEPERS {
            drop_on_loan(&mut next, roster, true, rng)?;
        }
        if outfield_fit(&next, team, &rules)? > MOST_OUTFIELD {
            drop_on_loan(&mut next, roster, false, rng)?;
        }
    }
    while next.scalars.career_num_players < TRIAL_ROOM {
        let fit = keepers_fit(&next, team, &rules)?;
        if fit >= KEEPERS || (fit != 0 && bench.wrapping_sub(STARTERS) <= SHORT_BENCH) {
            break;
        }
        add_match_trialist(&mut next, roster, GOALKEEPER, rng)?;
    }
    let eleven = if training { STARTERS * 2 } else { STARTERS };
    let required = eleven.wrapping_add(bench.wrapping_sub(KEEPERS));
    while next.scalars.career_num_players < TRIAL_ROOM {
        if outfield_fit(&next, team, &rules)?.cast_signed() >= required.cast_signed() {
            break;
        }
        let draw = scaled(rng.rand2(), OUTFIELD_DRAWS);
        let position = u8::try_from(draw).expect("a draw of 7") + 1;
        add_match_trialist(&mut next, roster, position, rng)?;
    }
    *state = next;
    Ok(())
}

/// The club's last player of the club's order on loan (not a world's B team's call-up), a
/// goalkeeper (`keeper`) or an outfield player, dropped from its squad
/// (`Career_RemovePlayerFromSelectedTeamRoster`, by his record).
fn drop_on_loan<W: WorldSquad>(
    state: &mut CareerState,
    roster: &mut Roster<'_, W>,
    keeper: bool,
    rng: &mut Rng,
) -> Result<(), RosterError> {
    let players = state.club_players()?;
    for place in (0..usize::from(state.scalars.career_num_players)).rev() {
        let record = ordered(state, place)?;
        let face = players.position_and_face(record);
        if ((face >> POSITION_SHIFT) == GOALKEEPER) != keeper {
            continue;
        }
        if face & PlayerFlags::ON_LOAN.bits() != 0 && !roster.world.called_up(state, record) {
            return remove_from_roster(state, roster, record, rng);
        }
    }
    Ok(())
}

/// `team`'s goalkeepers fit under `rules` (`GetNumberOfAvailableSubstitutes`'s low word): the
/// club's of its line-up, the menus' current team's of its positions (`_playerPositions`,
/// `_numPlayers`), another's of its record's line-up.
fn keepers_fit(
    state: &CareerState,
    team: HeldTeam,
    rules: &StatusRules,
) -> Result<u16, RosterError> {
    let counted = match team {
        HeldTeam::Club => state.club_team()?,
        HeldTeam::Current => {
            let positions = &state.scalars.player_positions;
            let order = positions
                .as_slice()
                .try_into()
                .map_err(|_| RosterError::Entries(positions.len()))?;
            let line_up = CareerLineUp {
                order,
                players: state.scalars.num_players,
                form_modifiers: state.form_modifiers(),
            };
            MatchTeam::career(&state.teams.current, line_up)
        }
        HeldTeam::Selected(_) | HeldTeam::Tmd(_) | HeldTeam::File(_) => record_team(state, team)?,
    };
    Ok(available_keepers(&counted, rules)?.available)
}

/// `team`'s outfield players fit under `rules` (`GetNumberOfAvailableStartingPlayers`'s low
/// word): the club's of its line-up, another's (the menus' current team's too, as upstream's)
/// of its record's line-up.
fn outfield_fit(
    state: &CareerState,
    team: HeldTeam,
    rules: &StatusRules,
) -> Result<u16, RosterError> {
    let counted = match team {
        HeldTeam::Club => state.club_team()?,
        HeldTeam::Current | HeldTeam::Selected(_) | HeldTeam::Tmd(_) | HeldTeam::File(_) => {
            record_team(state, team)?
        }
    };
    Ok(available_starters(&counted, rules)?.available)
}

/// The record of `team` as a selected team's.
fn record_team(state: &CareerState, team: HeldTeam) -> Result<MatchTeam, RosterError> {
    state
        .held_record(team)
        .map(MatchTeam::selected)
        .ok_or(RosterError::Entries(state.teams.selected.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::CareerParams;
    use crate::roster::NoWorldSquad;
    use crate::roster::tests::{PLAYERS, career, fixed, numbering, with_roster};

    /// The rules of a match counting injuries (`mode` 0), not a training game.
    const MATCH: StatusRules = StatusRules {
        mode: StatusMode::Injuries,
        training: false,
        no_injuries_cards: false,
    };

    /// The bench of a match's five substitutes.
    const BENCH: u16 = 5;

    /// A player's injury keeping him out.
    const INJURED: u8 = 0x08;

    /// The career with the club's player of record `slot` given position and face `face`.
    fn with_face(mut state: CareerState, slot: usize, face: u8) -> CareerState {
        let mut team = state.club_team().expect("the club");
        team.set_position_and_face(slot, face);
        state.set_club(&team).expect("the club set");
        state
    }

    /// The club's goalkeepers' records (position 0 of every 8th).
    const KEEPER_RECORDS: [usize; 3] = [0, 8, 16];

    /// `adjust_for_trialists` of the club on `state` with `rules` and `bench`, the generator's
    /// draws all 0.
    fn adjust(state: &mut CareerState, rules: StatusRules, bench: u16) -> Result<(), RosterError> {
        with_roster(&numbering(false), |roster| {
            adjust_for_trialists(state, roster, (HeldTeam::Club, rules, bench), &mut fixed(0))
        })
    }

    #[test]
    fn a_new_player_goes_after_the_bench_at_most_after_the_squad() {
        let mut state = career();
        // Five legs past the eleven.
        assert_eq!(new_player_place(&state), Ok(16));
        state.scalars.career_num_players = 10;
        assert_eq!(new_player_place(&state), Ok(10));
    }

    #[test]
    fn a_match_s_trialist_takes_the_first_free_record_last_in_the_line_up() {
        let mut state = career();
        let record = with_roster(&numbering(false), |roster| {
            add_match_trialist(&mut state, roster, 3, &mut fixed(0))
        });
        assert_eq!(record, Ok(20));
        let scalars = &state.scalars;
        assert_eq!(scalars.career_num_players, PLAYERS + 1);
        assert_eq!(scalars.current_match_players[20], 20);
        assert_eq!(scalars.training_match_saved_players[20], 20);
        let team = state.club_team().expect("the club");
        assert_eq!(
            team.position_and_face(20),
            3 << POSITION_SHIFT | PlayerFlags::ON_LOAN.bits()
        );
        assert_eq!(team.shirt(20), TRIAL_SHIRT);
    }

    #[test]
    fn a_third_fit_goalkeeper_on_loan_is_dropped() {
        let loaned = KEEPER_RECORDS[2];
        let mut state = with_face(career(), loaned, PlayerFlags::ON_LOAN.bits());
        adjust(&mut state, MATCH, BENCH).expect("adjusted");
        assert_eq!(state.scalars.career_num_players, PLAYERS - 1);
        let fielded = &state.scalars.current_match_players[..usize::from(PLAYERS - 1)];
        assert!(!fielded.contains(&u8::try_from(loaned).expect("a record")));
        // A training game drops none, and wants 22 and its doubled bench less two: 30.
        let mut training = with_face(career(), loaned, PlayerFlags::ON_LOAN.bits());
        let rules = StatusRules {
            training: true,
            ..MATCH
        };
        adjust(&mut training, rules, BENCH).expect("adjusted");
        assert_eq!(training.scalars.career_num_players, TRIAL_ROOM);
    }

    #[test]
    fn trialist_goalkeepers_come_until_two_are_fit_one_with_a_short_bench() {
        let mut none = KEEPER_RECORDS.iter().fold(career(), |state, &slot| {
            with_face(state, slot, 1 << POSITION_SHIFT)
        });
        let mut short = none.clone();
        adjust(&mut none, MATCH, BENCH).expect("adjusted");
        assert_eq!(none.scalars.career_num_players, PLAYERS + 2);
        let team = none.club_team().expect("the club");
        assert_eq!(team.position_and_face(20) >> POSITION_SHIFT, GOALKEEPER);
        assert_eq!(team.position_and_face(21) >> POSITION_SHIFT, GOALKEEPER);
        // A bench of 12: one keeper enough; then 11 and 12 less two, 21, past the 20 fit: an
        // outfield trialist.
        adjust(&mut short, MATCH, STARTERS + 1).expect("adjusted");
        assert_eq!(short.scalars.career_num_players, PLAYERS + 2);
        let team = short.club_team().expect("the club");
        assert_eq!(team.position_and_face(20) >> POSITION_SHIFT, GOALKEEPER);
        assert_eq!(team.position_and_face(21) >> POSITION_SHIFT, 1);
    }

    #[test]
    fn trialists_come_until_the_outfield_the_match_needs_is_fit_at_most_30() {
        let mut state = career();
        // 11 and 25 less two: 34, past the 17 fit; trialists up to 30 players, each drawn the
        // first outfield position.
        adjust(&mut state, MATCH, 25).expect("adjusted");
        assert_eq!(state.scalars.career_num_players, TRIAL_ROOM);
        let team = state.club_team().expect("the club");
        assert_eq!(team.position_and_face(29) >> POSITION_SHIFT, 1);
    }

    #[test]
    fn career_plus_counts_a_match_s_injured_players_out() {
        let mut state = KEEPER_RECORDS[..2]
            .iter()
            .fold(career(), |mut state, &slot| {
                let mut team = state.club_team().expect("the club");
                team.set_cards_injuries(slot, INJURED);
                state.set_club(&team).expect("the club set");
                state
            });
        let cards = StatusRules {
            mode: StatusMode::Cards,
            ..MATCH
        };
        let mut original = state.clone();
        adjust(&mut original, cards, BENCH).expect("adjusted");
        assert_eq!(
            original.scalars.career_num_players, PLAYERS,
            "the cards' mode: all fit"
        );
        let params = CareerParams::of(Some(
            &<openswos_career_params_json_resource::CareerParamsJsonFormat as openswos_common::Importer>::import(
                b"{\"trialist_count_mode\": 1}",
            )
            .expect("params"),
        ));
        let numbering = numbering(false);
        let mut world = NoWorldSquad;
        let mut roster = Roster {
            params: &params,
            numbering: &numbering,
            world: &mut world,
        };
        adjust_for_trialists(
            &mut state,
            &mut roster,
            (HeldTeam::Club, cards, BENCH),
            &mut fixed(0),
        )
        .expect("adjusted");
        assert_eq!(
            state.scalars.career_num_players,
            PLAYERS + 1,
            "one keeper fit: another"
        );
    }

    #[test]
    fn a_national_team_s_manager_brings_none() {
        let mut state = career();
        state.scalars.is_national_selector = 1;
        let before = state.clone();
        adjust(&mut state, MATCH, 25).expect("none");
        assert_eq!(state, before);
    }

    #[test]
    fn another_team_s_counts_are_its_record_s() {
        let state = career();
        let selected = HeldTeam::Selected(0);
        // The selected team's 16 all goalkeepers (its records zeroed), none outfield.
        assert_eq!(keepers_fit(&state, selected, &MATCH), Ok(16));
        assert_eq!(outfield_fit(&state, selected, &MATCH), Ok(0));
        assert_eq!(
            keepers_fit(&state, HeldTeam::Selected(1), &MATCH),
            Err(RosterError::Entries(1))
        );
    }
}
