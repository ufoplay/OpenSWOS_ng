//! The manager's record of the season shown (docs/PLAN.md M7 #8i2; upstream src/statistics.c
//! `Career_StorePromotionRelegationInSeasonInfo`, `EncodeCompetitionPositionForSeasonInfo`,
//! `Career_FillCurrentSeasonInfo`): its row of the career's seasons ([`CareerState::seasons`],
//! [`CareerState::current_season`]) filled as the season's end and the menus fill it: the
//! trophies won, the manager's status, the season's totals, the club's best scorers, the club's
//! result in each competition in play, a national team's manager's qualifying; a promotion or a
//! relegation.
//!
//! A world's own trophies come from its components ([`RecordComponents`]: World 2026-27's Super
//! Cups, titles won after the league, league phases, other confederations' cups); World
//! 1996-97's give none.

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_common::code_enum;
use openswos_competition::super_cup::TieKind;
use openswos_competitions_json_resource::CompetitionType;
use openswos_save_json_resource::SaveString;
use openswos_team_resource::PLAYER_NAME_LEN;
use thiserror::Error;

use super::match_stats::Game;
use super::params::CareerParams;
use super::state::{CareerState, CareerStateError};
use super::trophies::{Class, Played, TrophyError, update_modifiers};
use openswos_competition::league::split::zones::zone_record;
use openswos_competition::place::{PlaceError, Searched, Zones, find_team};
use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_competition::tournament::TournamentState;
use openswos_competition::value::Prices;
use openswos_sim::CAREER_LINE_UP;

code_enum! {
    /// What a season came to in its record (`tournamentStatus`): a club's, or a national team's
    /// in his qualifier.
    pub(crate) enum SeasonStatus: u8 {
        /// Neither up nor down; a national team qualified, or out.
        None = 0,
        /// A national team's qualifier under way.
        Qualifying = 1,
        /// A national team's qualifier past its first stage.
        PastFirstStage = 2,
        /// Promoted.
        Promoted = 3,
        /// Relegated.
        Relegated = 4,
    }
}

code_enum! {
    /// The manager's status in a season's record (`managerStatus`).
    pub(crate) enum ManagerStatus: i8 {
        /// In his job.
        None = 0,
        /// A new job accepted.
        Accepted = 1,
        /// His career's last season finished.
        LastSeason = 2,
        /// Sacked.
        Sacked = -1,
    }
}

/// The trophies' flags (`trophyFlags`): the World Cup, a continental cup, the major trophy, the
/// second cup bonus, the first, the top division's league cup, a lower division's, the minor
/// trophy, the league title, the invitation tournament.
const WORLD_CUP: u16 = 1 << 0;

/// See [`WORLD_CUP`].
const CONTINENTAL_CUP: u16 = 1 << 1;

/// See [`WORLD_CUP`].
const MAJOR_TROPHY: u16 = 1 << 2;

/// See [`WORLD_CUP`].
const SECOND_CUP: u16 = 1 << 3;

/// See [`WORLD_CUP`].
const FIRST_CUP: u16 = 1 << 4;

/// See [`WORLD_CUP`].
const TOP_LEAGUE_CUP: u16 = 1 << 5;

/// See [`WORLD_CUP`].
const LOWER_LEAGUE_CUP: u16 = 1 << 6;

/// See [`WORLD_CUP`].
const MINOR_TROPHY: u16 = 1 << 7;

/// See [`WORLD_CUP`].
const LEAGUE_TITLE: u16 = 1 << 8;

/// See [`WORLD_CUP`].
const INVITATION: u16 = 1 << 9;

/// The bits past which a trophy's bit sets none (a word's).
const WORD_BITS: u8 = 16;

/// The European cups' slot indices of a world's qualifying ties (4 to 6: their cups' tiers, the
/// index less four).
pub(crate) const QUALIFYING_TIES: std::ops::RangeInclusive<u16> = 4..=6;

/// The European cups' tiers a league phase's cups swap the trophies of (the Europa League's,
/// the Conference League's).
const SWAPPED_TIERS: [u16; 2] = [1, 2];

/// A result's codes (the record's menu's labels): a league not started, the club out of a cup
/// or a tournament under way, a runner-up, a semi-final's, a quarter-final's, a third place, a
/// fourth; a round's first code (less the round).
const NOT_STARTED: i16 = -106;

/// See [`NOT_STARTED`].
const OUT: i16 = -104;

/// See [`NOT_STARTED`].
const RUNNER_UP: i16 = -100;

/// See [`NOT_STARTED`].
const SEMI_FINAL: i16 = -101;

/// See [`NOT_STARTED`].
const QUARTER_FINAL: i16 = -102;

/// See [`NOT_STARTED`].
const THIRD: i16 = -103;

/// See [`NOT_STARTED`].
const FOURTH: i16 = -105;

/// See [`NOT_STARTED`].
const ROUNDS: i16 = 110;

/// A cup's places a round's code is given past (its quarter-finalists').
const QUARTER_FINALISTS: i16 = 8;

/// A cup's semi-finalists' last place; its final's two.
const SEMI_FINALISTS: i16 = 4;

/// See [`SEMI_FINALISTS`].
const FINALISTS: i16 = 2;

/// A tournament's third place and fourth, a third place's tie their codes when it plays one.
const THIRD_PLACE: i16 = 3;

/// See [`THIRD_PLACE`].
const FOURTH_PLACE: i16 = 4;

/// A knockout stage's teams its codes are a final's, a semi-final's, a quarter-final's.
const STAGE_TEAMS: [(u16, i16); 3] = [(2, RUNNER_UP), (4, SEMI_FINAL), (8, QUARTER_FINAL)];

/// A player's goals' columns (`goalStats[4]`).
pub(crate) const GOAL_COLUMNS: usize = 4;

/// What a world's own components add to the season's trophies (upstream World 2026-27's
/// src/world_supercup.c, world_playoff.c, league_phase.c, conti_season.c): World 1996-97's none.
pub trait RecordComponents {
    /// Whether the club won the world's Super Cup `cup` this season (`SuperCup_RecordLine`).
    fn super_cup_won(&self, cup: TieKind) -> bool;

    /// Whether the club won a title of the league after it (`WorldPlayoff_TitleWon`: a title
    /// play-off, an Apertura or a Clausura, a group contest).
    fn title_won(&self) -> bool;

    /// Whether the European cups play league phases (`LeaguePhase_IsCup(0)`).
    fn league_phases(&self) -> bool;

    /// The trophy's bit another confederation's cup won in the European cups' slot gives
    /// (`Conti_TrophyBit`), none for none.
    fn conti_trophy_bit(&self) -> Option<u8>;
}

/// Why the season's record cannot be filled as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SeasonRecordError {
    /// The season shown past the seasons, or the club's line-up not its places'.
    #[error(transparent)]
    State(#[from] CareerStateError),
    /// The season's trophies.
    #[error(transparent)]
    Trophies(#[from] TrophyError),
    /// The club's place in a competition.
    #[error(transparent)]
    Place(#[from] PlaceError),
    /// A slot's image is not a slot's.
    #[error("a competition slot of {0} bytes")]
    Slot(usize),
    /// A player's place past the club's line-up, or his record past the club's (upstream reads
    /// past them).
    #[error("place {0} past the club's players")]
    Player(usize),
    /// A player's name without its terminator (upstream copies on).
    #[error("a player's name past its bytes")]
    Name,
    /// A tournament's stage found past its stages (upstream reads the bytes there).
    #[error("a tournament's stage past its stages")]
    Stage,
}

/// The season shown's promotion or relegation into its record
/// (`Career_StorePromotionRelegationInSeasonInfo`): none for a sacked manager; a promotion's
/// (its animation due), else a relegation's, its status.
///
/// # Errors
///
/// [`SeasonRecordError::State`] past the seasons; the state is left.
pub fn store_promotion(state: &mut CareerState) -> Result<(), SeasonRecordError> {
    let scalars = &state.scalars;
    if scalars.youre_sacked != 0 {
        return Ok(());
    }
    let status = if scalars.play_promoted_animation != 0 {
        SeasonStatus::Promoted
    } else if scalars.play_relegated_animation != 0 {
        SeasonStatus::Relegated
    } else {
        return Ok(());
    };
    state.current_season_mut()?.tournament_status = status.into();
    Ok(())
}

/// The season shown's record filled (`Career_FillCurrentSeasonInfo`; none but a career's): the
/// season's trophies reckoned first ([`update_modifiers`]); the trophies' flags (each the
/// flags' won, the league cup's the top division's or a lower one's; a world's Super Cups the
/// league title's and the continental cup's, a title won after the league its division's league
/// cup's, a league phase's cups each other's, another confederation's cup its own bit); the
/// manager's status (the career's last season finished, sacked); the board's totals; the club's
/// best scorer by his goals (two alike both, more `several`); then the club's result in each
/// competition in play whose line the record names, the primary's in its zone (a world's league
/// in zones), and a national team's manager's qualifying.
///
/// # Errors
///
/// A [`SeasonRecordError`]; the state is left (a world's zones' state as the search leaves it).
pub fn fill_current_season<C: RecordComponents>(
    state: &mut CareerState,
    (game, params, played): (Game, &CareerParams, &Played),
    (components, several): (&C, &[u8]),
    zones: Zones<'_>,
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<(), SeasonRecordError> {
    match game {
        Game::Career => {}
        Game::Season => return Ok(()),
    }
    let Zones {
        splits,
        state: split,
        phases,
    } = zones;
    let mut next = state.clone();
    update_modifiers(
        &mut next,
        played,
        Zones {
            splits,
            state: &mut *split,
            phases,
        },
        prices,
    )?;
    let scalars = &next.scalars;
    let flags = trophy_flags(&next, components);
    let last = u32::from(scalars.current_season_showing) + 1
        == u32::from(params.unsigned(UnsignedKnob::NumSeasons));
    let finished = last && scalars.season_finished != 0;
    let sacked = scalars.youre_sacked != 0;
    let (goals, best, second) = best_scorers(&next, several)?;
    let club = scalars.sel_team_number;
    let selector = scalars.is_national_selector != 0;
    let primary = slot(&scalars.primary_competition_context)?;
    let found = find_team(
        Searched::Slot(&primary),
        club,
        (selector, false),
        Some(Zones {
            splits,
            state: &mut *split,
            phases,
        }),
        prices,
    )?;
    let place = found.place.cast_signed();
    let primary_result = if place >= 0 {
        let code = encode(&primary, (place, found.found_index), played.current)?;
        Some(zone_record(split, low_byte(code)))
    } else {
        None
    };
    let others = [
        (played.secondary, &scalars.competition_context),
        (played.tertiary, &scalars.tertiary_competition_context),
        (played.european, &scalars.euro_cups_competition_context),
    ];
    let record = next.current_season()?;
    let lines = [&record.cup_1, &record.cup_2, &record.cup_3];
    let mut results = [None; 3];
    for ((result, (class, bytes)), line) in results.iter_mut().zip(others).zip(lines) {
        let Some(class) = class else {
            continue;
        };
        if line.as_bytes().is_empty() {
            continue;
        }
        let other = slot(bytes)?;
        let found = find_team(
            Searched::Slot(&other),
            club,
            (selector, false),
            Some(Zones {
                splits,
                state: &mut *split,
                phases,
            }),
            prices,
        )?;
        let code = encode(
            &other,
            (found.place.cast_signed(), found.found_index),
            class,
        )?;
        *result = Some(low_byte(code));
    }
    let status = qualifying(&next, played.current, primary_result.is_some());
    let mut board = [0; BOARD_COUNTS];
    for (count, value) in board.iter_mut().zip(board_counts(&next)) {
        *count = value.to_le_bytes()[0];
    }
    let (scored, taken) = (
        next.scalars.board_confidence_value_0,
        next.scalars.board_confidence_value_1,
    );
    let record = next.current_season_mut()?;
    record.trophy_flags = flags;
    if finished {
        record.manager_status = ManagerStatus::LastSeason.into();
    }
    if sacked {
        record.manager_status = ManagerStatus::Sacked.into();
    }
    let [
        games,
        wins,
        drawn,
        lost,
        friendly_wins,
        friendly_draws,
        friendly_lost,
        tour_wins,
        tour_draws,
        tour_lost,
    ] = board;
    record.total_games = games;
    record.total_wins = wins;
    record.total_drawn = drawn;
    record.total_lost = lost;
    record.total_goals_scored = scored;
    record.total_goals_taken = taken;
    record.friendly_wins = friendly_wins;
    record.friendly_draws = friendly_draws;
    record.friendly_lost = friendly_lost;
    record.tour_wins = tour_wins;
    record.tour_draws = tour_draws;
    record.tour_lost = tour_lost;
    record.best_scorer_goals = goals;
    record.best_scorer_name = best;
    record.second_scorer_name = second;
    if let Some(result) = primary_result {
        record.comp_1_result = result;
    }
    let [second_result, third_result, fourth_result] = results;
    if let Some(result) = second_result {
        record.comp_2_result = result;
    }
    if let Some(result) = third_result {
        record.comp_3_result = result;
    }
    if let Some(result) = fourth_result {
        record.comp_4_result = result;
    }
    record.tournament_status = status.into();
    *state = next;
    Ok(())
}

/// The board's counts the record keeps, each in a byte (`_boardConfidenceMod0`…`9`): the games,
/// the wins, the draws, the defeats; the friendlies' wins, draws and defeats; the tours'.
const BOARD_COUNTS: usize = 10;

/// The board's counts of `state`, in the record's order.
fn board_counts(state: &CareerState) -> [u16; BOARD_COUNTS] {
    let scalars = &state.scalars;
    [
        scalars.board_confidence_mod_0,
        scalars.board_confidence_mod_1,
        scalars.board_confidence_mod_2,
        scalars.board_confidence_mod_3,
        scalars.board_confidence_mod_4,
        scalars.board_confidence_mod_5,
        scalars.board_confidence_mod_6,
        scalars.board_confidence_mod_7,
        scalars.board_confidence_mod_8,
        scalars.board_confidence_mod_9,
    ]
}

/// The trophies' flags of `state`'s season, a world's own components' with them.
fn trophy_flags<C: RecordComponents>(state: &CareerState, components: &C) -> u16 {
    let scalars = &state.scalars;
    let won = [
        (scalars.won_world_cup, WORLD_CUP),
        (scalars.won_continental_cup, CONTINENTAL_CUP),
        (scalars.major_trophy_bonus_active, MAJOR_TROPHY),
        (scalars.cup_bonus_2_active, SECOND_CUP),
        (scalars.cup_bonus_1_active, FIRST_CUP),
    ];
    let league_cup = if scalars.current_division_index == 0 {
        TOP_LEAGUE_CUP
    } else {
        LOWER_LEAGUE_CUP
    };
    let later = [
        (scalars.play_win_cup_animation, league_cup),
        (scalars.minor_trophy_bonus_active, MINOR_TROPHY),
        (scalars.league_title_bonus_active, LEAGUE_TITLE),
        (scalars.won_invitation_tournament, INVITATION),
    ];
    let mut flags = won
        .into_iter()
        .chain(later)
        .filter(|&(active, _)| active != 0)
        .fold(0, |flags, (_, bit)| flags | bit);
    if components.super_cup_won(TieKind::National) {
        flags |= LEAGUE_TITLE;
    }
    if components.super_cup_won(TieKind::Uefa) {
        flags |= CONTINENTAL_CUP;
    }
    if flags & (TOP_LEAGUE_CUP | LOWER_LEAGUE_CUP) == 0 && components.title_won() {
        flags |= league_cup;
    }
    let index = scalars.euro_cup_slot_index;
    let tier = if QUALIFYING_TIES.contains(&index) {
        index - QUALIFYING_TIES.start()
    } else {
        index
    };
    if SWAPPED_TIERS.contains(&tier)
        && index <= *QUALIFYING_TIES.end()
        && components.league_phases()
        && (flags & SECOND_CUP == 0) != (flags & FIRST_CUP == 0)
    {
        flags ^= SECOND_CUP | FIRST_CUP;
    }
    let cups = MAJOR_TROPHY | SECOND_CUP | FIRST_CUP;
    if flags & cups != 0
        && let Some(bit) = components.conti_trophy_bit()
    {
        // Faithful to the original: a bit past the word's sets none (the C's int truncated).
        let own = if bit < WORD_BITS { 1 << bit } else { 0 };
        flags = (flags & !cups) | own;
    }
    flags
}

/// The club's best scorers by their goals in every competition (its players from its last place
/// to its first, a later tie the best, the one before it the second; a tie of three or more,
/// or no players, `several`): their goals and names.
fn best_scorers(
    state: &CareerState,
    several: &[u8],
) -> Result<(u16, SaveString, SaveString), SeasonRecordError> {
    let team = state.club_players()?;
    let order = state.club_order();
    let players = state.scalars.career_num_players.cast_signed();
    let mut best: u16 = 0;
    let mut count: u16 = 0;
    let mut first = None;
    let mut second = None;
    for place in (0..usize::try_from(players).unwrap_or(0)).rev() {
        let record = usize::from(*order.get(place).ok_or(SeasonRecordError::Player(place))?);
        if record >= CAREER_LINE_UP {
            return Err(SeasonRecordError::Player(place));
        }
        let goals: u16 = (0..GOAL_COLUMNS)
            .map(|column| u16::from(team.goals(record, column)))
            .sum();
        if goals > best {
            count = 1;
            best = goals;
            first = Some(record);
        } else if goals == best {
            count += 1;
            second = first;
            first = Some(record);
        }
    }
    let name = |record: Option<usize>| -> Result<SaveString, SeasonRecordError> {
        let Some(record) = record else {
            return Ok(SaveString::default());
        };
        let bytes: Vec<u8> = (0..PLAYER_NAME_LEN)
            .map(|at| team.name_byte(record, at))
            .collect();
        let end = bytes
            .iter()
            .position(|&byte| byte == 0)
            .ok_or(SeasonRecordError::Name)?;
        Ok(SaveString(bytes[..end].to_vec()))
    };
    Ok(match count {
        1 => (best, name(first)?, SaveString::default()),
        2 => (best, name(first)?, name(second)?),
        _ => (best, SaveString(several.to_vec()), SaveString::default()),
    })
}

/// A national team's manager's status in his qualifier (the current competition one: under
/// way, past its first stage while his first stage's flags are down, none once his second's are
/// too), when his primary's result was found; none else.
fn qualifying(state: &CareerState, current: Class, found: bool) -> SeasonStatus {
    let scalars = &state.scalars;
    if !found || !current.qualifier() {
        return SeasonStatus::None;
    }
    let first_pending = scalars.qualifying_stage_1_pending_flag0 != 0
        || scalars.qualifying_stage_1_pending_flag1 != 0;
    let second_pending = scalars.qualifying_stage_2_pending_flag0 != 0
        || scalars.qualifying_stage_2_pending_flag1 != 0;
    if first_pending {
        SeasonStatus::Qualifying
    } else if second_pending {
        SeasonStatus::PastFirstStage
    } else {
        SeasonStatus::None
    }
}

/// A slot of the state's.
fn slot(bytes: &[u8]) -> Result<SlotBuffer, SeasonRecordError> {
    let image: &[u8; SLOT_LEN] = bytes
        .try_into()
        .map_err(|_| SeasonRecordError::Slot(bytes.len()))?;
    Ok(SlotBuffer::from_image(image))
}

/// A word's low byte, signed (upstream's `(int8_t)` of a result).
fn low_byte(code: i16) -> i8 {
    code.to_le_bytes()[0].cast_signed()
}

/// The club's result in `slot` by its place there (`EncodeCompetitionPositionForSeasonInfo`, the
/// place found and whether the search found the club past a stage, `_diyFoundTeamIndex`), the
/// competition's class: a league's its place (none before its matches; below zero once its
/// matches end, or for a qualifier); a cup's its place, the final's, a semi-final's, a
/// quarter-final's, else its round's (out while it runs, the club not found); a tournament's its
/// winner, a third place's tie's third and fourth, else by the stage its place reaches: a
/// league stage's past the last its place, a knockout stage's of two, four or eight teams its
/// round's, else the stage's (out while it runs, the club not found).
fn encode(
    slot: &SlotBuffer,
    (place, found): (i16, bool),
    class: Class,
) -> Result<i16, SeasonRecordError> {
    let place = place.wrapping_add(1);
    let competition = slot.competition();
    // Faithful to the original: the type by its word's low byte alone, as nowhere else.
    let [kind, _] = competition.competition_type().to_le_bytes();
    let kind = CompetitionType::try_from(kind).ok();
    if kind == Some(CompetitionType::League) {
        if competition.match_started() == 0 {
            return Ok(NOT_STARTED);
        }
        return Ok(if class.qualifier() || competition.min_substitutes() != 0 {
            place.wrapping_neg()
        } else {
            place
        });
    }
    if kind == Some(CompetitionType::Cup) {
        if competition.competition_finished() == 0 && !found {
            return Ok(OUT);
        }
        return Ok(cup_code(
            place,
            competition.num_teams().cast_unsigned(),
            competition.sub_round_counter(),
        ));
    }
    tournament_code(&slot.tournament(), place, found)
}

/// A cup's result by its place: the winner's, the final's, a semi-final's, a quarter-final's,
/// else the round its place reaches from the cup's teams halved (`rounds`, from its first).
fn cup_code(place: i16, teams: u16, first_round: i16) -> i16 {
    if place == 1 {
        return place;
    }
    if place == FINALISTS {
        return RUNNER_UP;
    }
    if place <= SEMI_FINALISTS {
        return SEMI_FINAL;
    }
    if place <= QUARTER_FINALISTS {
        return QUARTER_FINAL;
    }
    let mut rounds: i16 = -1;
    let mut left = teams;
    loop {
        rounds += 1;
        left >>= 1;
        if place.cast_unsigned() >= left {
            break;
        }
    }
    first_round
        .wrapping_add(rounds)
        .wrapping_add(ROUNDS)
        .wrapping_neg()
}

/// A tournament's result by its place (see [`encode`]).
fn tournament_code(
    tournament: &TournamentState,
    place: i16,
    found: bool,
) -> Result<i16, SeasonRecordError> {
    if tournament.current_round_index() == 0 && !found {
        return Ok(OUT);
    }
    if place == 1 {
        return Ok(place);
    }
    let third_place_tie = tournament.slot_pad(0) != 0;
    if place == THIRD_PLACE && third_place_tie {
        return Ok(THIRD);
    }
    if place == FOURTH_PLACE && third_place_tie {
        return Ok(FOURTH);
    }
    let stages = tournament.total_matches_in_round().cast_unsigned();
    let mut stage: u16 = 0;
    loop {
        stage += 1;
        if stage > stages {
            break;
        }
        let at = usize::from(stage - 1);
        if !TournamentState::has_slot(at) {
            return Err(SeasonRecordError::Stage);
        }
        if place.cast_unsigned() > tournament.slot_num_teams(at) {
            break;
        }
    }
    // The stage before the one its place passed.
    let (league_format, teams) = match stage.checked_sub(2) {
        Some(before) => {
            let before = usize::from(before);
            (
                tournament.slot_is_league_format(before),
                tournament.slot_num_teams(before),
            )
        }
        // Faithful to the original: a place past the first stage's teams reaches the slot
        // before it, the bytes there.
        None => tournament.before_first_slot(),
    };
    if league_format != 0 {
        if stage > stages {
            return Ok(place);
        }
    } else if let Some(&(_, code)) = STAGE_TEAMS.iter().find(|&&(count, _)| count == teams) {
        return Ok(code);
    }
    Ok((stage - 1)
        .cast_signed()
        .wrapping_add(ROUNDS)
        .wrapping_neg())
}

#[cfg(test)]
mod tests {
    use openswos_career_save_resource::SeasonInformation;
    use openswos_competition::league_phase::PhaseContests;

    use super::*;
    use crate::roster::tests::career;
    use openswos_common::BugFixes;
    use openswos_competition::league::split::SplitState;
    use openswos_competition::running::{IMAGE_LEN, RunningCompetition};
    use openswos_competition::tournament::STATE_LEN;

    /// World 1996-97's components: none of a world's own trophies.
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

    /// A world's components, each its own.
    struct Own {
        /// The Super Cups won: the national one, the UEFA one.
        super_cups: [bool; 2],
        /// A title won after the league.
        title: bool,
        /// The European cups' league phases.
        phases: bool,
        /// Another confederation's trophy's bit.
        bit: Option<u8>,
    }

    impl RecordComponents for Own {
        fn super_cup_won(&self, cup: TieKind) -> bool {
            self.super_cups[usize::from(cup == TieKind::Uefa)]
        }

        fn title_won(&self) -> bool {
            self.title
        }

        fn league_phases(&self) -> bool {
            self.phases
        }

        fn conti_trophy_bit(&self) -> Option<u8> {
            self.bit
        }
    }

    /// The tests' text for a tie of three or more.
    const SEVERAL: &[u8] = b"SEVERAL";

    /// A club of the encoding's tests.
    const CLUB: u16 = 0x0102;

    /// The bytes of a league's row (its standings' stride).
    const ROW: u16 = 18;

    /// A slot of a league of `club` first and another team, its matches started (ended when
    /// `ended`).
    fn league_slot(club: u16, ended: bool) -> SlotBuffer {
        let mut competition = RunningCompetition::default();
        competition.set_num_teams(2);
        for (index, number) in [club, club.wrapping_add(1)].into_iter().enumerate() {
            let place = u16::try_from(index).expect("a place");
            competition.set_team_entry_offset(index, place * ROW);
            competition.set_league_team(index, number.to_be_bytes());
        }
        competition.set_match_started(1);
        competition.set_min_substitutes(u16::from(ended));
        let mut image = [0; SLOT_LEN];
        image[..IMAGE_LEN].copy_from_slice(competition.image());
        SlotBuffer::from_image(&image)
    }

    /// A slot of a cup of `teams` teams, its first round `first`, finished or not.
    fn cup_slot(teams: i16, first: i16, finished: bool) -> SlotBuffer {
        let mut competition = RunningCompetition::default();
        competition.set_kind(CompetitionType::Cup);
        competition.set_num_teams(teams);
        competition.set_sub_round_counter(first);
        competition.set_competition_finished(i16::from(finished));
        let mut image = [0; SLOT_LEN];
        image[..IMAGE_LEN].copy_from_slice(competition.image());
        SlotBuffer::from_image(&image)
    }

    /// A slot of a tournament of stages of `teams` (each a league's when `leagues`), under way.
    fn tournament_slot(teams: &[u16], leagues: bool, tie: bool) -> SlotBuffer {
        let mut tournament = TournamentState::default();
        tournament.set_kind(CompetitionType::Tournament);
        tournament.set_current_round_index(1);
        tournament.set_total_matches_in_round(i16::try_from(teams.len()).expect("stages"));
        for (stage, &count) in teams.iter().enumerate() {
            tournament.set_slot_num_teams(stage, count);
            tournament.set_slot_is_league_format(stage, u16::from(leagues));
        }
        tournament.set_slot_pad(0, u16::from(tie));
        let mut image = [0; SLOT_LEN];
        image[..STATE_LEN].copy_from_slice(tournament.image());
        SlotBuffer::from_image(&image)
    }

    #[test]
    fn a_league_s_result_is_its_place_below_zero_once_ended_or_a_qualifier() {
        assert_eq!(
            encode(&league_slot(CLUB, false), (2, true), Class::Other),
            Ok(3)
        );
        assert_eq!(
            encode(&league_slot(CLUB, true), (2, true), Class::Other),
            Ok(-3)
        );
        assert_eq!(
            encode(
                &league_slot(CLUB, false),
                (0, true),
                Class::WorldCupQualifier(2)
            ),
            Ok(-1)
        );
        let mut idle = league_slot(CLUB, false).image().to_vec();
        idle[..IMAGE_LEN].fill(0);
        let idle = slot(&idle).expect("a slot");
        assert_eq!(encode(&idle, (0, true), Class::Other), Ok(NOT_STARTED));
    }

    #[test]
    fn a_result_s_type_is_its_word_s_low_byte() {
        // The cup's type (1) under a wild high byte.
        let mut wild = cup_slot(32, 0, true).image().to_vec();
        wild[1] = 0x4E;
        let wild = slot(&wild).expect("a slot");
        assert_eq!(wild.kind(), None);
        assert_eq!(encode(&wild, (3, false), Class::Other), Ok(SEMI_FINAL));
    }

    #[test]
    fn a_cup_s_result_is_its_round() {
        let cup = cup_slot(32, 0, true);
        assert_eq!(encode(&cup, (0, false), Class::Other), Ok(1));
        assert_eq!(encode(&cup, (1, false), Class::Other), Ok(RUNNER_UP));
        assert_eq!(encode(&cup, (3, false), Class::Other), Ok(SEMI_FINAL));
        assert_eq!(encode(&cup, (7, false), Class::Other), Ok(QUARTER_FINAL));
        // Place 9 of 32: out in the round of 16, the cup's second round.
        assert_eq!(encode(&cup, (8, false), Class::Other), Ok(-111));
        assert_eq!(encode(&cup, (20, false), Class::Other), Ok(-110));
        assert_eq!(
            encode(&cup_slot(32, 2, true), (20, false), Class::Other),
            Ok(-112)
        );
        let running = cup_slot(32, 0, false);
        assert_eq!(encode(&running, (8, false), Class::Other), Ok(OUT));
        assert_eq!(encode(&running, (8, true), Class::Other), Ok(-111));
    }

    #[test]
    fn a_tournament_s_result_is_its_stage() {
        let knockout = tournament_slot(&[16, 8, 4, 2], false, false);
        assert_eq!(encode(&knockout, (0, true), Class::Other), Ok(1));
        assert_eq!(encode(&knockout, (1, true), Class::Other), Ok(RUNNER_UP));
        assert_eq!(
            encode(&knockout, (5, true), Class::Other),
            Ok(QUARTER_FINAL)
        );
        let groups = tournament_slot(&[16, 8], true, false);
        // Place 10 of 16: past the first stage's 8, out in it.
        assert_eq!(encode(&groups, (9, true), Class::Other), Ok(-111));
        // Place 3: within the last stage's 8, past all.
        assert_eq!(encode(&groups, (2, true), Class::Other), Ok(3));
        let tie = tournament_slot(&[16, 8], true, true);
        assert_eq!(encode(&tie, (2, true), Class::Other), Ok(THIRD));
        assert_eq!(encode(&tie, (3, true), Class::Other), Ok(FOURTH));
        let mut idle = groups.image().to_vec();
        let mut state = groups.tournament();
        state.set_current_round_index(0);
        idle[..STATE_LEN].copy_from_slice(state.image());
        let idle = slot(&idle).expect("a slot");
        assert_eq!(encode(&idle, (9, false), Class::Other), Ok(OUT));
        // A place past the first stage's teams reaches before it: its bytes there none, a
        // knockout of no teams; teams 39 and 41's bytes a knockout of two, a final's.
        assert_eq!(encode(&groups, (20, true), Class::Other), Ok(-110));
        let mut before = groups.tournament();
        before.set_team(39, [0, 0]);
        before.set_team(41, [2, 0]);
        let mut image = groups.image().to_vec();
        image[..STATE_LEN].copy_from_slice(before.image());
        let before = slot(&image).expect("a slot");
        assert_eq!(encode(&before, (20, true), Class::Other), Ok(RUNNER_UP));
    }

    /// The tests' career: a season shown, its lines named, its players' goals and names.
    fn state() -> CareerState {
        let mut state = career();
        state.seasons = vec![SeasonInformation::default(); 2].into();
        state.scalars.current_season_showing = 1;
        state.scalars.current_team_number = u16::MAX;
        state.scalars.career_num_players = 3;
        let club = state.scalars.sel_team_number;
        let league = league_slot(club, false).image().to_vec();
        state
            .scalars
            .primary_competition_context
            .clone_from(&league);
        state.scalars.competition_context.clone_from(&league);
        state
            .scalars
            .tertiary_competition_context
            .clone_from(&league);
        state.scalars.euro_cups_competition_context = league;
        let mut team = state.club_players().expect("the club");
        for (record, (goals, name)) in [(3, b"ONE"), (5, b"TWO"), (3, b"SIX")]
            .into_iter()
            .enumerate()
        {
            let record = usize::from(state.scalars.current_match_players[record]);
            for column in 0..GOAL_COLUMNS {
                team.set_goals(record, column, 0);
            }
            team.set_goals(record, 0, goals);
            for (at, &byte) in name.iter().chain(&[0]).enumerate() {
                team.set_name_byte(record, at, byte);
            }
        }
        state.set_club_players(&team).expect("the club");
        state
    }

    /// The tests' competitions in play: none but the current one.
    fn played() -> Played {
        Played {
            current: Class::Other,
            secondary: None,
            tertiary: None,
            european: None,
            conti_tier: None,
            fixes: BugFixes::default(),
        }
    }

    /// `state`'s season filled with `components`.
    fn filled<C: RecordComponents>(
        state: &mut CareerState,
        components: &C,
        played: &Played,
    ) -> Result<(), SeasonRecordError> {
        let mut split = SplitState::default();
        fill_current_season(
            state,
            (Game::Career, &CareerParams::default(), played),
            (components, SEVERAL),
            Zones {
                splits: &[],
                state: &mut split,
                phases: &PhaseContests::none(),
            },
            &|_| None,
        )
    }

    #[test]
    fn the_record_holds_the_season_s_best_scorers_and_totals() {
        let mut state = state();
        state.scalars.board_confidence_mod_0 = 0x0123;
        state.scalars.board_confidence_value_1 = 7;
        filled(&mut state, &Base, &played()).expect("filled");
        let record = &state.seasons[1];
        assert_eq!(record.best_scorer_goals, 5);
        assert_eq!(record.best_scorer_name.as_bytes(), b"TWO");
        assert!(record.second_scorer_name.as_bytes().is_empty());
        assert_eq!(record.total_games, 0x23);
        assert_eq!(record.total_goals_taken, 7);
        assert_eq!(record.trophy_flags, 0);
        assert_eq!(record.comp_1_result, 1);
        assert_eq!(state.seasons[0], SeasonInformation::default());
    }

    #[test]
    fn ties_name_two_or_several() {
        let mut state = state();
        let mut team = state.club_players().expect("the club");
        let middle = usize::from(state.scalars.current_match_players[1]);
        team.set_goals(middle, 0, 3);
        state.set_club_players(&team).expect("the club");
        filled(&mut state, &Base, &played()).expect("filled");
        assert_eq!(state.seasons[1].best_scorer_name.as_bytes(), SEVERAL);
        let mut state = self::state();
        state.scalars.career_num_players = 2;
        let mut team = state.club_players().expect("the club");
        team.set_goals(middle, 0, 3);
        state.set_club_players(&team).expect("the club");
        filled(&mut state, &Base, &played()).expect("filled");
        let record = &state.seasons[1];
        assert_eq!(record.best_scorer_name.as_bytes(), b"ONE");
        assert_eq!(record.second_scorer_name.as_bytes(), b"TWO");
    }

    #[test]
    fn a_line_without_its_name_keeps_its_result() {
        let mut state = state();
        state.seasons[1].comp_2_result = 9;
        state.seasons[1].cup_2 = SaveString(b"CUP".to_vec());
        let played = Played {
            secondary: Some(Class::Other),
            tertiary: Some(Class::Other),
            ..played()
        };
        filled(&mut state, &Base, &played).expect("filled");
        assert_eq!(state.seasons[1].comp_2_result, 9);
        assert_eq!(state.seasons[1].comp_3_result, 1);
    }

    #[test]
    fn the_trophies_flags_are_those_won_and_a_world_s_own() {
        let mut state = state();
        state.scalars.won_world_cup = 1;
        state.scalars.play_win_cup_animation = 1;
        state.scalars.current_division_index = 1;
        assert_eq!(trophy_flags(&state, &Base), WORLD_CUP | LOWER_LEAGUE_CUP);
        let mut state = self::state();
        state.scalars.cup_bonus_1_active = 1;
        state.scalars.euro_cup_slot_index = 5;
        let own = Own {
            super_cups: [true, false],
            title: true,
            phases: true,
            bit: None,
        };
        assert_eq!(
            trophy_flags(&state, &own),
            LEAGUE_TITLE | TOP_LEAGUE_CUP | SECOND_CUP
        );
        state.scalars.euro_cup_slot_index = 7;
        assert_eq!(
            trophy_flags(&state, &own),
            LEAGUE_TITLE | TOP_LEAGUE_CUP | FIRST_CUP
        );
        let mut state = self::state();
        state.scalars.major_trophy_bonus_active = 1;
        let conti = Own {
            super_cups: [false, true],
            title: false,
            phases: false,
            bit: Some(3),
        };
        assert_eq!(trophy_flags(&state, &conti), CONTINENTAL_CUP | SECOND_CUP);
        let past = Own {
            bit: Some(WORD_BITS),
            ..conti
        };
        assert_eq!(trophy_flags(&state, &past), CONTINENTAL_CUP);
    }

    #[test]
    fn the_manager_s_status_and_the_season_s_movement() {
        let mut state = state();
        let params = CareerParams::default();
        state.scalars.season_finished = 1;
        state.seasons = vec![
            SeasonInformation::default();
            usize::from(params.unsigned(UnsignedKnob::NumSeasons))
        ]
        .into();
        state.scalars.current_season_showing = params.unsigned(UnsignedKnob::NumSeasons) - 1;
        filled(&mut state, &Base, &played()).expect("filled");
        assert_eq!(
            state.current_season().expect("a row").manager_status,
            i8::from(ManagerStatus::LastSeason)
        );
        state.scalars.youre_sacked = 1;
        filled(&mut state, &Base, &played()).expect("filled");
        assert_eq!(
            state.current_season().expect("a row").manager_status,
            i8::from(ManagerStatus::Sacked)
        );
        state.scalars.play_promoted_animation = 1;
        store_promotion(&mut state).expect("stored");
        assert_eq!(state.current_season().expect("a row").tournament_status, 0);
        state.scalars.youre_sacked = 0;
        store_promotion(&mut state).expect("stored");
        assert_eq!(
            state.current_season().expect("a row").tournament_status,
            u8::from(SeasonStatus::Promoted)
        );
        state.scalars.play_promoted_animation = 0;
        state.scalars.play_relegated_animation = 1;
        store_promotion(&mut state).expect("stored");
        assert_eq!(
            state.current_season().expect("a row").tournament_status,
            u8::from(SeasonStatus::Relegated)
        );
    }

    #[test]
    fn a_season_s_game_is_left_and_a_past_season_refused() {
        let mut state = state();
        let before = state.clone();
        let mut split = SplitState::default();
        fill_current_season(
            &mut state,
            (Game::Season, &CareerParams::default(), &played()),
            (&Base, SEVERAL),
            Zones {
                splits: &[],
                state: &mut split,
                phases: &PhaseContests::none(),
            },
            &|_| None,
        )
        .expect("none");
        assert_eq!(state, before);
        state.scalars.current_season_showing = 2;
        assert_eq!(
            filled(&mut state, &Base, &played()),
            Err(SeasonRecordError::State(CareerStateError::SeasonPast(2)))
        );
    }
}
