//! The career's new season (docs/PLAN.md M7 #9b2; upstream src/career_init.c
//! `InitializeNewSeason`): the season's counters and resets, the divisions' moves kept (a world's
//! leagues with groups first), the season's row begun, the club's division, the markets' season,
//! a national coach's season (its kind, its nationality, its cycle's hosts, its competitions);
//! the slots' competitions ([`slots`]); the teams' budget ranks, the calendar's first and last
//! weeks, the competitions' teams readied, the coach's name on the club, the markets filled, the
//! season's money; the chairman's message; a new club's trialists or a national coach's squad.

pub mod loaded;
mod slots;

pub use slots::Placing;
pub(crate) use slots::{european_contests, select_built, select_european};

use thiserror::Error;

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_rng::Rng;
use openswos_save_json_resource::SaveString;

use self::loaded::Loaded;
use super::auto_advance::Running;
use super::calendar::{CalendarError, season_keys};
use super::chairman::ChairmanMessage;
use super::contest::PickError;
use super::euro_slot::BuiltContest;
use super::finances::WorldMoney;
use super::from_record::init_teams;
use super::market::MarketError;
use super::market::fill::fill_home_market;
use super::market::foreign::{ForeignError, fill_foreign_market};
use super::market::season::start_season_markets;
use super::match_stats::Game;
use super::national::{NationalTeam, nationality_and_file};
use super::national_season::{NationalSeason, NationalSeasonError, NationalWorld, set_up_season};
use super::national_squad::{NationalSquadError, empty_squad};
use super::params::CareerParams;
use super::retired_rows::SlotNames;
use super::roster::{Roster, RosterError, WorldSquad, add_season_trialists};
use super::season_end::InPlay;
use super::season_money::budget::budget_ranks;
use super::season_money::new_season::{EuropeanTerm, new_season_finances};
use super::season_money::{InPlay as MoneyInPlay, SeasonMoneyError, season_finances};
use super::season_review::update_nationality_call;
use super::season_scratch::Scratch;
use super::season_start::{SeasonStartError, StartPlay};
use super::slot_cups::write_slot_cup;
use super::slots::SlotError;
use super::state::{CareerState, CareerStateError, POOL_RECORD_LEN};
use super::team_file::TeamFiles;
use super::world_new_season::WorldStartError;
use crate::competition::league::split::Split;
use crate::competition::running::RunningCompetition;
use crate::competition::slot_cups::{LeagueCupHolder, PlayOffsHolder, SlotBuild, SlotHolders};
use crate::competition::start::Pitch;
use crate::competition::states::ContestSlot;
use crate::competition::tournament::TournamentState;
use crate::competition::value::Prices;
use crate::sim::{MatchTeam, RECORD_LEN};
use crate::world::{CompetitionRef, World};
use openswos_common::TeamFileNumber;
use slots::{Slotting, set_slots, table};

/// The seasons a national coach's season kinds run over (`_careerTeamFlagsBySeason*[20]`).
pub const KIND_SEASONS: usize = 20;

/// The four-year cycles a national coach's finals' hosts run over (`_seasonCycleNationalFlags*[5]`).
pub const CYCLES: usize = 5;

/// A season's cycle's seasons' shift (`>> 2`: four seasons a cycle).
pub(super) const CYCLE_SHIFT: u16 = 2;

/// The first national teams' file (`CN_EUROPE`, 80): the regions' kinds are by its offset.
const FIRST_REGION: u8 = 80;

/// The season playing's wrap (`_seasonPlaying` 100: the year's two digits).
const SEASON_YEARS: u8 = 100;

/// The unavailable players' list's entries emptied (4), each's bytes (a team's word, a player's).
const UNAVAILABLE: usize = 4;

/// See [`UNAVAILABLE`].
const UNAVAILABLE_ENTRY: usize = 4;

/// An empty entry's team (`0xFFFF`); no selected player's place.
const NONE: u16 = u16::MAX;

/// The competitions' last matches' indices reset (256, each `0xFF`).
const LAST_MATCHES: usize = 256;

/// No last match (`0xFF`).
const NO_MATCH: u8 = u8::MAX;

/// A team record's name's offset and bytes (`teamName[17]`), its coach's name's offset
/// (`coachName`), its division's (`league`).
const NAME_AT: usize = 5;

/// See [`NAME_AT`].
const NAME_LEN: usize = 17;

/// See [`NAME_AT`].
const COACH_AT: usize = 36;

/// See [`NAME_AT`].
const LEAGUE_AT: usize = 25;

/// The coach's name's parts' separator (a space).
const SEPARATOR: u8 = b' ';

/// Upstream's halt for a national coach's team of no national team's record
/// (`GetNationalityAndTeamFile`).
const NO_NATIONAL_TEAM: u16 = 0x4543;

/// A team record's controls' offset, the computer's controls (`teamControls` 1).
const CONTROLS_AT: usize = 4;

/// See [`CONTROLS_AT`].
const COMPUTER: u8 = 1;

/// The most a count walked down in a signed word walks.
const SIGNED_COUNT: u16 = 0x8000;

/// The first round's number of a primary not a league (`_leagueFirstRoundNumber` 1).
const FIRST_ROUND: u16 = 1;

/// A national coach's season's tables (the world's: upstream's `_careerTeamFlagsByRegionTable`,
/// `_seasonCycleNationalFlagsA`, `…B`): each region's season kinds, by the season; each cycle's
/// World Cup's and championship's qualifying teams; the national season's world.
#[derive(Debug, Clone, Copy)]
pub struct NationalTables<'a> {
    /// Each region's season kinds (`_someTeamFlags`), by the season, the first region's file
    /// [`FIRST_REGION`].
    pub kinds: &'a [[u8; KIND_SEASONS]],
    /// Each cycle's World Cup's qualifying team and championship's.
    pub cycles: [(u16, u16); CYCLES],
    /// The national season's world.
    pub world: NationalWorld<'a>,
}

/// What the new season reads of the world: the world, the career's params, the pitch, which team
/// files are national teams' (upstream 0x50 to 0x55), the national teams, a national coach's
/// tables, the foreign pool's records, the career league's zones.
pub struct NewSeasonWorld<'a, N> {
    /// The world.
    pub world: &'a World,
    /// The career's params.
    pub params: &'a CareerParams,
    /// The pitch.
    pub pitch: Pitch,
    /// Whether a team file is a national teams'.
    pub national: N,
    /// The national teams.
    pub national_teams: &'a [NationalTeam],
    /// A national coach's tables (none: no national coach's season).
    pub national_tables: Option<NationalTables<'a>>,
    /// The foreign pool's records.
    pub pool: &'a [[u8; POOL_RECORD_LEN]],
    /// The career league's zones.
    pub splits: &'a [Split],
}

/// A world's components of the season's start (src/world_playoff.c, src/league_groups.c,
/// src/world_cups.c, src/world_nationals.c, src/states.c, src/uefa_coef.c, src/conti_season.c,
/// src/world_finance.c, src/world_cupd.c, src/world_supercup.c, src/cup_record.c): none in a world
/// without them ([`NoNewSeasonComponents`]).
pub trait NewSeasonComponents {
    /// Last season's play-off decided, gone (`WorldPlayoff_Reset`).
    fn reset_playoff(&mut self, state: &mut CareerState);
    /// A league with groups side by side: the season's moves `scratch` made one level's, from the
    /// season's table (`LeagueGroups_Apply`).
    ///
    /// # Errors
    ///
    /// [`NewSeasonError`] for a club past the tables.
    fn league_groups(
        &mut self,
        state: &mut CareerState,
        scratch: &mut Scratch,
    ) -> Result<(), NewSeasonError>;
    /// Whether the club plays the cup `competition` this season (`WorldCups_Plays`: a world's
    /// cup only if the club is in it).
    ///
    /// # Errors
    ///
    /// [`NewSeasonError`] for a cup's clubs past its data.
    fn plays(
        &mut self,
        state: &CareerState,
        competition: CompetitionRef,
    ) -> Result<bool, NewSeasonError>;
    /// A classic world's cycle's hosts (`WorldNationals_Hosts`).
    fn hosts(&mut self, state: &mut CareerState);
    /// The career club's state contest for the league cup's slot, a world's state
    /// championship's (`States_SlotContest`), none.
    ///
    /// # Errors
    ///
    /// [`NewSeasonError`] for a template of no tournament's record.
    fn state_contest(
        &mut self,
        state: &mut CareerState,
    ) -> Result<Option<ContestSlot>, NewSeasonError>;
    /// The club's continental tie of the season, its contest (a world's component's own) and
    /// slot index (`UefaQual_SeasonTie`, else `Conti_SeasonTie`), none.
    ///
    /// # Errors
    ///
    /// [`NewSeasonError`] for templates of no records.
    fn season_tie(
        &mut self,
        state: &mut CareerState,
    ) -> Result<Option<(BuiltContest, u16)>, NewSeasonError>;
    /// The season's financial fair play before the money (`Ffp_SeasonStartBefore`).
    fn fair_play_before(&mut self, state: &mut CareerState);
    /// The season's financial fair play after the money (`Ffp_SeasonStartAfter`): the fine, the
    /// chairman's memo's, none.
    fn fair_play_after(&mut self, state: &mut CareerState) -> Option<i32>;
    /// The European term of the slot's index `index`: whether a world's prizes pay it
    /// (`UefaPrize_SkipSeasonStartTerm`), another confederation's tie's tier
    /// (`Conti_TrophyTier`).
    fn european_term(&self, state: &CareerState, index: u16) -> (bool, Option<u16>);
    /// The season's start for a world's cups (`CupD_SeasonStart`, `SuperCup_SeasonStart`,
    /// `CupRecord_SeasonStart`): the cups' contests built, in turn, for their slots.
    ///
    /// # Errors
    ///
    /// [`NewSeasonError`] for a level cup's step refused.
    fn season_started(&mut self, state: &mut CareerState)
    -> Result<Vec<SlotBuild>, NewSeasonError>;
}

/// A world without components of the season's start (World 1996-97): every cup played.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoNewSeasonComponents;

impl NewSeasonComponents for NoNewSeasonComponents {
    fn reset_playoff(&mut self, _: &mut CareerState) {}

    fn league_groups(
        &mut self,
        _: &mut CareerState,
        _: &mut Scratch,
    ) -> Result<(), NewSeasonError> {
        Ok(())
    }

    fn plays(&mut self, _: &CareerState, _: CompetitionRef) -> Result<bool, NewSeasonError> {
        Ok(true)
    }

    fn hosts(&mut self, _: &mut CareerState) {}

    fn state_contest(
        &mut self,
        _: &mut CareerState,
    ) -> Result<Option<ContestSlot>, NewSeasonError> {
        Ok(None)
    }

    fn season_tie(
        &mut self,
        _: &mut CareerState,
    ) -> Result<Option<(BuiltContest, u16)>, NewSeasonError> {
        Ok(None)
    }

    fn fair_play_before(&mut self, _: &mut CareerState) {}

    fn fair_play_after(&mut self, _: &mut CareerState) -> Option<i32> {
        None
    }

    fn european_term(&self, _: &CareerState, _: u16) -> (bool, Option<u16>) {
        (false, None)
    }

    fn season_started(&mut self, _: &mut CareerState) -> Result<Vec<SlotBuild>, NewSeasonError> {
        Ok(Vec::new())
    }
}

/// The new season begun: the competitions in play, whether the cups' and the league cup's
/// slots are, the chairman's message, a national coach's season.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewSeason {
    /// The competitions in play.
    pub in_play: InPlay,
    /// Whether the cups' slot and the league cup's are in play.
    pub cups: [bool; 2],
    /// The chairman's message.
    pub message: ChairmanMessage,
    /// A national coach's season.
    pub national: Option<NationalSeason>,
    /// Financial fair play's fine, the chairman's memo's before the message (upstream
    /// `ffp_memo`), none.
    pub fine: Option<i32>,
}

impl NewSeason {
    /// Its competitions in play, as a season's hubs play them.
    #[must_use]
    pub fn competitions(&self) -> Loaded {
        Loaded {
            in_play: self.in_play,
            cups: self.cups,
        }
    }
}

/// Why the new season cannot begin as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NewSeasonError {
    /// Upstream halts (`PanicHaltLoop`) with this reason.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// The club's team of number held not (upstream's `VerifyTeamLoaded` halts).
    #[error("the club's team {0:#06x} is not held")]
    NotLoaded(u16),
    /// A table's entry of no competition, or a record the world resolves to none.
    #[error("a season's competition of no record")]
    Record,
    /// An array shorter than upstream writes, or an index past it.
    #[error("an array or index of {0} past the season's")]
    Entries(usize),
    /// The club's state.
    #[error(transparent)]
    State(#[from] CareerStateError),
    /// A slot.
    #[error(transparent)]
    Slot(#[from] SlotError),
    /// A competition set into its slot.
    #[error(transparent)]
    SeasonStart(#[from] SeasonStartError),
    /// The markets' season.
    #[error(transparent)]
    Market(#[from] MarketError),
    /// The foreign market.
    #[error(transparent)]
    Foreign(#[from] ForeignError),
    /// The career contest.
    #[error(transparent)]
    Pick(#[from] PickError),
    /// The season's money.
    #[error(transparent)]
    Money(#[from] SeasonMoneyError),
    /// The calendar.
    #[error(transparent)]
    Calendar(#[from] CalendarError),
    /// The trialists.
    #[error(transparent)]
    Roster(#[from] RosterError),
    /// A national coach's squad.
    #[error(transparent)]
    Squad(#[from] NationalSquadError),
    /// A national coach's season.
    #[error(transparent)]
    National(#[from] NationalSeasonError),
    /// A world's component.
    #[error(transparent)]
    World(Box<WorldStartError>),
}

impl From<WorldStartError> for NewSeasonError {
    fn from(error: WorldStartError) -> Self {
        Self::World(Box::new(error))
    }
}

/// The career's new season (`InitializeNewSeason`), in upstream's order: the season's resets
/// ([`reset_season`]); the divisions' moves `scratch` kept, a world's leagues with groups first;
/// the board's confidence's season cleared; the season's row begun ([`begin_row`]); the club's
/// division ([`club_division`]); the markets' season; the season's flags; a national coach's
/// season ([`national_season`]); the national team that may call the manager; the slots'
/// competitions; the teams' budget ranks; the league's first round's number (a league primary's
/// divisions); the season and the career not finished; the calendar's first week the job
/// offers' and the view's, its span the wages' divisor (at least 1), the week finances are
/// charged from; the competitions' teams readied; the coach's name on the club; the foreign and
/// home markets filled; the season's money (the world's financial fair play about it); the
/// chairman's message; a new club's trialists and a national coach's squad emptied.
///
/// # Errors
///
/// [`NewSeasonError`]'s: the state is left part changed, as upstream's halts leave it.
#[allow(clippy::too_many_lines)]
pub fn new_season<F, S, N, W, M>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    world: &NewSeasonWorld<'_, N>,
    (play, squad, money, components): (
        &mut StartPlay<'_, '_, F, S>,
        &mut W,
        &mut M,
        &mut dyn NewSeasonComponents,
    ),
    (scratch, game): (&mut Scratch, Game),
    rng: &mut Rng,
) -> Result<NewSeason, NewSeasonError>
where
    F: TeamFiles,
    S: Fn(u8) -> Option<u8>,
    N: Fn(u8) -> bool,
    W: WorldSquad,
    M: WorldMoney,
{
    let params = world.params;
    reset_season(state, params)?;
    components.league_groups(state, scratch)?;
    scratch.save(state);
    clear_board(state);
    begin_row(state)?;
    club_division(state)?;
    let scalars = &mut state.scalars;
    scalars.contract_negotiation_active = 0;
    let accum = scalars.removed_player_stat_accum.len();
    *scalars
        .removed_player_stat_accum
        .first_mut()
        .ok_or(NewSeasonError::Entries(accum))? = 0;
    start_season_markets(state, params)?;
    reset_flags(state)?;
    // The slots' held pointers cleared (none holds a contest until set).
    state.world.session.slot_names = SlotNames::default();
    components.reset_playoff(state);
    let numbering = play.play.reader.numbering;
    let country = state.scalars.sel_team_number.to_be_bytes()[0];
    let national = if (world.national)(country) {
        Some(national_season(
            state,
            (world, &mut *components),
            play.play.reader,
            rng,
        )?)
    } else {
        state.scalars.national_team_file_code = numbering.file_country(TeamFileNumber(country)).0;
        None
    };
    update_nationality_call(state, (world.national_teams, numbering));
    let entries = table_of(state, world.world, country);
    let mut slotting = Slotting {
        world,
        play: &mut *play,
        components: &mut *components,
        game,
    };
    let (competition, tournament) = playing;
    let (in_play, cups) = set_slots(
        state,
        (&mut *competition, &mut *tournament),
        &mut slotting,
        &entries,
        rng,
    )?;
    slots_held(state, in_play, cups);
    let held = state.clone();
    let prices = move |number: u16| held_prices(&held, number);
    budget_ranks(state, world.splits, &prices)?;
    let primary = slots::primary(world.world, &entries);
    state.scalars.league_first_round_number = first_round(world.world, primary);
    state.scalars.season_finished = 0;
    state.scalars.career_finished = 0;
    let (first, last) = season_keys(state)?;
    let scalars = &mut state.scalars;
    scalars.career_job_offer_phase_bias = first;
    scalars.view_random_phase = first;
    scalars.wage_scaling_divisor = u16::from(last.wrapping_sub(first)).max(1);
    scalars.last_financial_week_index = first;
    init_teams(state, state.scalars.career_loaded_flag != 0)?;
    coach_name(state)?;
    fill_foreign_market(state, (params, world.pool), game, rng)?;
    fill_home_market(state, (params, numbering), &mut *squad, rng)?;
    components.fair_play_before(state);
    let index = state.scalars.euro_cup_slot_index;
    let (prizes_pay, conti_tier) = components.european_term(state, index);
    let term = EuropeanTerm {
        playing: in_play.quaternary.is_some(),
        prizes_pay,
        conti_tier,
    };
    new_season_finances(state, params, (&mut *money, &mut *squad), term, rng)?;
    let fine = components.fair_play_after(state);
    let held = state.clone();
    let prices = move |number: u16| held_prices(&held, number);
    let [secondary, tertiary] = cups;
    let money_in_play = MoneyInPlay {
        secondary,
        tertiary,
        european: in_play.quaternary.is_some(),
    };
    season_finances(state, params, (money_in_play, world.splits), &prices)?;
    for build in components.season_started(state)? {
        write_slot_cup(
            state,
            (&mut *competition, &mut *tournament),
            (world.world, world.pitch),
            (&mut *play, Running::default(), game),
            &build,
            rng,
        )
        .map_err(WorldStartError::from)?;
    }
    let message = season_message(state, params);
    if state.scalars.staying_in_old_club == 0 {
        let mut roster = Roster {
            params,
            numbering,
            world: &mut *squad,
        };
        add_season_trialists(state, &mut roster, rng)?;
        if state.scalars.is_national_selector != 0 {
            empty_squad(state)?;
        }
    }
    Ok(NewSeason {
        in_play,
        cups,
        message,
        national,
        fine,
    })
}

/// A season game's start (`InitNewSeason`): not retired; the division `division`; last
/// season's play-off gone; the calendar's walk at its start, no slot processed; country
/// `country`'s table's competitions into the slots, the league's of the selection's teams
/// ([`slots::set_season_slots`]); the season and the game not finished; the selected teams of a
/// player's (not the computer's) counted, their numbers kept, the game finished with none; the
/// view's phase the job offers' first week; the teams readied. Whether the cups' and the league
/// cup's slots are in play.
///
/// # Errors
///
/// [`NewSeasonError`]'s: the state is left part changed, as upstream's halts leave it.
pub fn season_game<F, S, N>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    world: &NewSeasonWorld<'_, N>,
    (play, components): (&mut StartPlay<'_, '_, F, S>, &mut dyn NewSeasonComponents),
    (country, division): (u8, u16),
    rng: &mut Rng,
) -> Result<[bool; 2], NewSeasonError>
where
    F: TeamFiles,
    S: Fn(u8) -> Option<u8>,
    N: Fn(u8) -> bool,
{
    let scalars = &mut state.scalars;
    scalars.retired = 0;
    scalars.current_division_index = division;
    state.world.session.slot_names = SlotNames::default();
    components.reset_playoff(state);
    let scalars = &mut state.scalars;
    scalars.team_selection_key_cache_count = 0;
    scalars.team_selection_key_cache_index = 0;
    scalars.team_selection_key_cache_offset = 0;
    scalars.career_slot_processing_in_progress = 0;
    let entries = slots::country_table(world.world, country);
    let mut slotting = Slotting {
        world,
        play,
        components,
        game: Game::Season,
    };
    let cups = slots::set_season_slots(state, playing, &mut slotting, (&entries, division), rng)?;
    slots_held(state, InPlay::default(), cups);
    let scalars = &mut state.scalars;
    scalars.season_finished = 0;
    scalars.career_finished = 0;
    let counted = scalars.num_selected_teams_inner;
    let walked = if counted <= SIGNED_COUNT { counted } else { 0 };
    let squads: Vec<u16> = state
        .teams
        .selected
        .iter()
        .take(usize::from(walked))
        .filter(|record| record[CONTROLS_AT] != COMPUTER)
        .map(|record| u16::from_be_bytes([record[0], record[1]]))
        .collect();
    let scalars = &mut state.scalars;
    let kept = scalars.season_squad_team_numbers.len();
    scalars
        .season_squad_team_numbers
        .get_mut(..squads.len())
        .ok_or(NewSeasonError::Entries(kept))?
        .copy_from_slice(&squads);
    scalars.season_number_of_squads = u16::try_from(squads.len()).expect("few squads");
    if squads.is_empty() {
        scalars.career_finished = 1;
    }
    scalars.view_random_phase = scalars.career_job_offer_phase_bias;
    init_teams(state, state.scalars.career_loaded_flag != 0)?;
    Ok(cups)
}

/// The slots' holders and the contest the European cups' slot plays as the season's slots
/// `in_play`, `cups` left them, kept in the session (upstream `_diyCompetitionPtr`,
/// `_tertiaryCompetitionPtr`, `_quaternaryCompetitionPtr`, cleared then set by the slots): a
/// play-off in the play-offs' slot, a contest in the league cup's.
fn slots_held(state: &mut CareerState, in_play: InPlay, [_, league_cup]: [bool; 2]) {
    let session = &mut state.world.session;
    session.holders = SlotHolders {
        play_offs: if in_play.country.playoff.is_some() {
            PlayOffsHolder::Other
        } else {
            PlayOffsHolder::Empty
        },
        league_cup: if league_cup {
            LeagueCupHolder::Other
        } else {
            LeagueCupHolder::Empty
        },
    };
    session.quaternary = in_play.quaternary;
}

/// The season's table of competitions (a club coach's country's, a national coach's pick
/// list).
fn table_of(state: &CareerState, world: &World, country: u8) -> Vec<slots::Entry> {
    table(state, world, country)
}

/// The season's counters and resets: the team file loaded none, the season shown the next
/// (the first past the career's last), no selected player's place, the unavailable players'
/// first four entries empty, not retired or sacked, no slot updated, one more season at the
/// club, the season playing the next year (two digits).
fn reset_season(state: &mut CareerState, params: &CareerParams) -> Result<(), NewSeasonError> {
    state.teams.file = None;
    let scalars = &mut state.scalars;
    scalars.current_season_showing = scalars.current_season_showing.wrapping_add(1);
    if scalars.current_season_showing == params.unsigned(UnsignedKnob::NumSeasons) {
        scalars.current_season_showing = 0;
    }
    scalars.sel_team_selected_player_position = NONE;
    let list = &mut scalars.career_unavailable_player_list;
    if list.len() < UNAVAILABLE * UNAVAILABLE_ENTRY {
        return Err(NewSeasonError::Entries(list.len()));
    }
    for entry in list
        .as_chunks_mut::<UNAVAILABLE_ENTRY>()
        .0
        .iter_mut()
        .take(UNAVAILABLE)
    {
        entry[..2].copy_from_slice(&NONE.to_le_bytes());
    }
    scalars.retired = 0;
    scalars.youre_sacked = 0;
    scalars.competition_slot_updated_flag = 0;
    scalars.staying_in_old_club = scalars.staying_in_old_club.wrapping_add(1);
    scalars.season_playing = scalars.season_playing.wrapping_add(1);
    if scalars.season_playing == SEASON_YEARS {
        scalars.season_playing = 0;
    }
    Ok(())
}

/// The board's confidence's season cleared: its modifiers and its values.
fn clear_board(state: &mut CareerState) {
    let scalars = &mut state.scalars;
    for value in [
        &mut scalars.board_confidence_mod_0,
        &mut scalars.board_confidence_mod_1,
        &mut scalars.board_confidence_mod_2,
        &mut scalars.board_confidence_mod_3,
        &mut scalars.board_confidence_value_0,
        &mut scalars.board_confidence_value_1,
        &mut scalars.board_confidence_mod_4,
        &mut scalars.board_confidence_mod_5,
        &mut scalars.board_confidence_mod_6,
        &mut scalars.board_confidence_mod_7,
        &mut scalars.board_confidence_mod_8,
        &mut scalars.board_confidence_mod_9,
    ] {
        *value = 0;
    }
}

/// The season's row begun (the season shown's): the club's number and name (its record's, to
/// its 0, at most 17 bytes), no competitions' names, results, best scorer or manager's status.
fn begin_row(state: &mut CareerState) -> Result<(), NewSeasonError> {
    let club = state.scalars.sel_team_number;
    let name: Vec<u8> = state.club[NAME_AT..NAME_AT + NAME_LEN]
        .iter()
        .copied()
        .take_while(|&byte| byte != 0)
        .collect();
    let row = state.current_season_mut()?;
    row.club_no = club;
    row.league = SaveString::default();
    row.cup_1 = SaveString::default();
    row.cup_2 = SaveString::default();
    row.cup_3 = SaveString::default();
    row.comp_1_result = 0;
    row.comp_2_result = 0;
    row.comp_3_result = 0;
    row.comp_4_result = 0;
    row.best_scorer_name = SaveString::default();
    row.manager_status = 0;
    row.club_name = SaveString(name);
    Ok(())
}

/// The club's division (`VerifyTeamLoaded`'s record of the club): its move of the season's
/// table, by its global number (a signed byte), on the club's league; the record's division
/// it.
fn club_division(state: &mut CareerState) -> Result<(), NewSeasonError> {
    let club = state.scalars.sel_team_number;
    let held = state
        .cached_team(club, false)
        .ok_or(NewSeasonError::NotLoaded(club))?;
    let record = *state
        .held_record(held)
        .ok_or(NewSeasonError::NotLoaded(club))?;
    let global = usize::from(MatchTeam::selected(&record).global_number().cast_unsigned());
    let table = &state.scalars.diy_league_season_state_table;
    let moved = *table.get(global).ok_or(NewSeasonError::Entries(global))?;
    let division = i16::from(moved.cast_signed())
        .wrapping_add(state.scalars.career_team_league.cast_signed())
        .cast_unsigned();
    state.scalars.current_division_index = division;
    let record = state
        .held_record_mut(held)
        .ok_or(NewSeasonError::NotLoaded(club))?;
    record[LEAGUE_AT] = division.to_le_bytes()[0];
    Ok(())
}

/// The season's flags: the calendar's end and the career's play none, no match simulated, no
/// job offer, no lost match; the competitions' last matches none; one selected team, the
/// calendar's walk at its start, no slot processed, no national coach (yet).
fn reset_flags(state: &mut CareerState) -> Result<(), NewSeasonError> {
    let scalars = &mut state.scalars;
    scalars.team_selection_key_cache_end = 0;
    scalars.is_career = 0;
    scalars.career_match_simulated_flag = 0;
    scalars.num_new_job_offers = 0;
    scalars.num_job_offers = 0;
    scalars.career_team_lost_match = 0;
    let last = &mut scalars.career_last_match_index_by_competition_slot;
    if last.len() < LAST_MATCHES {
        return Err(NewSeasonError::Entries(last.len()));
    }
    last[..LAST_MATCHES].fill(NO_MATCH);
    scalars.num_selected_teams_inner = 1;
    scalars.team_selection_key_cache_count = 0;
    scalars.team_selection_key_cache_index = 0;
    scalars.team_selection_key_cache_offset = 0;
    scalars.career_slot_processing_in_progress = 0;
    scalars.is_national_selector = 0;
    Ok(())
}

/// A national coach's season: a national coach; the same national team's call again when it
/// calls; the season's kind its region's of the season (of twenty); its team's nationality and
/// clubs' file (halting for a team of none); the season's cycle's (of five, a later one taken
/// back once) World Cup's and championship's qualifying teams; the world's cycle's hosts; its
/// competitions ([`set_up_season`]).
fn national_season<N, F: TeamFiles>(
    state: &mut CareerState,
    (world, components): (&NewSeasonWorld<'_, N>, &mut dyn NewSeasonComponents),
    reader: &super::team_file::TeamReader<'_, F>,
    rng: &mut Rng,
) -> Result<NationalSeason, NewSeasonError> {
    let tables = world.national_tables.ok_or(NewSeasonError::Record)?;
    let scalars = &mut state.scalars;
    scalars.is_national_selector = 1;
    let team = scalars.sel_team_number;
    if team == scalars.last_nationality_call {
        scalars.same_national_call_flag = 1;
    }
    let [country, _] = team.to_be_bytes();
    let region = usize::try_from(i16::from(country.cast_signed()) - i16::from(FIRST_REGION))
        .map_err(|_| NewSeasonError::Entries(usize::from(country)))?;
    let kinds = tables
        .kinds
        .get(region)
        .ok_or(NewSeasonError::Entries(region))?;
    scalars.some_team_flags = kinds[usize::from(scalars.current_season_showing) % KIND_SEASONS];
    let (nationality, file) = nationality_and_file(world.national_teams, team)
        .ok_or(NewSeasonError::Halt(NO_NATIONAL_TEAM))?;
    scalars.national_team_nationality = nationality;
    scalars.national_team_file_id = file;
    let mut cycle = usize::from(scalars.current_season_showing >> CYCLE_SHIFT);
    if cycle >= CYCLES {
        cycle -= CYCLES;
    }
    let (host, championship) = *tables
        .cycles
        .get(cycle)
        .ok_or(NewSeasonError::Entries(cycle))?;
    scalars.world_cup_qualifying_team = host;
    scalars.euro_championship_qual_team = championship;
    components.hosts(state);
    Ok(set_up_season(state, (&tables.world, reader), rng)?)
}

/// The league's first round's number: a league primary's (the club's country's, a national
/// coach's copy's) divisions' count (upstream reads the record's ninth byte), else 1.
fn first_round(world: &World, primary: Option<CompetitionRef>) -> u16 {
    match primary {
        Some(CompetitionRef::League(league)) => {
            u16::from(world.league(league).record.divisions_count.byte())
        }
        Some(
            CompetitionRef::Cup(_) | CompetitionRef::Tournament(_) | CompetitionRef::Playoff(_),
        )
        | None => FIRST_ROUND,
    }
}

/// The coach's name on the club's record (`VerifyTeamLoaded`'s: its coach's name): the
/// manager's name, a space, his surname, each to its 0.
///
/// Faithful to the original: the name runs past the record's 23 bytes as long as it is.
fn coach_name(state: &mut CareerState) -> Result<(), NewSeasonError> {
    let club = state.scalars.sel_team_number;
    let held = state
        .cached_team(club, false)
        .ok_or(NewSeasonError::NotLoaded(club))?;
    let part = |name: &SaveString| -> Vec<u8> {
        name.0
            .iter()
            .copied()
            .take_while(|&byte| byte != 0)
            .collect()
    };
    let mut name = part(&state.scalars.manager_name_buffer);
    name.push(SEPARATOR);
    name.extend(part(&state.scalars.manager_surname_buffer));
    name.push(0);
    let record = state
        .held_record_mut(held)
        .ok_or(NewSeasonError::NotLoaded(club))?;
    let end = COACH_AT + name.len();
    if end > RECORD_LEN {
        return Err(NewSeasonError::Entries(end));
    }
    record[COACH_AT..end].copy_from_slice(&name);
    Ok(())
}

/// The country of the competition a career's primary slot plays (upstream
/// `_currentCompetitionPtr`'s `teamNumber`, which the career's writer saves as
/// `primary_country_code`): its season's table's first's record's (a national coach's pick
/// list's, a club coach's country's: the club's, else `country`'s, a season game's); none of a
/// table of none.
#[must_use]
pub fn primary_country(state: &CareerState, world: &World, country: u8) -> Option<u8> {
    let club = state.scalars.sel_team_number;
    let country = if club == NONE {
        country
    } else {
        club.to_be_bytes()[0]
    };
    slots::primary(world, &table(state, world, country))
        .map(|competition| world.header(competition).team_number.byte())
}

/// The prices of the team of number `number` the career's cache holds (`VerifyTeamLoaded`'s:
/// its first 16 players'), none for one it holds not.
pub fn held_prices(state: &CareerState, number: u16) -> Option<Prices> {
    let held = state.cached_team(number, false)?;
    let record = state.held_record(held)?;
    let team = MatchTeam::selected(record);
    Some(std::array::from_fn(|slot| team.price(slot).cast_unsigned()))
}

/// The chairman's message of the season's start: staying at the club, his wish of success (of
/// enjoying the last season in the career's last); a new club's welcome (its last season's).
fn season_message(state: &CareerState, params: &CareerParams) -> ChairmanMessage {
    let scalars = &state.scalars;
    let national = scalars.is_national_selector != 0;
    let last =
        scalars.current_season_showing == params.unsigned(UnsignedKnob::NumSeasons).wrapping_sub(1);
    match (scalars.staying_in_old_club != 0, last) {
        (true, true) => ChairmanMessage::EnjoyLastSeason { national },
        (true, false) => ChairmanMessage::WishYouSuccess { national },
        (false, true) => ChairmanMessage::LastSeason { national },
        (false, false) => ChairmanMessage::Greeting { national },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::roster::tests::career;

    /// The fixture career ready for a season's start: its arrays upstream's lengths.
    fn ready() -> CareerState {
        let mut state = career();
        let scalars = &mut state.scalars;
        scalars.career_unavailable_player_list = (0..20).collect();
        scalars.career_last_match_index_by_competition_slot = vec![0; LAST_MATCHES];
        scalars.diy_league_season_state_table = vec![0; 2000];
        state.seasons = vec![openswos_career_save_resource::SeasonInformation::default(); 40];
        state
    }

    #[test]
    fn the_primary_s_country_is_the_season_s_table_s_first_record_s() {
        /// England's team file, a club of it.
        const ENGLAND: u8 = 8;
        /// See [`ENGLAND`].
        const CLUB: u16 = 0x0803;
        /// A region's team file (Europe's national teams'): no table of its own.
        const REGION: u8 = 0x50;
        let world = crate::career::national_data::tests::world_1996_97();
        let england = ENGLAND;
        let mut state = ready();
        state.scalars.sel_team_number = CLUB;
        assert_eq!(
            primary_country(&state, &world, 0),
            Some(england),
            "the club's"
        );
        state.scalars.sel_team_number = NONE;
        assert_eq!(primary_country(&state, &world, england), Some(england));
        assert_eq!(primary_country(&state, &world, REGION), None, "no table");
        // A national coach's: his pick list's first contest's record's.
        let (contest, country) = world
            .career()
            .iter()
            .enumerate()
            .find_map(|(at, copy)| {
                let country = world.header(copy.competition?).team_number.byte();
                (country != england).then_some((at, country))
            })
            .expect("a contest of another country");
        state.scalars.sel_team_number = CLUB;
        state.scalars.is_national_selector = 1;
        state.contests.pick_list[0] =
            super::super::state::CupPick::Contest(u8::try_from(contest).expect("a contest"));
        assert_eq!(primary_country(&state, &world, 0), Some(country));
    }

    #[test]
    fn the_season_s_counters_move_on_and_wrap() {
        let mut state = ready();
        let params = CareerParams::default();
        state.scalars.current_season_showing = 18;
        state.scalars.season_playing = 99;
        state.scalars.staying_in_old_club = u16::MAX;
        state.scalars.youre_sacked = 1;
        reset_season(&mut state, &params).expect("reset");
        let scalars = &state.scalars;
        assert_eq!(scalars.current_season_showing, 19);
        assert_eq!(scalars.season_playing, 0, "the year's two digits wrap");
        assert_eq!(scalars.staying_in_old_club, 0, "a new club's first season");
        assert_eq!(scalars.youre_sacked, 0);
        assert_eq!(scalars.sel_team_selected_player_position, NONE);
        assert_eq!(
            &scalars.career_unavailable_player_list[..UNAVAILABLE * UNAVAILABLE_ENTRY],
            &[
                0xFF, 0xFF, 2, 3, 0xFF, 0xFF, 6, 7, 0xFF, 0xFF, 10, 11, 0xFF, 0xFF, 14, 15
            ]
        );
        reset_season(&mut state, &params).expect("reset");
        assert_eq!(
            state.scalars.current_season_showing, 0,
            "past the career's last"
        );
        state.scalars.career_unavailable_player_list.truncate(15);
        assert_eq!(
            reset_season(&mut state, &params),
            Err(NewSeasonError::Entries(15))
        );
    }

    #[test]
    fn the_club_s_division_is_its_move_on_its_league() {
        let mut state = ready();
        let club = state.club_team().expect("the club");
        let global = usize::from(club.global_number().cast_unsigned());
        state.scalars.diy_league_season_state_table[global] = (-1i8).cast_unsigned();
        state.scalars.career_team_league = 2;
        club_division(&mut state).expect("the division");
        assert_eq!(state.scalars.current_division_index, 1, "promoted");
        assert_eq!(state.club[LEAGUE_AT], 1);
        state.scalars.diy_league_season_state_table.truncate(global);
        assert_eq!(
            club_division(&mut state),
            Err(NewSeasonError::Entries(global)),
            "a global number past the table"
        );
    }

    #[test]
    fn the_coach_s_name_is_the_manager_s_and_runs_on() {
        let mut state = ready();
        state.scalars.manager_name_buffer = SaveString(b"JOHN".to_vec());
        state.scalars.manager_surname_buffer = SaveString(b"SMITH".to_vec());
        coach_name(&mut state).expect("named");
        assert_eq!(&state.club[COACH_AT..COACH_AT + 11], b"JOHN SMITH\0");
        state.scalars.manager_name_buffer = SaveString(vec![b'A'; 20]);
        coach_name(&mut state).expect("named");
        assert_eq!(state.club[COACH_AT + 20], SEPARATOR, "past its 23 bytes");
        assert_eq!(state.club[COACH_AT + 26], 0);
    }

    #[test]
    fn the_message_is_by_the_club_and_the_season() {
        let mut state = ready();
        let params = CareerParams::default();
        state.scalars.staying_in_old_club = 0;
        state.scalars.current_season_showing = 3;
        assert_eq!(
            season_message(&state, &params),
            ChairmanMessage::Greeting { national: false }
        );
        state.scalars.current_season_showing = 19;
        assert_eq!(
            season_message(&state, &params),
            ChairmanMessage::LastSeason { national: false }
        );
        state.scalars.staying_in_old_club = 4;
        state.scalars.is_national_selector = 1;
        assert_eq!(
            season_message(&state, &params).code(),
            ChairmanMessage::EnjoyLastSeason { national: true }.code()
        );
        assert_eq!(season_message(&state, &params).code(), 36);
        state.scalars.current_season_showing = 0;
        assert_eq!(
            season_message(&state, &params).code(),
            35,
            "wish you success"
        );
    }

    #[test]
    fn the_flags_are_reset_and_a_short_table_refused() {
        let mut state = ready();
        state.scalars.num_job_offers = 3;
        state.scalars.is_national_selector = 1;
        state.scalars.num_selected_teams_inner = 9;
        reset_flags(&mut state).expect("reset");
        let scalars = &state.scalars;
        assert_eq!(
            (
                scalars.num_job_offers,
                scalars.is_national_selector,
                scalars.num_selected_teams_inner
            ),
            (0, 0, 1)
        );
        assert!(
            scalars
                .career_last_match_index_by_competition_slot
                .iter()
                .all(|&byte| byte == NO_MATCH)
        );
        state
            .scalars
            .career_last_match_index_by_competition_slot
            .pop();
        assert_eq!(
            reset_flags(&mut state),
            Err(NewSeasonError::Entries(LAST_MATCHES - 1))
        );
    }

    #[test]
    fn the_season_s_row_is_begun_with_the_club_s_name() {
        let mut state = ready();
        state.scalars.current_season_showing = 2;
        state.club[NAME_AT..NAME_AT + 4].copy_from_slice(b"LEED");
        state.club[NAME_AT + 4] = 0;
        state.seasons[2].league = SaveString(b"OLD".to_vec());
        state.seasons[2].comp_2_result = 5;
        begin_row(&mut state).expect("begun");
        let row = &state.seasons[2];
        assert_eq!(row.club_name, SaveString(b"LEED".to_vec()));
        assert_eq!(row.club_no, state.scalars.sel_team_number);
        assert_eq!(
            (row.league.clone(), row.comp_2_result),
            (SaveString::default(), 0)
        );
        let mut short = ready();
        short.seasons.clear();
        assert!(matches!(
            begin_row(&mut short),
            Err(NewSeasonError::State(_))
        ));
    }

    #[test]
    fn a_held_team_s_prices_are_its_record_s() {
        let state = ready();
        let club = state.scalars.sel_team_number;
        let team = state.club_team().expect("the club");
        let expected: Prices = std::array::from_fn(|slot| team.price(slot).cast_unsigned());
        assert_eq!(held_prices(&state, club), Some(expected));
        assert_eq!(held_prices(&state, 0x7777), None);
    }

    #[test]
    fn the_board_s_season_is_cleared() {
        let mut state = ready();
        state.scalars.board_confidence_mod_9 = 4;
        state.scalars.board_confidence_value_1 = 2;
        clear_board(&mut state);
        assert_eq!(
            (
                state.scalars.board_confidence_mod_9,
                state.scalars.board_confidence_value_1
            ),
            (0, 0)
        );
    }
}
