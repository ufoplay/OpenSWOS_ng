//! The season's trophies and the reputation (docs/PLAN.md M7 #3b; upstream src/career_status.c
//! `UpdateBoardConfidenceModifiers`, `UpdateCareerReputationBonuses`): a national team's
//! manager's qualifications (each tournament's qualifying, by the places of the qualifier he
//! plays), the trophies the club won in each competition in play and the bonuses they bring; the
//! reputation by the club's rank against the expected and by its trophies.
//!
//! What each competition in play is comes from the world's classes of its competitions
//! ([`Class`]): upstream's compiled ids (include/comp_identity.h), the world's data.

use super::national_season::SeasonKind;
use thiserror::Error;

use super::gate::{GateError, gate_base};
use super::state::CareerState;
use openswos_common::BugFixes;
use openswos_competition::place::{PlaceError, ROW_LEN, Searched, Zones, find_team};
use openswos_competition::running::RunningCompetition;
use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_competition::value::{Prices, average_price};
use openswos_competitions_json_resource::CompetitionType;
use openswos_math::{PERCENT, low_half, low_word};
pub use openswos_world::Class;

/// The competitions in play: the current one's class (`_currentCompetitionPtr`, the league's
/// slot's), the secondary's, the tertiary's and the European cups' when in play, and
/// a world's other confederation's tie's trophy tier (`Conti_TrophyTier`: none for -1); with
/// the original's bugs their trophies are counted without.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Played {
    /// The current competition's.
    pub current: Class,
    /// The secondary slot's, when in play.
    pub secondary: Option<Class>,
    /// The tertiary slot's, when in play.
    pub tertiary: Option<Class>,
    /// The European cups' slot's, when in play (`_quaternaryCompetitionPtr`).
    pub european: Option<Class>,
    /// The other confederation's tie's trophy tier.
    pub conti_tier: Option<u16>,
    /// The original's bugs the trophies are counted without.
    pub fixes: BugFixes,
}

/// The European cups' slot index of another confederation's tie, of its main cup.
const CONTI_SLOTS: [u16; 2] = [7, 8];

/// The European cups' slot index of a world's group contest (a title, not a cup).
pub(crate) const GROUP_CONTEST: u16 = 9;

/// The European cups' slot indices of a world's qualifying ties (4 to 6: their cups' tiers).
const QUALIFYING_TIES: u16 = 4;

/// The cups whose win is the major trophy (the European Cup, the Copa Libertadores).
const MAJOR_CUPS: [u16; 2] = [0, 3];

/// The cup whose win is the second cup bonus.
const SECOND_CUP: u16 = 2;

/// A national team's manager's reputation by his season's review (excellent to terrible:
/// `nationalSelectorSeasonReviewReputationDeltaTable`).
const NATIONAL_REVIEW: [i16; 5] = [5, 2, 0, -2, -5];

/// The most a national team's manager's reputation is.
const MOST_NATIONAL: i16 = 49;

/// What the lead over the national teams, in percent, is divided by: a half of it.
const RANK_DIVISOR: i32 = 200;

/// A trophy's reputation's shifts: most cups' and the league title's.
const CUP_SHIFT: u8 = 2;

/// See [`CUP_SHIFT`].
const TITLE_SHIFT: u8 = 3;

/// Why the season's trophies or the reputation cannot be reckoned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TrophyError {
    /// A slot's image is not a slot's.
    #[error("a competition slot of {0} bytes")]
    Slot(usize),
    /// The club's place cannot be found.
    #[error(transparent)]
    Place(#[from] PlaceError),
    /// A season's review past the verdicts (upstream reads past its table).
    #[error("a season's review of {0}")]
    Review(u16),
    /// The club is not in its league's places within the image.
    #[error("the club has no place in its league")]
    Standing,
    /// The league has no teams (upstream divides by them).
    #[error("a league of no teams")]
    Teams,
    /// The club's gate base cannot be reckoned.
    #[error(transparent)]
    Gate(#[from] GateError),
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] super::state::CareerStateError),
}

/// A slot of the state's.
fn slot(bytes: &[u8]) -> Result<SlotBuffer, TrophyError> {
    let image: &[u8; SLOT_LEN] = bytes
        .try_into()
        .map_err(|_| TrophyError::Slot(bytes.len()))?;
    Ok(SlotBuffer::from_image(image))
}

/// The season's trophies and qualifications (`UpdateBoardConfidenceModifiers`): a national
/// team's manager's qualifying flags (qualified as a host or a qualifier's team, past the stage
/// by the places of the qualifier he plays); then the trophies the club won, each competition's
/// winner the club: the current one's (none for a friendly, a tour or a qualifier; the
/// invitation's, the World Cup's, a continental cup's, else the league cup's), the secondary's
/// (none for a friendly or while the current one is a tour; else the minor trophy), the
/// tertiary's (the league title, but a friendly), the European cups' (the major trophy, or a cup
/// bonus, by the cup; none for another confederation's tie without its trophy, or a group
/// contest).
///
/// # Errors
///
/// A [`TrophyError`]; the state is left.
pub fn update_modifiers(
    state: &mut CareerState,
    played: &Played,
    zones: Zones<'_>,
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<(), TrophyError> {
    let mut next = state.clone();
    let scalars = &mut next.scalars;
    scalars.qualifying_stage_1_pending_flag0 = 0;
    scalars.qualifying_stage_1_pending_flag1 = 0;
    scalars.qualifying_stage_2_pending_flag0 = 0;
    scalars.qualifying_stage_2_pending_flag1 = 0;
    let club = scalars.sel_team_number;
    if scalars.is_national_selector != 0 {
        let primary = slot(&scalars.primary_competition_context)?;
        let Zones {
            splits,
            state: split,
            phases,
        } = zones;
        let mut qualifying = |hosts: &[u16], world: bool| {
            let zones = Zones {
                splits,
                state: &mut *split,
                phases,
            };
            qualified(
                &primary,
                (club, hosts),
                (played.current, world),
                zones,
                prices,
            )
        };
        let flags = scalars.some_team_flags;
        if flags & SeasonKind::WORLD_QUALIFYING != 0 {
            let hosts = [
                scalars.world_cup_qualifying_team,
                scalars.world_cup_host_team,
            ];
            match qualifying(&hosts, true)? {
                Some(true) => scalars.qualifying_stage_1_pending_flag0 = 1,
                Some(false) => scalars.qualifying_stage_2_pending_flag0 = 1,
                None => {}
            }
        }
        if flags & SeasonKind::CHAMPIONSHIP_QUALIFYING != 0 {
            let hosts = [scalars.euro_championship_qual_team];
            match qualifying(&hosts, false)? {
                Some(true) => scalars.qualifying_stage_1_pending_flag1 = 1,
                Some(false) => scalars.qualifying_stage_2_pending_flag1 = 1,
                None => {}
            }
        }
    }
    winners(&mut next, played)?;
    *state = next;
    Ok(())
}

/// Whether the club qualified for a tournament (a host's or a qualifier's team) or not (past
/// its qualifier's stage, or out of its places), the current competition its qualifier
/// (`world`: the World Cup's, else the European Championship's); none when it is not, or the
/// qualifier has no group stage.
fn qualified(
    primary: &SlotBuffer,
    (club, hosts): (u16, &[u16]),
    (current, world): (Class, bool),
    zones: Zones<'_>,
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<Option<bool>, TrophyError> {
    if hosts.contains(&club) {
        return Ok(Some(true));
    }
    let places = match (current, world) {
        (Class::WorldCupQualifier(places), true)
        | (Class::ChampionshipQualifier(places), false) => places,
        (
            Class::Friendly
            | Class::Tour
            | Class::Invitation
            | Class::WorldCup
            | Class::ContinentalCup
            | Class::WorldCupQualifier(_)
            | Class::ChampionshipQualifier(_)
            | Class::Other,
            _,
        ) => return Ok(None),
    };
    let found = find_team(
        Searched::Slot(primary),
        club,
        (true, false),
        Some(zones),
        prices,
    )?;
    Ok(if found.found_index {
        Some(false)
    } else if !found.group_stage {
        None
    } else {
        Some(found.place < places)
    })
}

/// The trophies the club won in each competition in play.
fn winners(state: &mut CareerState, played: &Played) -> Result<(), TrophyError> {
    let scalars = &mut state.scalars;
    let club = scalars.sel_team_number;
    let winner = |bytes: &[u8]| -> Result<bool, TrophyError> {
        Ok(slot(bytes)?.tournament().winner_team() == club)
    };
    scalars.won_world_cup = 0;
    scalars.won_continental_cup = 0;
    scalars.won_invitation_tournament = 0;
    scalars.play_win_cup_animation = 0;
    let current = played.current;
    if winner(&scalars.primary_competition_context)?
        && !matches!(current, Class::Friendly | Class::Tour)
        && !current.qualifier()
    {
        match current {
            Class::Invitation => scalars.won_invitation_tournament = 1,
            Class::WorldCup => scalars.won_world_cup = 1,
            Class::ContinentalCup => scalars.won_continental_cup = 1,
            Class::Friendly
            | Class::Tour
            | Class::WorldCupQualifier(_)
            | Class::ChampionshipQualifier(_)
            | Class::Other => scalars.play_win_cup_animation = 1,
        }
    }
    scalars.minor_trophy_bonus_active = 0;
    if let Some(secondary) = played.secondary {
        // A tour's trophy is none; the original tests the current competition for being one,
        // not the secondary.
        let tour = if played.fixes.contains(BugFixes::TOUR_TROPHIES) {
            secondary
        } else {
            current
        };
        if winner(&scalars.competition_context)?
            && secondary != Class::Friendly
            && tour != Class::Tour
        {
            match secondary {
                Class::Invitation => scalars.won_invitation_tournament = 1,
                Class::ContinentalCup => scalars.won_continental_cup = 1,
                Class::Friendly
                | Class::Tour
                | Class::WorldCup
                | Class::WorldCupQualifier(_)
                | Class::ChampionshipQualifier(_)
                | Class::Other => scalars.minor_trophy_bonus_active = 1,
            }
        }
    }
    scalars.league_title_bonus_active = 0;
    if let Some(tertiary) = played.tertiary
        && winner(&scalars.tertiary_competition_context)?
        && tertiary != Class::Friendly
    {
        scalars.league_title_bonus_active = 1;
    }
    scalars.major_trophy_bonus_active = 0;
    scalars.cup_bonus_1_active = 0;
    scalars.cup_bonus_2_active = 0;
    if played.european.is_none() || !winner(&scalars.euro_cups_competition_context)? {
        return Ok(());
    }
    let index = scalars.euro_cup_slot_index;
    let conti = CONTI_SLOTS.contains(&index);
    if conti && played.conti_tier.is_none() || index == GROUP_CONTEST {
        return Ok(());
    }
    let cup = match played.conti_tier {
        Some(tier) if conti => tier,
        Some(_) | None if index >= QUALIFYING_TIES => index - QUALIFYING_TIES,
        Some(_) | None => index,
    };
    if MAJOR_CUPS.contains(&cup) {
        scalars.major_trophy_bonus_active = 1;
    } else if cup == SECOND_CUP {
        scalars.cup_bonus_2_active = 1;
    } else {
        scalars.cup_bonus_1_active = 1;
    }
    Ok(())
}

/// The reputation's season (`UpdateCareerReputationBonuses`): a national team's manager's by
/// his review (0 to 49); the club's by its rank's lead over the expected (a league's, not a
/// tournament's: the lead in percent of the teams, by its gate base, a 200th); each trophy's,
/// its slot's trophy points a quarter (the league title's an eighth), the trophies counted.
///
/// # Errors
///
/// A [`TrophyError`]; the state is left.
pub fn update_reputation(state: &mut CareerState, played: &Played) -> Result<(), TrophyError> {
    let mut next = state.clone();
    let scalars = &mut next.scalars;
    if scalars.is_national_selector != 0 {
        let review = scalars.season_review;
        let delta = NATIONAL_REVIEW
            .get(usize::from(review))
            .ok_or(TrophyError::Review(review))?;
        let points = scalars
            .national_selector_reputation_points
            .cast_signed()
            .wrapping_add(*delta)
            .clamp(0, MOST_NATIONAL);
        scalars.national_selector_reputation_points = points.cast_unsigned();
    }
    let primary = slot(&scalars.primary_competition_context)?;
    let league = primary.competition();
    if league.kind() != Some(CompetitionType::Tournament) {
        let club = next.club_team()?;
        let gate = gate_base(average_price(&std::array::from_fn(|slot| {
            club.price(slot).cast_unsigned()
        })))?;
        let scalars = &mut next.scalars;
        let rank = standing(&league, scalars.sel_team_number)?;
        let lead =
            low_half(i32::from(scalars.expected_league_rank_index.cast_signed()) - i32::from(rank));
        let teams = i32::from(league.num_teams());
        if teams == 0 {
            return Err(TrophyError::Teams);
        }
        let percent = low_half(i32::from(lead) * PERCENT.cast_signed() / teams);
        let delta = low_half(i32::from(percent) * i32::from(gate.cast_signed()) / RANK_DIVISOR);
        scalars.career_reputation_points = scalars.career_reputation_points.wrapping_add(delta);
    }
    let scalars = &mut next.scalars;
    let points = |bytes: &[u8]| -> Result<i16, TrophyError> {
        Ok(i16::from(
            slot(bytes)?.tournament().avg_skill().cast_signed(),
        ))
    };
    let mut gained: Vec<(i16, u8)> = Vec::new();
    if scalars.won_world_cup != 0 {
        gained.push((points(&scalars.primary_competition_context)?, CUP_SHIFT));
    }
    if scalars.won_continental_cup != 0 {
        let bytes = if played.current == Class::ContinentalCup {
            &scalars.primary_competition_context
        } else {
            &scalars.competition_context
        };
        gained.push((points(bytes)?, CUP_SHIFT));
    }
    if scalars.play_win_cup_animation != 0 {
        scalars.win_cup_bonus_count = scalars.win_cup_bonus_count.wrapping_add(1);
        gained.push((points(&scalars.primary_competition_context)?, CUP_SHIFT));
    }
    if scalars.minor_trophy_bonus_active != 0 {
        scalars.minor_trophy_bonus_count = scalars.minor_trophy_bonus_count.wrapping_add(1);
        gained.push((points(&scalars.competition_context)?, CUP_SHIFT));
    }
    if scalars.league_title_bonus_active != 0 {
        gained.push((points(&scalars.tertiary_competition_context)?, TITLE_SHIFT));
    }
    if scalars.major_trophy_bonus_active != 0
        || scalars.cup_bonus_1_active != 0
        || scalars.cup_bonus_2_active != 0
    {
        scalars.major_trophy_bonus_count = scalars.major_trophy_bonus_count.wrapping_add(1);
        gained.push((points(&scalars.euro_cups_competition_context)?, CUP_SHIFT));
    }
    for (points, shift) in gained {
        scalars.career_reputation_points = scalars
            .career_reputation_points
            .wrapping_add(points >> shift);
    }
    *state = next;
    Ok(())
}

/// The club's place in its league's order by standing: the first whose row's team it is
/// (upstream's search has no end but the club).
fn standing(league: &RunningCompetition, club: u16) -> Result<i16, TrophyError> {
    for place in 0.. {
        if !RunningCompetition::has_team_entry(place) {
            return Err(TrophyError::Standing);
        }
        let entry = i32::from(league.team_entry_offset(place).cast_signed()).cast_unsigned();
        let row = usize::from(low_word(entry / ROW_LEN));
        if !RunningCompetition::has_league_team(row) {
            return Err(TrophyError::Standing);
        }
        if u16::from_be_bytes(league.league_team(row)) == club {
            return i16::try_from(place).map_err(|_| TrophyError::Standing);
        }
    }
    Err(TrophyError::Standing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Contests, Markets, SeasonTotals, Teams};
    use openswos_career_save_resource::CareerScalars;
    use openswos_competition::league::split::SplitState;
    use openswos_competition::league_phase::PhaseContests;
    use openswos_competition::running::IMAGE_LEN;
    use openswos_sim::CAREER_RECORD_LEN;

    /// The club's number.
    const CLUB: u16 = 0xFF01;

    /// A league slot of four, the club third, its winner `winner` and its trophy points.
    fn league(winner: u16, points: u8) -> Vec<u8> {
        let mut competition = RunningCompetition::default();
        competition.set_num_teams(4);
        competition.set_winner_team(winner);
        competition.set_avg_skill(points);
        for place in 0..4u16 {
            let index = usize::from(place);
            competition.set_team_entry_offset(index, place * 18);
            let number = if place == 2 { CLUB } else { place + 1 };
            competition.set_league_team(index, number.to_be_bytes());
        }
        let mut image = vec![0; SLOT_LEN];
        image[..IMAGE_LEN].copy_from_slice(competition.image());
        image
    }

    fn state() -> CareerState {
        let scalars = CareerScalars {
            sel_team_number: CLUB,
            primary_competition_context: league(CLUB, 40),
            competition_context: league(0, 20),
            tertiary_competition_context: league(CLUB, 16),
            euro_cups_competition_context: league(CLUB, 12),
            current_match_players: (0..32).collect(),
            expected_league_rank_index: 3,
            ..CareerScalars::default()
        };
        CareerState {
            scalars,
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams::default(),
            contests: Contests::default(),
            seasons: Vec::new().into(),
            world: Default::default(),
        }
    }

    fn played(current: Class) -> Played {
        Played {
            current,
            secondary: Some(Class::Other),
            tertiary: Some(Class::Other),
            european: Some(Class::Other),
            conti_tier: None,
            fixes: BugFixes::default(),
        }
    }

    fn modifiers(state: &mut CareerState, played: &Played) -> Result<(), TrophyError> {
        let mut split = SplitState::default();
        let zones = Zones {
            splits: &[],
            state: &mut split,
            phases: &PhaseContests::none(),
        };
        update_modifiers(state, played, zones, &|_| Some([0; 16]))
    }

    #[test]
    fn the_club_s_trophies_are_its_competitions_won() {
        let mut state = state();
        modifiers(&mut state, &played(Class::Other)).expect("set");
        let scalars = &state.scalars;
        assert_eq!(scalars.play_win_cup_animation, 1, "the league cup");
        assert_eq!(
            scalars.minor_trophy_bonus_active, 0,
            "the secondary not won"
        );
        assert_eq!(scalars.league_title_bonus_active, 1);
        assert_eq!(scalars.major_trophy_bonus_active, 1, "the European Cup");
        let mut state = self::state();
        modifiers(&mut state, &played(Class::WorldCup)).expect("set");
        assert_eq!(state.scalars.won_world_cup, 1);
        assert_eq!(state.scalars.play_win_cup_animation, 0);
        let mut state = self::state();
        modifiers(&mut state, &played(Class::Friendly)).expect("set");
        assert_eq!(
            state.scalars.play_win_cup_animation, 0,
            "a friendly is no trophy"
        );
    }

    #[test]
    fn a_european_cup_s_bonus_is_by_its_index() {
        for (index, (major, first, second)) in [
            (0, (1, 0, 0)),
            (1, (0, 1, 0)),
            (2, (0, 0, 1)),
            (6, (0, 0, 1)),
        ] {
            let mut state = state();
            state.scalars.euro_cup_slot_index = index;
            modifiers(&mut state, &played(Class::Other)).expect("set");
            let scalars = &state.scalars;
            assert_eq!(
                (
                    scalars.major_trophy_bonus_active,
                    scalars.cup_bonus_1_active,
                    scalars.cup_bonus_2_active
                ),
                (major, first, second),
                "index {index}"
            );
        }
        let mut state = state();
        state.scalars.euro_cup_slot_index = GROUP_CONTEST;
        modifiers(&mut state, &played(Class::Other)).expect("set");
        assert_eq!(
            state.scalars.major_trophy_bonus_active, 0,
            "a group contest"
        );
    }

    #[test]
    fn a_national_manager_qualifies_by_his_qualifier_s_places() {
        let mut state = state();
        state.scalars.is_national_selector = 1;
        state.scalars.some_team_flags = SeasonKind::WORLD_QUALIFYING;
        state.scalars.world_cup_host_team = CLUB;
        modifiers(&mut state, &played(Class::WorldCupQualifier(2))).expect("set");
        assert_eq!(
            state.scalars.qualifying_stage_1_pending_flag0, 1,
            "the hosts"
        );
        let mut state = self::state();
        state.scalars.is_national_selector = 1;
        state.scalars.some_team_flags = SeasonKind::WORLD_QUALIFYING;
        modifiers(&mut state, &played(Class::WorldCupQualifier(2))).expect("set");
        // The league's group stage flag: its fewest substitutes are none.
        assert_eq!(
            state.scalars.qualifying_stage_2_pending_flag0, 1,
            "third of 2 places"
        );
    }

    #[test]
    fn the_reputation_is_the_rank_s_lead_and_the_trophies() {
        let mut state = state();
        state.scalars.play_win_cup_animation = 1;
        state.scalars.league_title_bonus_active = 1;
        update_reputation(&mut state, &played(Class::Other)).expect("set");
        // The rank's lead (1 of 4: 25 %) by the gate base (49,152, signed: -16,384) a 200th;
        // the league cup's 40 / 4, the title's 16 / 8.
        let lead = i16::try_from(25 * -16_384 / 200).expect("small");
        assert_eq!(state.scalars.career_reputation_points, lead + 10 + 2);
        assert_eq!(state.scalars.win_cup_bonus_count, 1);
        let mut state = self::state();
        state.scalars.is_national_selector = 1;
        state.scalars.national_selector_reputation_points = 48;
        update_reputation(&mut state, &played(Class::Other)).expect("set");
        assert_eq!(
            state.scalars.national_selector_reputation_points, 49,
            "at most 49"
        );
    }

    #[test]
    fn a_tour_won_is_no_trophy_and_a_cup_beside_a_tour_is_one() {
        // Whether the second competition's win counts, the classes the two's, under `fixes`.
        let counts = |current: Class, secondary: Class, fixes: BugFixes| {
            let mut state = state();
            state.scalars.competition_context = league(CLUB, 20);
            let played = Played {
                secondary: Some(secondary),
                fixes,
                ..played(current)
            };
            winners(&mut state, &played).expect("its slots");
            state.scalars.minor_trophy_bonus_active == 1
        };
        let original = BugFixes::all() - BugFixes::TOUR_TROPHIES;
        for fixes in [BugFixes::default(), original] {
            assert!(counts(Class::Other, Class::Other, fixes));
            assert!(!counts(Class::Other, Class::Friendly, fixes));
            assert!(!counts(Class::Tour, Class::Tour, fixes));
        }
        assert!(counts(Class::Tour, Class::Other, BugFixes::default()));
        assert!(!counts(Class::Other, Class::Tour, BugFixes::default()));
        assert!(!counts(Class::Tour, Class::Other, original));
        assert!(counts(Class::Other, Class::Tour, original));
    }
}
