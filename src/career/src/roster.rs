//! The career club's players leaving and coming (docs/PLAN.md M7 #5a; upstream
//! src/career_status.c `CheckPlayersLeavingComing`, `AddTrialPlayer`,
//! `TrainingMatch_AddTrialPlayerAtPosition`; src/teams.c `SquadNumbers_Free`,
//! `RemovePlayerFromTeam` and the units it calls, `removal`): after a match, now and then a
//! trialist joins the club (by the first generator: a free record of his, his place in the
//! line-up after the match's starters and substitutes, a form modifier of his) or one of its
//! trialists or reserves leaves it (his record removed, his place taken). Before a match, the
//! trialists it needs (`match_trialists`).
//!
//! The club's players are where upstream's `GetPlayer` reaches them, its order where its
//! `GetPlayerAtIndex` does (`CareerState::club_players`, `club_order`: the menus' copy and
//! positions when they show the club); the line-up the units move is the club's
//! (`_currentMatchPlayers`), as upstream's.

pub mod match_trialists;
pub mod removal;
pub mod season_trialists;

use thiserror::Error;

use openswos_rng::Rng;

use super::chairman::ChairmanMessage;
use super::market::MarketError;
use super::params::CareerParams;
use super::squads::{BTeamError, ReturnContext};
use super::state::{CareerState, CareerStateError};
use super::tables::TRIAL_POSITIONS;
use super::team_file::{TeamFiles, TeamReader};
use super::transfer::TransferError;
use super::trialist::{TrialistError, convert_to_trialist};
use super::wages::{WageError, WageFacts, update_wage};
use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_sim::{CAREER_LINE_UP, MatchTeam, PLAYER_LEN, SimError};
use openswos_world::TeamNumbering;

pub use match_trialists::{add_match_trialist, adjust_for_trialists, new_player_place};
pub use removal::remove_player;
pub use season_trialists::{add_season_trialists, try_add_trial_player_at, use_match_team};

/// The club's players below which a trialist may join (`< 30`).
const TRIAL_ROOM: u16 = 30;

/// The chance in 256 (`Rand()`) a trialist joins.
const TRIAL_JOINS: u16 = 25;

/// The chance in 256 a trialist leaves, a reserve.
const LEAVES: (u16, u16) = (5, 2);

/// A trialist's form byte (`PLAYER_FORM_TRIALIST`), a reserve's (`PLAYER_FORM_RESERVE`).
const TRIALIST: u8 = 0x9B;

/// See [`TRIALIST`].
const RESERVE: u8 = 0x9A;

/// The positions a new trialist's draw is of (`Rand() × 11 >> 8`).
const TRIAL_DRAWS: u32 = 11;

/// A draw's shift.
const DRAW_SHIFT: u32 = 8;

/// A new trialist's form modifier's draw (`Rand() × 50 >> 8`) and its least: 40 to 89, made
/// negative.
const MODIFIER: (u32, u16) = (50, 40);

/// The shirt a new trialist is given before his number is freed (`0x10`).
const TRIAL_SHIRT: i8 = 0x10;

/// The position bits' shift (`PF_POSITION_SHIFT`).
const POSITION_SHIFT: u8 = 5;

/// A tournament's type (`competitionType` 2): a new trialist's place is after its stage's
/// teams' count, a league's or a cup's after its first round's legs (upstream reads the slot's
/// bytes as a competition's).
const TOURNAMENT: i16 = 2;

/// The starters (`0x0B`).
const STARTERS: usize = 11;

/// The squad numbers (`used[100]`): 0 none.
const SQUAD_NUMBERS: usize = 100;

/// The goalkeeper's number; another's least is the next.
const KEEPER_NUMBER: u8 = 1;

/// A team's flag of its numbers kept (`SHIRT_NUMBERS_KEPT`, its record's `andWith0xFE`).
const NUMBERS_KEPT: u8 = 0x80;

/// A player's name's bytes (`playerName[23]`).
const NAME_LEN: usize = 23;

/// A world's say in the club's squad (src/squad_extras.c, src/bteam.c): none in a world without
/// its components.
pub trait WorldSquad {
    /// The club's player of record `slot` leaving it (`SquadExtras_OwnLeaving`): one of a world
    /// club's own players past its 16 listed as gone.
    fn own_leaving(&mut self, state: &mut CareerState, slot: usize);

    /// What the world says of the club's player of record `slot`'s wage.
    fn wage_facts(&mut self, state: &CareerState, slot: usize) -> WageFacts;

    /// The player of team `team` the career contest picks, its draw `pick` of the 16
    /// (`SquadExtras_MarketPick`: a world club's own players past its 16 as likely, by the second
    /// generator).
    fn market_pick(&mut self, state: &CareerState, team: u16, pick: u16, rng: &mut Rng) -> u16;

    /// Team `team`'s own player `pick` past its 16 (`SquadExtras_Player`), none without him.
    fn extra_player(&mut self, state: &CareerState, team: u16, pick: u16) -> Option<ExtraPlayer>;

    /// Another team `team`'s player record `index` past its 16 where upstream's `GetPlayer`
    /// reaches it (`SquadExtras_GetPlayer`, `SquadExtras_BenchRecord`), to change: none where
    /// upstream reads past the team's record.
    fn extra_record(
        &mut self,
        state: &CareerState,
        team: u16,
        index: u16,
    ) -> Option<&mut [u8; PLAYER_LEN]>;

    /// Whether the club's player of record `slot` is one of a world's B team called up, of any
    /// kind (`BTeam_CalledKind`: none dropped for a match's trialists).
    fn called_up(&self, state: &CareerState, slot: usize) -> bool;

    /// Team `team`'s own player `index` past its 16, named `name`, bought (`SquadExtras_Bought`'s
    /// `SquadExtras_Left`: listed as gone).
    fn extra_left(&mut self, state: &mut CareerState, team: u16, index: u16, name: &[u8]);

    /// Team `team`'s player in record `slot` (`player`) sold (bought by the club) and replaced by
    /// a trialist (`CpuRepl_AfterSale`: a world's option of one of the team's own players past
    /// its 16 instead), the team's players read by the market's reader, the career pool's room
    /// its params'.
    ///
    /// # Errors
    ///
    /// As the team's read, the career contest's and the career pool's; the state is left.
    fn after_sale<F: TeamFiles>(
        &mut self,
        state: &mut CareerState,
        market: (&TeamReader<'_, F>, &CareerParams),
        player: (u16, u16),
    ) -> Result<(), TransferError>;

    /// A world club's own players past its 16 taken into the club's squad at a season's start
    /// instead of ten trialists (`SquadExtras_TakeAdded`): whether any were.
    fn take_added(&mut self, state: &mut CareerState) -> bool;

    /// A club taken on (`SquadExtras_ClubLoaded`): a world club's players past its 16 join its
    /// squad.
    fn club_loaded(&mut self, state: &mut CareerState);

    /// The manager leaving his club (`SquadExtras_JobChange`): a world club's players past its
    /// 16 never back as such.
    fn job_change(&mut self, state: &mut CareerState);

    /// The world's career begun (`SquadExtras_Reset`, `BTeam_Reset`): nobody gone, nobody called
    /// up.
    fn career_started(&mut self, state: &mut CareerState);

    /// The world's season ended before its update (`BTeam_ReturnAll`: a world's B team's call-ups
    /// back), the career's params and the world's numbering `context`, drawn by `rng`.
    ///
    /// # Errors
    ///
    /// The call-ups' [`BTeamError`].
    fn season_ended(
        &mut self,
        state: &mut CareerState,
        context: ReturnContext<'_>,
        rng: &mut Rng,
    ) -> Result<(), BTeamError>;
}

/// What the career contest's pick reads of a world club's own player past its 16.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtraPlayer {
    /// His price step.
    pub price: u8,
    /// His position and face.
    pub position_and_face: u8,
}

/// A world without squad components.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoWorldSquad;

impl WorldSquad for NoWorldSquad {
    fn own_leaving(&mut self, _: &mut CareerState, _: usize) {}

    fn wage_facts(&mut self, _: &CareerState, _: usize) -> WageFacts {
        WageFacts::default()
    }

    fn market_pick(&mut self, _: &CareerState, _: u16, pick: u16, _: &mut Rng) -> u16 {
        pick
    }

    fn extra_player(&mut self, _: &CareerState, _: u16, _: u16) -> Option<ExtraPlayer> {
        None
    }

    fn extra_record(&mut self, _: &CareerState, _: u16, _: u16) -> Option<&mut [u8; PLAYER_LEN]> {
        None
    }

    fn called_up(&self, _: &CareerState, _: usize) -> bool {
        false
    }

    fn extra_left(&mut self, _: &mut CareerState, _: u16, _: u16, _: &[u8]) {}

    fn after_sale<F: TeamFiles>(
        &mut self,
        _: &mut CareerState,
        _: (&TeamReader<'_, F>, &CareerParams),
        _: (u16, u16),
    ) -> Result<(), TransferError> {
        Ok(())
    }

    fn take_added(&mut self, _: &mut CareerState) -> bool {
        false
    }

    fn club_loaded(&mut self, _: &mut CareerState) {}

    fn job_change(&mut self, _: &mut CareerState) {}

    fn career_started(&mut self, _: &mut CareerState) {}

    fn season_ended(
        &mut self,
        _: &mut CareerState,
        _: ReturnContext<'_>,
        _: &mut Rng,
    ) -> Result<(), BTeamError> {
        Ok(())
    }
}

/// What the roster's units take: the career's params (the wages, the offers' limits), the
/// world's numbering (a trialist's origin, its squad numbers), the world's say in the squad.
#[derive(Debug)]
pub struct Roster<'a, W> {
    /// The career's params.
    pub params: &'a CareerParams,
    /// The world's numbering.
    pub numbering: &'a TeamNumbering,
    /// The world's say in the squad.
    pub world: &'a mut W,
}

/// The chairman's news of the club's squad (`_currentMessage`, `_plNameForMessage`): a player
/// joined on trial or left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SquadNews {
    /// The message.
    pub message: ChairmanMessage,
    /// The player's name, its bytes to its 0.
    pub name: Vec<u8>,
}

/// Why the club's squad cannot change as upstream's does (upstream halts, or reads or writes
/// past its arrays).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RosterError {
    /// Upstream halts (`PanicHaltLoop`) with this reason.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// The club's players past its line-up's places (`_careerNumPlayers`).
    #[error("the club's {0} players past its line-up's places")]
    Players(u16),
    /// A player's record past the club's 32.
    #[error("record {0} past the club's")]
    Record(usize),
    /// One of the club's arrays not of its records' (the line-up, the menus' positions, the
    /// training match's players and shirts, the form modifiers, the removed players' goals, the
    /// primary slot).
    #[error("an array of {0} entries not the club's")]
    Entries(usize),
    /// The transfer list's players past its entries (`_numPlayersOnTransferMarket`).
    #[error("{0} players on the transfer list past its entries")]
    TransferList(u16),
    /// Fewer players than the starters (upstream's walk past the starters wraps past the
    /// line-up).
    #[error("the club's {0} players fewer than the starters")]
    Starters(u16),
    /// A new trialist's place past the club's players (upstream's count wraps, and it writes
    /// on).
    #[error("place {place} past the club's {players} players")]
    Insert {
        /// The place.
        place: u16,
        /// The club's players.
        players: u16,
    },
    /// A wage reckoned.
    #[error(transparent)]
    Wage(#[from] WageError),
    /// A trialist made.
    #[error(transparent)]
    Trialist(#[from] TrialistError),
    /// The offers changed.
    #[error(transparent)]
    Market(#[from] MarketError),
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
    /// A team's players counted.
    #[error(transparent)]
    Count(#[from] SimError),
}

/// The club's players after a match (`CheckPlayersLeavingComing`): none for a national team's
/// manager or a sacked one; with fewer than 30 players a trialist joins by a chance of 25 in
/// 256; else, from the club's order's last place back, the first trialist to draw below 5 (a
/// reserve below 2) leaves. What the chairman says of it.
///
/// # Errors
///
/// A [`RosterError`]; the state is left (the generators moved).
pub fn leaving_coming<W: WorldSquad>(
    state: &mut CareerState,
    roster: &mut Roster<'_, W>,
    rng: &mut Rng,
) -> Result<Option<SquadNews>, RosterError> {
    let scalars = &state.scalars;
    if scalars.is_national_selector != 0 || scalars.youre_sacked != 0 {
        return Ok(None);
    }
    let mut next = state.clone();
    if next.scalars.career_num_players < TRIAL_ROOM && rng.rand() < TRIAL_JOINS {
        let slot = add_trial_player(&mut next, roster, rng)?;
        let name = name_of(&next.club_players()?, slot);
        *state = next;
        return Ok(Some(SquadNews {
            message: ChairmanMessage::PlayerJoinedOnTrial,
            name,
        }));
    }
    let players = checked(&next)?;
    for place in (0..players).rev() {
        let record = ordered(&next, place)?;
        let team = next.club_players()?;
        let (chance, message) = match team.form(record).cast_unsigned() {
            TRIALIST => (LEAVES.0, ChairmanMessage::TrialPlayerLeft),
            RESERVE => (LEAVES.1, ChairmanMessage::ReservePlayerLeft),
            _ => continue,
        };
        if rng.rand() >= chance {
            continue;
        }
        let name = name_of(&team, record);
        let leaving = usize::from(next.scalars.current_match_players[place]);
        remove_player(&mut next, roster, leaving, rng)?;
        *state = next;
        return Ok(Some(SquadNews { message, name }));
    }
    Ok(None)
}

/// A trialist joins the club (`AddTrialPlayer`): his position drawn of 11
/// ([`TRIAL_POSITIONS`]), then [`add_trial_player_at`]. His record.
///
/// # Errors
///
/// As [`add_trial_player_at`].
pub fn add_trial_player<W: WorldSquad>(
    state: &mut CareerState,
    roster: &mut Roster<'_, W>,
    rng: &mut Rng,
) -> Result<usize, RosterError> {
    let draw = (u32::from(rng.rand()) * TRIAL_DRAWS) >> DRAW_SHIFT;
    let position = TRIAL_POSITIONS[usize::try_from(draw).expect("a draw of 11")];
    add_trial_player_at(state, roster, position, rng)
}

/// A trialist of position `position` joins the club (`TrainingMatch_AddTrialPlayerAtPosition`):
/// the first record the line-up does not field his, kept for the training match
/// (`TrainingMatch_SaveSelectedPlayerId`), his shirt 16, a free squad number when the club's
/// record is the career's (`free_squad_number`), his position, made a trialist of the club
/// ([`convert_to_trialist`]); his place in the line-up after the primary slot's teams of its
/// stage or its first round's legs past the starters (the places after it moved on); his form
/// modifier drawn, 40 to 89 below; one more player; his wage. His record.
///
/// # Errors
///
/// [`RosterError::Players`] past the line-up's last place, [`RosterError::Record`] when the
/// line-up fields all the club's records, [`RosterError::Insert`] past the club's players; as
/// the trialist's and the wage's. The state is left (the generators moved).
pub fn add_trial_player_at<W: WorldSquad>(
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
    *next
        .scalars
        .training_match_saved_players
        .get_mut(players)
        .ok_or(RosterError::Players(next.scalars.career_num_players))? = free;
    let mut team = next.club_players()?;
    team.set_shirt(slot, TRIAL_SHIRT);
    next.set_club_players(&team)?;
    let club = next.club_team()?;
    if next.scalars.sel_team_number == u16::from_be_bytes([club.country(), club.ordinal()]) {
        free_squad_number(&mut next, roster.numbering, slot)?;
    }
    let mut team = next.club_players()?;
    team.set_position_and_face(slot, position << POSITION_SHIFT);
    next.set_club_players(&team)?;
    convert_to_trialist(&mut next, roster.numbering, slot, rng)?;
    let place = insert_place(&next)?;
    let count = next.scalars.career_num_players;
    if place > count {
        return Err(RosterError::Insert {
            place,
            players: count,
        });
    }
    let place = usize::from(place);
    let line_up = &mut next.scalars.current_match_players;
    line_up.copy_within(place..players, place + 1);
    line_up[place] = free;
    let (draws, least) = MODIFIER;
    let draw = u16::try_from((u32::from(rng.rand()) * draws) >> DRAW_SHIFT).expect("a draw");
    let modifier = (draw + least).cast_signed().wrapping_neg();
    next.scalars.player_form_modifiers[slot] = modifier.to_le_bytes()[0];
    next.scalars.career_num_players = count + 1;
    let facts = roster.world.wage_facts(&next, slot);
    update_wage(&mut next, roster.params, slot, facts)?;
    *state = next;
    Ok(slot)
}

/// A new trialist's place in the line-up: the primary slot read as a competition
/// (`_primaryCompetitionBuf`), a tournament's teams of its stage, another's first round's legs,
/// past the starters (in a word).
pub(crate) fn insert_place(state: &CareerState) -> Result<u16, RosterError> {
    let context = &state.scalars.primary_competition_context;
    let image: &[u8; SLOT_LEN] = context
        .as_slice()
        .try_into()
        .map_err(|_| RosterError::Entries(context.len()))?;
    let competition = SlotBuffer::from_image(image).competition();
    let base = if competition.competition_type() == TOURNAMENT {
        competition.num_teams_in_stage().cast_unsigned()
    } else {
        competition.cup_round_legs(0)
    };
    Ok(base.wrapping_add(u16::try_from(STARTERS).expect("11")))
}

/// The club's player of record `slot` given a free squad number when the club's numbers are
/// kept (`SquadNumbers_Free`: the world's own or the club's flag): his own when it is free and a
/// number (1 a goalkeeper's), else the first the line-up's other players do not wear (from 1 a
/// goalkeeper's, from 2 another's); his own when all are worn. The club's record is the
/// career's (`_selTeamNumber`'s, its players where `GetPlayer` reaches them).
pub(crate) fn free_squad_number(
    state: &mut CareerState,
    numbering: &TeamNumbering,
    slot: usize,
) -> Result<(), RosterError> {
    if !numbers_kept(state, numbering)? || slot >= CAREER_LINE_UP {
        return Ok(());
    }
    let players = checked(state)?;
    let mut team = state.club_players()?;
    let mut used = [false; SQUAD_NUMBERS];
    for &record in &state.scalars.current_match_players[..players] {
        let record = usize::from(record);
        if record == slot || record >= CAREER_LINE_UP {
            continue;
        }
        if let Some(entry) = used.get_mut(usize::from(team.shirt(record).cast_unsigned())) {
            *entry = true;
        }
    }
    let own = team.shirt(slot).cast_unsigned();
    let keeper = team.position_and_face(slot) >> POSITION_SHIFT == 0;
    let own_free = own != 0
        && usize::from(own) < SQUAD_NUMBERS
        && (own != KEEPER_NUMBER || keeper)
        && !used[usize::from(own)];
    if own_free {
        return Ok(());
    }
    let first = usize::from(if keeper {
        KEEPER_NUMBER
    } else {
        KEEPER_NUMBER + 1
    });
    if let Some(number) = (first..SQUAD_NUMBERS).find(|&number| !used[number]) {
        team.set_shirt(slot, i8::try_from(number).expect("below 100"));
        state.set_club_players(&team)?;
    }
    Ok(())
}

/// Whether the club's players keep their own numbers (`SquadNumbers_Kept(&_careerTeam)`): the
/// world's, or the club's record's flag.
pub(crate) fn numbers_kept(
    state: &CareerState,
    numbering: &TeamNumbering,
) -> Result<bool, RosterError> {
    Ok(numbering.squad_numbers || state.club_team()?.match_flags() & NUMBERS_KEPT != 0)
}

/// The club's players, checked within its line-up's places, and its arrays of its records'.
pub(crate) fn checked(state: &CareerState) -> Result<usize, RosterError> {
    let scalars = &state.scalars;
    let arrays = [
        scalars.current_match_players.len(),
        scalars.player_positions.len(),
        scalars.training_match_saved_players.len(),
        scalars.training_match_saved_shirt_nums.len(),
        scalars.player_form_modifiers.len(),
    ];
    if let Some(&entries) = arrays.iter().find(|&&entries| entries != CAREER_LINE_UP) {
        return Err(RosterError::Entries(entries));
    }
    let players = usize::from(scalars.career_num_players);
    if players > CAREER_LINE_UP {
        return Err(RosterError::Players(scalars.career_num_players));
    }
    Ok(players)
}

/// The record a line-up's byte fields, within the club's (upstream reads past them, its byte
/// sign-extended).
pub(crate) fn record_of(byte: u8) -> Result<usize, RosterError> {
    let record = usize::from(byte);
    if record < CAREER_LINE_UP {
        Ok(record)
    } else {
        Err(RosterError::Record(record))
    }
}

/// The record place `place` of the club's order fields (`GetPlayerAtIndex`'s).
fn ordered(state: &CareerState, place: usize) -> Result<usize, RosterError> {
    let order = state.club_order();
    let byte = *order.get(place).ok_or(RosterError::Entries(order.len()))?;
    record_of(byte)
}

/// The name of `team`'s player of record `slot`: its bytes to its 0, at most a name's.
fn name_of(team: &MatchTeam, slot: usize) -> Vec<u8> {
    (0..NAME_LEN)
        .map(|at| team.name_byte(slot, at))
        .take_while(|&byte| byte != 0)
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::state::{Contests, Markets, Parked, SeasonTotals, Teams};
    use openswos_career_save_resource::CareerScalars;
    use openswos_competition::running::{IMAGE_LEN, RunningCompetition};
    use openswos_sim::{CAREER_RECORD_LEN, PLAYER_LEN, RECORD_LEN};

    /// The club's country, its number.
    pub(crate) const COUNTRY: u8 = 0x0A;

    /// See [`COUNTRY`].
    pub(crate) const CLUB: u16 = 0x0A01;

    /// The club's players.
    pub(crate) const PLAYERS: u16 = 20;

    /// The positions (0 the goalkeeper to 7 the striker), the price steps the test's players
    /// cycle through.
    const CYCLE: (u8, u8) = (8, 10);

    /// The primary slot's first round's legs: a trialist's place 16.
    const LEGS: u16 = 5;

    /// The first player record's offset in a team's (`sizeof(TeamFile)`).
    const FIRST: usize = RECORD_LEN - PLAYER_LEN * 16;

    /// A player's name's offset in his record.
    const NAME_AT: usize = 3;

    /// The selected team's players' names, the club's.
    pub(crate) const DRAWN_NAME: &[u8] = b"AB CD";

    /// See [`DRAWN_NAME`].
    const CLUB_NAME: &[u8] = b"PL";

    /// A selected team of the club's country, its players named [`DRAWN_NAME`].
    fn selected() -> [u8; RECORD_LEN] {
        let mut record = [0; RECORD_LEN];
        record[0] = COUNTRY;
        record[1] = 2;
        for slot in 0..16 {
            let at = FIRST + slot * PLAYER_LEN + NAME_AT;
            record[at..at + DRAWN_NAME.len()].copy_from_slice(DRAWN_NAME);
        }
        record
    }

    /// The primary slot: a competition of `kind`, its stage's teams `stage`, its first round's
    /// legs `legs`.
    pub(crate) fn primary(kind: i16, stage: i16, legs: u16) -> Vec<u8> {
        let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        competition.set_competition_type(kind);
        competition.set_num_teams_in_stage(stage);
        competition.set_cup_round_legs(0, legs);
        let mut context = vec![0; SLOT_LEN];
        context[..IMAGE_LEN].copy_from_slice(competition.image());
        context
    }

    /// The club's career: 20 players fielded in their records' order (the training match's
    /// alike, their shirts 1 to 32), each a regular named `PL` of position his record's in 8,
    /// of price step his record's in 10, his shirt the next; a selected team of its country; the
    /// primary slot a league's of [`LEGS`] legs a round.
    pub(crate) fn career() -> CareerState {
        let scalars = CareerScalars {
            sel_team_number: CLUB,
            career_num_players: PLAYERS,
            current_match_players: (0..32).collect(),
            player_positions: (0..32).collect(),
            training_match_saved_players: (0..32).collect(),
            training_match_saved_shirt_nums: (1..=32).collect(),
            player_form_modifiers: vec![0; CAREER_LINE_UP],
            weekly_wage_by_player_index: vec![0; CAREER_LINE_UP],
            wage_scaling_divisor: 1,
            removed_player_stat_accum: vec![0],
            players_on_transfer_market_ids: Some(vec![0; 5]),
            primary_competition_context: primary(0, 0, LEGS),
            num_selected_teams_inner: 1,
            sel_team_selected_player_position: u16::MAX,
            training_match_saved_player_pos: u16::MAX,
            ..CareerScalars::default()
        };
        let [country, ordinal] = CLUB.to_be_bytes();
        let mut club = [0; CAREER_RECORD_LEN];
        club[0] = country;
        club[1] = ordinal;
        let mut state = CareerState {
            scalars,
            club: Box::new(club),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams {
                selected: vec![selected()].into(),
                tmd: Vec::new().into(),
                current: Box::new([0; CAREER_RECORD_LEN]),
                file: None,
                parked: Parked::default(),
            },
            contests: Contests::default(),
            seasons: Vec::new().into(),
            world: Default::default(),
        };
        let mut team = state.club_team().expect("the club");
        let (positions, prices) = CYCLE;
        for slot in 0..CAREER_LINE_UP {
            let record = u8::try_from(slot).expect("a record");
            team.set_position_and_face(slot, (record % positions) << POSITION_SHIFT);
            team.set_price(slot, (record % prices).cast_signed());
            team.set_shirt(slot, (record + 1).cast_signed());
            for (at, &byte) in CLUB_NAME.iter().enumerate() {
                team.set_name_byte(slot, at, byte);
            }
        }
        state.set_club(&team).expect("the club set");
        state
    }

    /// A numbering of no second files, the world's own squad numbers `squad_numbers`.
    pub(crate) fn numbering(squad_numbers: bool) -> TeamNumbering {
        let mut numbering = TeamNumbering::of_second_files(Vec::new());
        numbering.squad_numbers = squad_numbers;
        numbering
    }

    /// A generator whose draws are all `value`.
    pub(crate) fn fixed(value: u8) -> Rng {
        let mut rng = Rng::default();
        rng.fixed = Some(value);
        rng
    }

    /// The club's player of record `slot` given form `form`.
    pub(crate) fn set_form(state: &mut CareerState, slot: usize, form: u8) {
        let mut team = state.club_team().expect("the club");
        team.set_form(slot, form.cast_signed());
        state.set_club(&team).expect("the club set");
    }

    /// `f` with the default params, `numbering`, a world without components.
    pub(crate) fn with_roster<T>(
        numbering: &TeamNumbering,
        f: impl FnOnce(&mut Roster<'_, NoWorldSquad>) -> T,
    ) -> T {
        let params = CareerParams::default();
        let mut world = NoWorldSquad;
        f(&mut Roster {
            params: &params,
            numbering,
            world: &mut world,
        })
    }

    #[test]
    fn no_one_leaves_or_comes_for_a_national_team_s_or_a_sacked_manager() {
        for (national, sacked) in [(1, 0), (0, 1)] {
            let mut state = career();
            state.scalars.is_national_selector = national;
            state.scalars.youre_sacked = sacked;
            let before = state.clone();
            let mut rng = Rng::default();
            let news = with_roster(&numbering(false), |roster| {
                leaving_coming(&mut state, roster, &mut rng)
            });
            assert_eq!(news, Ok(None));
            assert_eq!((state, rng), (before, Rng::default()));
        }
    }

    #[test]
    fn a_trialist_joins_after_the_match_s_squad() {
        let mut state = career();
        let news = with_roster(&numbering(false), |roster| {
            leaving_coming(&mut state, roster, &mut fixed(0))
        });
        assert_eq!(
            news,
            Ok(Some(SquadNews {
                message: ChairmanMessage::PlayerJoinedOnTrial,
                name: DRAWN_NAME.to_vec(),
            }))
        );
        let scalars = &state.scalars;
        assert_eq!(scalars.career_num_players, PLAYERS + 1);
        // His record the first free, 20; his place 16 (5 legs past the 11 starters).
        let line_up: Vec<u8> = (0..16).chain([20]).chain(16..20).collect();
        assert_eq!(scalars.current_match_players[..21], line_up[..]);
        assert_eq!(scalars.training_match_saved_players[20], 20);
        // A modifier of 40 below; position 3, the first of the table.
        assert_eq!(scalars.player_form_modifiers[20], 40u8.wrapping_neg());
        let team = state.club_team().expect("the club");
        assert_eq!(team.position_and_face(20) >> POSITION_SHIFT, 3);
        assert_eq!(team.form(20).cast_unsigned(), TRIALIST);
        assert_eq!(team.shirt(20), TRIAL_SHIRT);
    }

    #[test]
    fn a_trialist_s_position_and_modifier_are_drawn() {
        let mut state = career();
        let slot = with_roster(&numbering(false), |roster| {
            add_trial_player(&mut state, roster, &mut fixed(u8::MAX))
        });
        assert_eq!(slot, Ok(20));
        // 255 × 11 >> 8: the table's 11th, a left winger; 255 × 50 >> 8 + 40: 89 below.
        let team = state.club_team().expect("the club");
        assert_eq!(team.position_and_face(20) >> POSITION_SHIFT, 5);
        assert_eq!(state.scalars.player_form_modifiers[20], 89u8.wrapping_neg());
    }

    #[test]
    fn a_trialist_or_a_reserve_leaves_from_the_last_place_back() {
        let full = usize::from(TRIAL_ROOM);
        for (draw, message, leaving) in [
            (1, ChairmanMessage::ReservePlayerLeft, full - 1),
            (3, ChairmanMessage::TrialPlayerLeft, full - 2),
        ] {
            let mut state = career();
            state.scalars.career_num_players = TRIAL_ROOM;
            set_form(&mut state, full - 1, RESERVE);
            set_form(&mut state, full - 2, TRIALIST);
            let news = with_roster(&numbering(false), |roster| {
                leaving_coming(&mut state, roster, &mut fixed(draw))
            });
            assert_eq!(
                news,
                Ok(Some(SquadNews {
                    message,
                    name: CLUB_NAME.to_vec(),
                }))
            );
            assert_eq!(state.scalars.career_num_players, TRIAL_ROOM - 1);
            let team = state.club_team().expect("the club");
            assert_eq!(team.name_byte(leaving, 0), b'*');
        }
    }

    #[test]
    fn a_trialist_s_place_is_after_a_tournament_s_stage_s_teams() {
        let mut state = career();
        assert_eq!(insert_place(&state), Ok(16));
        state.scalars.primary_competition_context = primary(TOURNAMENT, 3, LEGS);
        assert_eq!(insert_place(&state), Ok(14));
        state.scalars.primary_competition_context.pop();
        assert_eq!(
            insert_place(&state),
            Err(RosterError::Entries(SLOT_LEN - 1))
        );
    }

    #[test]
    fn a_place_past_the_players_is_refused_and_the_state_left() {
        let mut state = career();
        state.scalars.primary_competition_context = primary(0, 0, 20);
        let before = state.clone();
        let slot = with_roster(&numbering(false), |roster| {
            add_trial_player_at(&mut state, roster, 0, &mut fixed(0))
        });
        assert_eq!(
            slot,
            Err(RosterError::Insert {
                place: 31,
                players: PLAYERS
            })
        );
        assert_eq!(state, before);
    }

    #[test]
    fn a_squad_number_kept_is_his_own_when_free_else_the_first_free() {
        let mut state = career();
        // Shirts 1 to 20 worn; his own 50 free.
        let mut team = state.club_team().expect("the club");
        team.set_shirt(20, 50);
        state.set_club(&team).expect("the club set");
        free_squad_number(&mut state, &numbering(true), 20).expect("a number");
        assert_eq!(state.club_team().expect("the club").shirt(20), 50);
        for (own, position, number) in [(5, 3, 21), (1, 3, 21), (0, 0, 21)] {
            let mut team = state.club_team().expect("the club");
            team.set_shirt(20, own);
            team.set_position_and_face(20, position << POSITION_SHIFT);
            team.set_shirt(0, 22);
            state.set_club(&team).expect("the club set");
            free_squad_number(&mut state, &numbering(true), 20).expect("a number");
            // The goalkeeper's 1 freed by record 0's 22: his, from 1.
            let expected = if position == 0 { 1 } else { number };
            assert_eq!(state.club_team().expect("the club").shirt(20), expected);
        }
        // Not kept: his shirt left.
        let mut team = state.club_team().expect("the club");
        team.set_shirt(20, 5);
        state.set_club(&team).expect("the club set");
        free_squad_number(&mut state, &numbering(false), 20).expect("left");
        assert_eq!(state.club_team().expect("the club").shirt(20), 5);
        // The club's flag keeps them too.
        let mut team = state.club_team().expect("the club");
        team.set_match_flags(NUMBERS_KEPT);
        state.set_club(&team).expect("the club set");
        assert_eq!(numbers_kept(&state, &numbering(false)), Ok(true));
    }

    #[test]
    fn the_club_s_arrays_and_players_are_checked() {
        let mut state = career();
        assert_eq!(checked(&state), Ok(usize::from(PLAYERS)));
        state.scalars.player_positions.pop();
        assert_eq!(checked(&state), Err(RosterError::Entries(31)));
        let mut state = career();
        state.scalars.career_num_players = 33;
        assert_eq!(checked(&state), Err(RosterError::Players(33)));
        assert_eq!(record_of(31), Ok(31));
        assert_eq!(record_of(0xFF), Err(RosterError::Record(0xFF)));
    }

    #[test]
    fn the_club_s_order_is_the_menus_when_they_show_it() {
        let mut state = career();
        state.scalars.player_positions[0] = 7;
        assert_eq!(ordered(&state, 0), Ok(0));
        state.scalars.current_team_number = CLUB;
        assert_eq!(ordered(&state, 0), Ok(7));
        let team = state.club_team().expect("the club");
        assert_eq!(name_of(&team, 3), CLUB_NAME);
    }
}
