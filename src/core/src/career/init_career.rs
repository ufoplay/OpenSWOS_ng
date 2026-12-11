//! A new career (docs/PLAN.md M7 #9c2b; upstream src/career_init.c `InitCareer`): the world's
//! career begun, the divisions' moves none, the career's records cleared, the markets begun, a
//! game's variables, the club taken on with its starting balance, the first season's transfer
//! market's pool (the European cups' clubs: `LoadSomeEuroCup`), the career's contests their
//! templates, the slots' header states their first, the season before the first; the new
//! season begun.

use thiserror::Error;

use openswos_common::{TeamFileNumber, TeamId, TeamOrdinal};
use openswos_rng::Rng;
use openswos_tac_resource::TeamTactics;

use super::career_start::{CareerStartError, start_variables, take_club};
use super::european_entries::{EntrantsError, TMD_POOL, append_to_pool};
use super::finances::WorldMoney;
use super::job_offers::JobOfferError;
use super::job_offers::generate::starting_balance;
use super::market::season::start_markets;
use super::new_season::{
    NewSeason, NewSeasonComponents, NewSeasonError, NewSeasonWorld, new_season,
};
use super::opening::{ClubsOf, FirstSeason};
use super::roster::WorldSquad;
use super::season_scratch::{GLOBAL_TEAM_NUMBERS, Scratch};
use super::season_start::StartPlay;
use super::slots::{CareerSlot, SlotError};
use super::state::{CareerState, Contests};
use super::team_file::{TeamFileError, TeamFiles, TeamReader, load_team_file_as_is};
use crate::competition::running::RunningCompetition;
use crate::competition::tournament::TournamentState;
use crate::sim::{MatchTeam, RECORD_LEN};

/// The World Cup's host at a career's start (`_worldCupHostTeam` 20994: `0x5202`, a national
/// team's number).
const WORLD_CUP_HOST: u16 = 0x5202;

/// The board's confidence before any (`_previousBoardConfidence`: `0xFFFF`).
const NO_CONFIDENCE: u16 = u16::MAX;

/// A career's game (`InitCareerVariables(4)`: `GAME_TYPE_CAREER`).
const CAREER_GAME: u16 = 4;

/// The slots' header states at a career's start (`slotStateA` 3, `…B` 2, `…C` 8), the slots
/// that take them (all but the play-offs').
const FIRST_STATES: [i16; 3] = [3, 2, 8];

/// See [`FIRST_STATES`].
const STARTED_SLOTS: [CareerSlot; 4] = [
    CareerSlot::Primary,
    CareerSlot::Secondary,
    CareerSlot::Tertiary,
    CareerSlot::EuroCups,
];

/// The season before the first (`_currentSeasonShowing` `0xFFFF`, which the new season takes to
/// 0).
const BEFORE_FIRST: u16 = u16::MAX;

/// A first season's league-phase club its team file holds not (`Career_LoadWorldEuropeTmd`:
/// upstream halts with 0x3445).
pub const NO_FIRST_SEASON_CLUB: u16 = 0x3445;

/// A first season's knockout club its team file holds not (`Career_LoadWorldEuropeTmd`: upstream
/// halts with 0x3446).
pub const NO_KNOCKOUT_CLUB: u16 = 0x3446;

/// A world's components of a career's start and seasons (src/world_nationals.c,
/// src/team_pool.c, src/world_cups.c and the rest `InitCareer` resets; src/world_playoff.c's
/// stage titles): none in a world without them ([`NoCareerComponents`]). Its squads' are the
/// world's squad's ([`WorldSquad::career_started`]).
pub trait CareerComponents {
    /// The world's career begun (`WorldNationals_CareerStart`, `TeamPool_Reset`,
    /// `WorldCups_Reset`, `CupD_Reset`, `SuperCup_Reset`, `CupRecord_Reset`, `UefaCoef_Reset`,
    /// `UefaPrize_NewCareer`, `Ffp_NewCareer`, `CpuRepl_NewCareer`,
    /// `LeaguePlayoffs_ResetStages`, `WorldPlayoff_ResetStageTitles`, `WorldWinners_Reset`,
    /// `Conti_Reset`, `WorldRules_NewCareer`, `States_Reset`).
    fn career_started(&mut self, state: &mut CareerState);
    /// The stage titles the career's club won this season in a league in zones
    /// (`WorldPlayoff_StageWins`: the Apertura's, the Clausura's), the chairman's opinion's.
    fn stage_titles(&self, state: &CareerState) -> i16;
}

/// A world without components of a career's start and seasons (World 1996-97).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoCareerComponents;

impl CareerComponents for NoCareerComponents {
    fn career_started(&mut self, _: &mut CareerState) {}

    fn stage_titles(&self, _: &CareerState) -> i16 {
        0
    }
}

/// A career's opening: the club, the game's tick, the first season's transfer market's pool
/// (the European cups' clubs' records, in their files' order: upstream's `.TMD`s), the career's
/// contests' copies as their templates make them.
#[derive(Debug, Clone, Copy)]
pub struct CareerOpening<'a> {
    /// The club.
    pub team: u16,
    /// The game's tick (`_currentTick`).
    pub tick: u16,
    /// The first season's transfer market's pool.
    pub first_season: &'a FirstSeason,
    /// The career's contests' copies, as their templates.
    pub contests: &'a Contests,
}

/// Why a career cannot begin as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InitCareerError {
    /// The club taken on.
    #[error(transparent)]
    Start(#[from] CareerStartError),
    /// The club's starting balance.
    #[error(transparent)]
    Balance(#[from] JobOfferError),
    /// A slot.
    #[error(transparent)]
    Slot(#[from] SlotError),
    /// The first season's pool past the transfer market's (upstream writes past it).
    #[error("{0} first season's clubs past the transfer market's pool")]
    Pool(usize),
    /// The new season.
    #[error(transparent)]
    NewSeason(#[from] NewSeasonError),
    /// A first season's club's team file.
    #[error(transparent)]
    TeamFile(#[from] TeamFileError),
    /// A first season's club in the transfer market's pool.
    #[error(transparent)]
    Entrants(#[from] EntrantsError),
}

/// A new career (`InitCareer`), in upstream's order: the World Cup's host the career's first,
/// the world's career begun ([`CareerComponents::career_started`], its squads'
/// [`WorldSquad::career_started`]); the divisions' moves none,
/// their scratch so; the career's records cleared ([`clear_records`]); the markets begun
/// ([`start_markets`]); a career's game's variables (the session's tactics `table`'s user slots
/// the career's: [`start_variables`]); the club's starting balance ([`starting_balance`]), the
/// club taken on ([`take_club`]); the transfer market's pool the first season's (a world's own, or
/// the European cups' clubs, each's global number its file's base and its ordinal); the
/// contests' copies their templates; the slots' header states their first; the season before
/// the first, the year before; the new season ([`new_season`]); the career not loaded.
///
/// # Errors
///
/// [`InitCareerError`]'s: the state is left part changed, as upstream's halts leave it.
#[allow(clippy::too_many_arguments)]
pub fn init_career<F, S, N, W, M>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    (world, opening, table): (
        &NewSeasonWorld<'_, N>,
        &CareerOpening<'_>,
        &mut [TeamTactics],
    ),
    (play, squad, money): (&mut StartPlay<'_, '_, F, S>, &mut W, &mut M),
    (components, career): (&mut dyn NewSeasonComponents, &mut dyn CareerComponents),
    rng: &mut Rng,
) -> Result<NewSeason, InitCareerError>
where
    F: TeamFiles,
    S: Fn(u8) -> Option<u8>,
    N: Fn(u8) -> bool,
    W: WorldSquad,
    M: WorldMoney,
{
    state.scalars.world_cup_host_team = WORLD_CUP_HOST;
    career.career_started(state);
    squad.career_started(state);
    state.scalars.diy_league_season_state_table = vec![0; GLOBAL_TEAM_NUMBERS];
    let mut scratch = Scratch::load(state);
    clear_records(state);
    start_markets(state, rng);
    start_variables(state, (CAREER_GAME, opening.tick), table, rng)?;
    let balance = starting_balance(state, (world.params, play.play.reader), opening.team, rng)?;
    take_club(
        state,
        (play.play.reader, &mut *squad),
        (opening.team, balance.cast_signed()),
    )?;
    state.scalars.tmd_team_count = 0;
    match opening.first_season {
        FirstSeason::Records(records) => {
            first_season_pool(state, play.play.reader.numbering, records)?;
        }
        FirstSeason::Clubs(clubs, of) => {
            let missing = match of {
                ClubsOf::Knockouts => NO_KNOCKOUT_CLUB,
                ClubsOf::LeaguePhases => NO_FIRST_SEASON_CLUB,
            };
            first_season_clubs(state, play.play.reader, (clubs, missing))?;
        }
    }
    state.contests = opening.contests.clone();
    state.teams.file = None;
    for slot in STARTED_SLOTS {
        let mut buffer = slot.buffer(state)?;
        buffer.set_slot_states(FIRST_STATES);
        slot.store(state, &buffer);
    }
    state.scalars.current_season_showing = BEFORE_FIRST;
    state.scalars.season_playing = state.scalars.season_playing.wrapping_sub(1);
    let begun = new_season(
        state,
        playing,
        world,
        (play, squad, money, components),
        (&mut scratch, super::match_stats::Game::Career),
        rng,
    )?;
    state.scalars.career_loaded_flag = 0;
    Ok(begun)
}

/// The career's records cleared for its start: no national call again, no season completed,
/// the board's confidence none (its history, its score; its last none), no games, results or
/// goals, no reputation, no trophies' bonuses or their counts, no animation, no qualifying
/// pending, nothing won; the transfer pool not loaded, no team file loaded.
fn clear_records(state: &mut CareerState) {
    state.markets.transfer_pool = Vec::new();
    state.teams.file = None;
    let scalars = &mut state.scalars;
    scalars.same_national_call_flag = 0;
    scalars.career_seasons_completed = 0;
    scalars.board_confidence_history.fill(0);
    scalars.board_confidence_score = 0;
    scalars.games_played = 0;
    scalars.num_wins = 0;
    scalars.num_drawn = 0;
    scalars.num_lost = 0;
    scalars.goals_scored = 0;
    scalars.goals_taken = 0;
    scalars.career_reputation_points = 0;
    scalars.win_cup_bonus_count = 0;
    scalars.minor_trophy_bonus_count = 0;
    scalars.major_trophy_bonus_count = 0;
    scalars.play_promoted_animation = 0;
    scalars.play_relegated_animation = 0;
    scalars.tmd_team_count = 0;
    scalars.previous_board_confidence = NO_CONFIDENCE;
    scalars.play_win_cup_animation = 0;
    scalars.minor_trophy_bonus_active = 0;
    scalars.league_title_bonus_active = 0;
    scalars.major_trophy_bonus_active = 0;
    scalars.cup_bonus_1_active = 0;
    scalars.cup_bonus_2_active = 0;
    scalars.won_world_cup = 0;
    scalars.won_continental_cup = 0;
    scalars.qualifying_stage_1_pending_flag0 = 0;
    scalars.qualifying_stage_1_pending_flag1 = 0;
    scalars.qualifying_stage_2_pending_flag0 = 0;
    scalars.qualifying_stage_2_pending_flag1 = 0;
    scalars.won_invitation_tournament = 0;
}

/// The first season's clubs `clubs` appended to the transfer market's pool
/// (`Career_LoadWorldEuropeTmd`): each's team file loaded as it is (none loaded before, whose
/// clubs would be on this season's divisions), its record appended ([`append_to_pool`]); none
/// loaded after.
///
/// # Errors
///
/// [`InitCareerError::TeamFile`]'s (the halt `missing` for a club its file holds not:
/// [`NO_FIRST_SEASON_CLUB`], [`NO_KNOCKOUT_CLUB`]), [`InitCareerError::Entrants`]'s; the state is
/// left part changed, as upstream's halts leave it.
fn first_season_clubs<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    (clubs, missing): (&[u16], u16),
) -> Result<(), InitCareerError> {
    state.teams.file = None;
    for &club in clubs {
        load_team_file_as_is(state, reader, club.to_be_bytes()[0])?;
        let record = state
            .teams
            .file
            .as_ref()
            .and_then(|file| {
                file.records
                    .iter()
                    .find(|record| u16::from_be_bytes([record[0], record[1]]) == club)
            })
            .copied()
            .ok_or(TeamFileError::Halt(missing))?;
        append_to_pool(state, &record)?;
    }
    state.teams.file = None;
    Ok(())
}

/// The first season's clubs `records` appended to the transfer market's pool
/// (`LoadSomeEuroCup`'s), each's global number its file's base and its ordinal
/// (`SetTeamGlobalNumbers`).
fn first_season_pool(
    state: &mut CareerState,
    numbering: &crate::world::TeamNumbering,
    records: &[[u8; RECORD_LEN]],
) -> Result<(), InitCareerError> {
    let count = usize::from(state.scalars.tmd_team_count);
    let total = count + records.len();
    if total > TMD_POOL {
        return Err(InitCareerError::Pool(total));
    }
    let tmd = &mut state.teams.tmd;
    if tmd.len() < total {
        tmd.resize(total, [0; RECORD_LEN]);
    }
    for (at, record) in records.iter().enumerate() {
        let mut team = MatchTeam::selected(record);
        let id = TeamId {
            file: TeamFileNumber(record[0]),
            ordinal: TeamOrdinal(record[1]),
        };
        team.set_global_number(numbering.global_number(id).cast_signed());
        tmd[count + at] = team.image().try_into().expect("a record");
    }
    state.scalars.tmd_team_count = u16::try_from(total).expect("a pool's count");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::roster::tests::{career, numbering};

    #[test]
    fn the_career_s_records_are_cleared() {
        let mut state = career();
        state.scalars.board_confidence_history = vec![3; 4];
        state.scalars.games_played = 9;
        state.scalars.previous_board_confidence = 2;
        state.scalars.won_world_cup = 1;
        state.markets.transfer_pool = vec![[1; crate::career::state::POOL_RECORD_LEN]; 2];
        clear_records(&mut state);
        let scalars = &state.scalars;
        assert_eq!(scalars.board_confidence_history, vec![0; 4]);
        assert_eq!((scalars.games_played, scalars.won_world_cup), (0, 0));
        assert_eq!(scalars.previous_board_confidence, NO_CONFIDENCE);
        assert!(
            state.markets.transfer_pool.is_empty(),
            "the pool not loaded"
        );
    }

    #[test]
    fn the_first_season_s_clubs_join_the_pool_with_their_global_numbers() {
        let mut state = career();
        state.scalars.tmd_team_count = 1;
        state.teams.tmd = vec![[7; RECORD_LEN]];
        let numbering = numbering(false);
        let mut record = [0; RECORD_LEN];
        record[..2].copy_from_slice(&[3, 4]);
        first_season_pool(&mut state, &numbering, &[record, record]).expect("pooled");
        assert_eq!(state.scalars.tmd_team_count, 3);
        assert_eq!(state.teams.tmd[0], [7; RECORD_LEN], "after the pool's own");
        let id = TeamId {
            file: TeamFileNumber(3),
            ordinal: TeamOrdinal(4),
        };
        assert_eq!(
            MatchTeam::selected(&state.teams.tmd[2]).global_number(),
            numbering.global_number(id).cast_signed()
        );
        let many = vec![record; TMD_POOL];
        assert_eq!(
            first_season_pool(&mut state, &numbering, &many),
            Err(InitCareerError::Pool(TMD_POOL + 3))
        );
    }
}
