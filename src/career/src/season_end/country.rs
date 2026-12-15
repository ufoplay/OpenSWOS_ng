//! A country's competitions advanced at the season's end, none of them the career's own
//! (docs/PLAN.md M7 #8h2b2; upstream src/career_season.c `Career_ProcessCompetitionForNextSeason`,
//! `processPrimaryCompetitionForNextSeason`, `processDiyLeagueQualificationEntry`'s automatic
//! branch, `Career_ProcessSecondaryCompetitionForNextSeason`,
//! `Career_ProcessTertiaryCompetitionForNextSeason`, `careerCompetitionFinished`): its league's
//! divisions, their promotion play-offs, its cups, each advanced from its record; the qualified
//! teams cached, the divisions' moves in the scratch, the world's components told.

use openswos_common::{BugFixes, TeamFileNumber};
use openswos_competitions_json_resource::CompetitionType;
use openswos_rng::Rng;
use openswos_team_resource::TeamControls;
use openswos_team_resource::layout::team_at;
use thiserror::Error;

use super::menus::{show_cup, show_table};
use super::{DivisionPlayoff, division_playoff};
use crate::auto_advance::{Running, Show};
use crate::calendar::CalendarError;
use crate::european_entries::{Entrants, EntrantsError};
use crate::from_record::{
    CareerLoads, FromRecord, FromRecordError, Held, RecordPlay, RecordStart, advance_from_record,
};
use crate::match_stats::Game;
use crate::season_record::SeasonRecordError;
use crate::season_scratch::{Scratch, ScratchError, gather_qualified};
use crate::selection::Spec;
use crate::state::{CareerState, CareerStateError, NONE};
use crate::team_file::TeamFiles;
use crate::uefa_qualifying::{Filled, UefaQualifyingError};
use crate::world_contest::enter_world_cup;
use openswos_competition::cup::CupPlayError;
use openswos_competition::league::PlayError;
use openswos_competition::league_playoffs::season_end::DecideError;
use openswos_competition::national_cups::{CupsError, league_cup_europe};
use openswos_competition::running::RunningCompetition;
use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_competition::start::Pitch;
use openswos_competition::table::TableTeams;
use openswos_competition::tournament::{NextStageError, TournamentState};
use openswos_sim::RECORD_LEN;
use openswos_world::WorldDivision;
use openswos_world::WorldKnockout;
use openswos_world::{
    CompetitionRef, Cup, CupRef, LeagueRef, PlayoffRef, Source, TableContent, World,
};
/// The qualified teams' indices a country's divisions gather at most
/// (`_diyQualifiedTeamIndices[16]`).
pub(crate) const QUALIFIED_INDICES: usize = 16;

/// Upstream's halt for a competition of the wrong type, or a play-off of no list (`0x3003`).
const WRONG_RECORD: u16 = 0x3003;

/// What finished, for the career's mods (`MODCOMP_*`, include/mod_api.h).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishedKind {
    /// A league's division.
    League,
    /// The national cup.
    SecondCup,
    /// The league cup.
    ThirdCup,
    /// A European cup's holder.
    Continental,
}

/// A competition finished: its id, its kind, its division, its winner's team word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Finished {
    /// Its id.
    pub comp_id: u8,
    /// Its kind.
    pub kind: FinishedKind,
    /// Its division (a league's).
    pub division: u8,
    /// Its winner.
    pub winner: u16,
}

/// A world's components a country's season end calls (upstream's calls into them; World
/// 1996-97 plays none of them).
pub trait SeasonEndComponents {
    /// The country's season end starts (`LeaguePlayoffs_Begin`).
    fn begin(&mut self, state: &mut CareerState);
    /// Division `division`'s table settled (`LeaguePlayoffs_KeepTable`).
    ///
    /// # Errors
    ///
    /// A table past its order or of a team of no numbers.
    fn keep_table(
        &mut self,
        state: &mut CareerState,
        competition: &RunningCompetition,
        teams: &dyn TableTeams,
        division: u16,
    ) -> Result<(), PlayError>;
    /// A competition finished (`ModHooks_CompetitionFinished`).
    fn competition_finished(&mut self, finished: Finished);
    /// Division `division` of the career's league advanced, not the career's: its early
    /// table put back (`WorldPlayoff_RestoreEarlyTable`), its teams' numbers from `teams`.
    ///
    /// # Errors
    ///
    /// A row of a team of no numbers.
    fn restore_early_table(
        &mut self,
        state: &mut CareerState,
        competition: &mut RunningCompetition,
        teams: &dyn TableTeams,
        division: u16,
    ) -> Result<(), PlayError>;
    /// The country's top division's table ended (`SuperCup_TableEnded`).
    fn table_ended(&mut self, state: &mut CareerState, country: TeamFileNumber);
    /// Its national cup ended: its winner and finalist (`SuperCup_CupEnded`).
    fn cup_ended(&mut self, state: &mut CareerState, country: TeamFileNumber, cup: (u16, u16));
    /// The country's moves decided (`LeaguePlayoffs_Decide` on the career's season offsets and
    /// the scratch's moves `scratch`, the title champions first in the qualifiers' grid of
    /// `entrants`, `auto_advance` whether the career's automatic advance runs;
    /// `WorldWinners_SeasonDecided`, `States_SeasonEnd`).
    ///
    /// # Errors
    ///
    /// The decision's.
    fn decide(
        &mut self,
        country: TeamFileNumber,
        records: (&mut CareerState, &mut Entrants),
        scratch: &mut [u8],
        auto_advance: bool,
    ) -> Result<(), DecideError>;
    /// The European cups' holders before their next draw (`SuperCup_HoldersEnded`: the
    /// champions' cup's, the cup winners' cup's, the UEFA Cup's, none for none).
    fn holders_ended(&mut self, state: &mut CareerState, holders: [u16; 3]);
    /// The country's top division's qualified teams cached (`UefaQual_KeepTable`, a world with
    /// league phases): its table `competition`'s places from the 9th kept, each's record the
    /// career holds (`auto_advance` whether the career's automatic advance runs), for a European
    /// play-off that reaches past 9th.
    ///
    /// # Errors
    ///
    /// A team the career holds none of, a place past the league.
    fn uefa_keep_table(
        &mut self,
        state: &mut CareerState,
        competition: &RunningCompetition,
        auto_advance: bool,
    ) -> Result<(), EntrantsError>;
    /// A European country's season ended in a world with league phases (`UefaQual_Country`):
    /// the season end's qualified teams' records (its top 9, then its cup winner's), the cups'
    /// title holders.
    ///
    /// # Errors
    ///
    /// The qualifying's.
    fn uefa_country(
        &mut self,
        state: &mut CareerState,
        records: &[[u8; RECORD_LEN]],
        holders: [u16; 3],
    ) -> Result<(), UefaQualifyingError>;
    /// The countries' seasons ended in a world with league phases (`UefaQual_Fill`): the
    /// qualifying rounds played, the cups' title holders `holders`, the career club `club` (none
    /// for a national coach's career); the lists' entrants.
    ///
    /// # Errors
    ///
    /// The qualifying's.
    fn uefa_fill(
        &mut self,
        state: &mut CareerState,
        holders: [u16; 3],
        club: Option<u16>,
    ) -> Result<Filled, UefaQualifyingError>;
    /// The season's update done in a world with league phases (`UefaQual_Post`): the records
    /// of the career club's possible opponents no list has, for the transfer market's pool.
    fn uefa_post(&mut self, state: &mut CareerState) -> Vec<[u8; RECORD_LEN]>;
    /// A country's season ended, before its European qualification (`Conti_Country`: a
    /// world's other confederations' cups' tables, every country's): the season end's qualified
    /// teams' records (its top 9, then its cup's winner's and finalist's).
    fn continental_country(&mut self, state: &mut CareerState, records: &[[u8; RECORD_LEN]]);
    /// The countries' seasons ended, the European cups not yet drawn (`Conti_SeasonEnd`: a
    /// world's other confederations' cups' next editions, of the season's seed and the
    /// career's European holder; `entrants`' first record).
    fn continental_season_end(&mut self, state: &mut CareerState, entrants: &Entrants);
    /// The season's update done (`WorldCups_SeasonEnded`: a world's cups' next draw).
    fn cups_season_ended(&mut self, state: &mut CareerState);
}

/// No world's components at a season's end (a world of none: World 1996-97's): each hook does
/// nothing, a finished competition told to none.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct NoSeasonEndComponents;

#[cfg(test)]
impl SeasonEndComponents for NoSeasonEndComponents {
    fn begin(&mut self, _: &mut CareerState) {}

    fn keep_table(
        &mut self,
        _: &mut CareerState,
        _: &RunningCompetition,
        _: &dyn TableTeams,
        _: u16,
    ) -> Result<(), PlayError> {
        Ok(())
    }

    fn competition_finished(&mut self, _: Finished) {}

    fn restore_early_table(
        &mut self,
        _: &mut CareerState,
        _: &mut RunningCompetition,
        _: &dyn TableTeams,
        _: u16,
    ) -> Result<(), PlayError> {
        Ok(())
    }

    fn table_ended(&mut self, _: &mut CareerState, _: TeamFileNumber) {}

    fn cup_ended(&mut self, _: &mut CareerState, _: TeamFileNumber, _: (u16, u16)) {}

    fn decide(
        &mut self,
        _: TeamFileNumber,
        _: (&mut CareerState, &mut Entrants),
        _: &mut [u8],
        _: bool,
    ) -> Result<(), DecideError> {
        Ok(())
    }

    fn holders_ended(&mut self, _: &mut CareerState, _: [u16; 3]) {}

    fn uefa_keep_table(
        &mut self,
        _: &mut CareerState,
        _: &RunningCompetition,
        _: bool,
    ) -> Result<(), EntrantsError> {
        Ok(())
    }

    fn uefa_country(
        &mut self,
        _: &mut CareerState,
        _: &[[u8; RECORD_LEN]],
        _: [u16; 3],
    ) -> Result<(), UefaQualifyingError> {
        Ok(())
    }

    fn uefa_fill(
        &mut self,
        _: &mut CareerState,
        _: [u16; 3],
        _: Option<u16>,
    ) -> Result<Filled, UefaQualifyingError> {
        Ok(Filled::default())
    }

    fn uefa_post(&mut self, _: &mut CareerState) -> Vec<[u8; RECORD_LEN]> {
        Vec::new()
    }

    fn continental_country(&mut self, _: &mut CareerState, _: &[[u8; RECORD_LEN]]) {}

    fn continental_season_end(&mut self, _: &mut CareerState, _: &Entrants) {}

    fn cups_season_ended(&mut self, _: &mut CareerState) {}
}

/// What a country's season end reads: the world, the country, the pitch its competitions play
/// on.
#[derive(Debug, Clone, Copy)]
pub struct CountryEnd<'a> {
    /// The world.
    pub world: &'a World,
    /// The country.
    pub country: TeamFileNumber,
    /// The pitch.
    pub pitch: Pitch,
    /// The career's own competitions of the country.
    pub own: Own,
    /// The original's bugs fixed.
    pub fixes: BugFixes,
}

/// The career's own competitions of a country, each played in its slot (upstream's
/// `_currentCompetitionPtr`, `_secondaryCompetitionPtr`, `_tertiaryCompetitionPtr`,
/// `_diyCompetitionPtr`): its league (its division the career's, `current_division_index`; the
/// primary slot), its cup (the secondary slot), its league cup (the tertiary), its division's
/// play-off (the play-offs' slot, unless the career's manager is sacked).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Own {
    /// Its league.
    pub league: bool,
    /// Its cup.
    pub cup: bool,
    /// Its league cup.
    pub league_cup: bool,
    /// Its play-off.
    pub playoff: Option<PlayoffRef>,
}

/// The season end's records a country's competitions write: the qualified teams' caches, the
/// divisions' scratch.
pub struct EndRecords<'a> {
    /// The qualified teams' caches.
    pub entrants: &'a mut Entrants,
    /// The divisions' scratch.
    pub scratch: &'a mut Scratch,
}

/// Why a country's season end cannot be played as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SeasonEndError {
    /// Upstream halts (`PanicHaltLoop`) with this reason.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// A country of no table of its own, or of no league (upstream reads past its tables).
    #[error("country {0} has no league of its own")]
    NoLeague(u8),
    /// A record the world resolves to no competition.
    #[error("a record of no competition")]
    Record,
    /// More qualified teams' indices than upstream's array holds, or one past those gathered
    /// (upstream writes or reads past it).
    #[error("qualified teams' indices past upstream's")]
    Indices,
    /// A play-off's link shorter than its teams' indices (upstream reads past it).
    #[error("a play-off's link past its bytes")]
    Link,
    /// A career's own competition of a slot not a slot's length.
    #[error("a slot of {0} bytes")]
    Slot(usize),
    /// The parked selection.
    #[error(transparent)]
    State(#[from] CareerStateError),
    /// A place, a row or a list past upstream's tables (upstream reads or writes past them).
    #[error("past upstream's tables")]
    Past,
    /// A competition's advance.
    #[error(transparent)]
    Advance(#[from] FromRecordError),
    /// The qualified teams' caches.
    #[error(transparent)]
    Entrants(#[from] EntrantsError),
    /// A world's cup's clubs.
    #[error(transparent)]
    Cups(#[from] CupsError),
    /// The divisions' scratch.
    #[error(transparent)]
    Scratch(#[from] ScratchError),
    /// A table kept.
    #[error(transparent)]
    Table(#[from] PlayError),
    /// A world's league play-offs' decision.
    #[error(transparent)]
    Decide(#[from] DecideError),
    /// A tournament's stage ended.
    #[error(transparent)]
    Stage(#[from] NextStageError),
    /// A knockout's next round.
    #[error(transparent)]
    Knockout(#[from] CupPlayError),
    /// A knockout's next round in the calendar.
    #[error(transparent)]
    Calendar(#[from] CalendarError),
    /// The manager's record of the season.
    #[error(transparent)]
    SeasonRecord(#[from] SeasonRecordError),
    /// A world's qualifying rounds.
    #[error(transparent)]
    Qualifying(#[from] UefaQualifyingError),
}

/// A country's competitions advanced from their records: the competition under way and the
/// tournament's state, the records' play, the results, what runs, the menus, the generators.
pub(super) struct Advancing<'c, 'p, F, S, R> {
    /// The competition under way.
    pub(super) competition: &'c mut RunningCompetition,
    /// The tournament's state.
    pub(super) tournament: &'c mut TournamentState,
    /// The records' play.
    pub(super) play: &'c mut RecordPlay<'p, F, S>,
    /// The results.
    pub(super) results: &'c mut R,
    /// What runs.
    pub(super) running: Running,
    /// The game.
    pub(super) game: Game,
    /// The menus.
    pub(super) show: Show<'c>,
    /// The generators.
    pub(super) rng: &'c mut Rng,
}

impl<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads> Advancing<'_, '_, F, S, R> {
    /// `record` advanced from its record ([`advance_from_record`]).
    pub(super) fn advance(
        &mut self,
        state: &mut CareerState,
        record: &FromRecord<'_>,
    ) -> Result<(), FromRecordError> {
        advance_from_record(
            state,
            (&mut *self.competition, &mut *self.tournament),
            (record, &mut *self.play),
            (&mut *self.results, self.running, self.game),
            &mut *self.show,
            self.rng,
        )
    }

    /// The winner of the competition just advanced, of `kind` ([`winner`]).
    fn winner(&self, kind: FinishedKind) -> Option<u16> {
        winner(self.competition, self.tournament, kind)
    }
}

/// The winner of `competition` just advanced, of `kind` (upstream `careerCompetitionFinished`):
/// its result; a cup's of none, the tournament's when it finished. None for none.
fn winner(
    competition: &RunningCompetition,
    tournament: &TournamentState,
    kind: FinishedKind,
) -> Option<u16> {
    let mut winner = competition.result_code().cast_unsigned();
    let league = matches!(kind, FinishedKind::League);
    if !league && winner == NONE && tournament.competition_finished() != 0 {
        winner = tournament.result_code().cast_unsigned();
    }
    (winner != NONE).then_some(winner)
}

/// Country `country`'s league and cups (its `_competitionsTable` entry: the primary, the
/// secondary and tertiary).
fn own_competitions(
    world: &World,
    country: TeamFileNumber,
) -> Result<(LeagueRef, &[CupRef]), SeasonEndError> {
    let no_league = || SeasonEndError::NoLeague(country.0);
    let table = world
        .country_tables()
        .iter()
        .find(|table| table.number == country)
        .ok_or_else(no_league)?;
    match &table.content {
        TableContent::Own { leagues, cups, .. } => {
            Ok((*leagues.first().ok_or_else(no_league)?, cups.as_slice()))
        }
        TableContent::Region(_) => Err(no_league()),
    }
}

/// The numbers of a cup record's listed teams, as many as it counts (none below 0).
fn listed(cup: &Cup) -> Vec<u16> {
    let teams = usize::try_from(cup.record.teams.byte().cast_signed()).unwrap_or_default();
    cup.seeds
        .iter()
        .map(|seed| u16::from_be_bytes([seed.file.0, seed.ordinal.0]))
        .take(teams)
        .collect()
}

/// A cup of the country advanced at the season's end
/// (`Career_ProcessSecondaryCompetitionForNextSeason`, `…Tertiary…`): a cup's record (else a
/// halt), advanced from the record the world names in its stead
/// (`Career_AutoAdvanceCupCompetitionFromRecord`), its teams its listed ones or its file's.
fn advance_cup<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
    (end, cup): (&CountryEnd<'_>, CupRef),
) -> Result<(), SeasonEndError> {
    let world = end.world;
    match world.cup(cup).record.comp.kind {
        CompetitionType::Cup => {}
        CompetitionType::League | CompetitionType::Tournament => {
            return Err(SeasonEndError::Halt(WRONG_RECORD));
        }
    }
    with_cup_record(world, state, (cup, end.pitch), |state, record| {
        advancing.advance(state, record)
    })?
    .ok_or(SeasonEndError::Record)??;
    Ok(())
}

/// `run` over cup `cup`'s record as an advance of it reads it on `pitch`
/// (`Career_AutoAdvanceCupCompetitionFromRecord`): the record the world names in its stead, its
/// teams its listed ones (a world's cup's this season's clubs, [`enter_world_cup`]) or its
/// file's. None for a record that does not resolve.
///
/// # Errors
///
/// [`CupsError`] for a world's cup's clubs past its data.
pub(crate) fn with_cup_record<T>(
    world: &World,
    state: &mut CareerState,
    (cup, pitch): (CupRef, Pitch),
    run: impl FnOnce(&mut CareerState, &FromRecord<'_>) -> T,
) -> Result<Option<T>, CupsError> {
    let advanced = world.advanced_from(cup);
    let Ok(resolved) = WorldKnockout::resolve(world, CompetitionRef::Cup(advanced), Source::Record)
    else {
        return Ok(None);
    };
    let start = resolved.start(pitch);
    let record = world.cup(advanced);
    let header = &record.record.comp;
    let listed = listed(record);
    let entered = if header.team_list_offset.byte() == 0 {
        None
    } else {
        enter_world_cup(world, state, advanced)?
    };
    let spec = match &entered {
        Some((cup, clubs)) => Spec::WorldCup { clubs, cup },
        None if header.team_list_offset.byte() == 0 => Spec::Cup {
            file: header.team_number.byte(),
            teams: i16::from(record.record.teams.byte().cast_signed()),
        },
        None => Spec::Listed(&listed),
    };
    Ok(Some(run(
        state,
        &FromRecord {
            start: RecordStart::Cup(&start),
            spec,
            comp_id: header.comp_id.byte(),
        },
    )))
}

/// A division's promotion play-off played (`processDiyLeagueQualificationEntry`'s automatic
/// branch): the career club no one's to play for and the computer's while it plays; its teams
/// the gathered qualified teams its link's indices name (a play-off's record of no list
/// halts), advanced from its record; its link's weights applied to the scratch by its places.
fn play_off<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
    (end, playoff, gathered): (&CountryEnd<'_>, &DivisionPlayoff, &[u16]),
    scratch: &mut Scratch,
) -> Result<(), SeasonEndError> {
    let world = end.world;
    let record = &world.playoff(playoff.playoff).record;
    let sacked = state.scalars.youre_sacked != 0;
    if !sacked && end.own.playoff == Some(playoff.playoff) {
        return own_play_off(state, advancing, (end, playoff), scratch);
    }
    // Faithful to the original: its teams a signed byte's count (none below 1).
    let count = usize::try_from(record.teams.byte().cast_signed()).unwrap_or_default();
    let saved = (state.scalars.sel_team_number, state.club[team_at::CONTROLS]);
    state.scalars.sel_team_number = NONE;
    state.club[team_at::CONTROLS] = TeamControls::Computer.into();
    if record.comp.team_list_offset.byte() == 0 {
        return Err(SeasonEndError::Halt(WRONG_RECORD));
    }
    let teams = (0..count)
        .map(|at| {
            let word = playoff
                .link
                .get(2 * at..2 * at + 2)
                .ok_or(SeasonEndError::Link)?;
            let index = u16::from_be_bytes([word[0], word[1]]);
            // The gathered words as upstream reads them: big-endian, the image's bytes.
            gathered
                .get(usize::from(index))
                .map(|&word| word.swap_bytes())
                .ok_or(SeasonEndError::Indices)
        })
        .collect::<Result<Vec<u16>, _>>()?;
    let resolved = WorldKnockout::resolve(
        world,
        CompetitionRef::Playoff(playoff.playoff),
        Source::Record,
    )
    .map_err(|_| SeasonEndError::Record)?;
    let start = resolved.start(end.pitch);
    advancing.advance(
        state,
        &FromRecord {
            start: RecordStart::Cup(&start),
            spec: Spec::Listed(&teams),
            comp_id: record.comp.comp_id.byte(),
        },
    )?;
    let weights = playoff.link.get(2 * count..).ok_or(SeasonEndError::Link)?;
    scratch.apply_weights(
        state,
        (&mut *advancing.competition, weights),
        advancing.running.career,
    )?;
    (state.scalars.sel_team_number, state.club[team_at::CONTROLS]) = saved;
    Ok(())
}

/// The career's own play-off at the season's end (`processDiyLeagueQualificationEntry`'s own
/// branch): its link past its teams' indices; the parked selection back, its slot loaded, its
/// menu shown, its link's weights applied to the scratch, the selection parked again.
fn own_play_off<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
    (end, playoff): (&CountryEnd<'_>, &DivisionPlayoff),
    scratch: &mut Scratch,
) -> Result<(), SeasonEndError> {
    let record = &end.world.playoff(playoff.playoff).record;
    // Faithful to the original: its teams a signed byte's count, the link moved past them
    // (before it for a count below 0: upstream reads before the link).
    let count =
        usize::try_from(record.teams.byte().cast_signed()).map_err(|_| SeasonEndError::Link)?;
    let weights = playoff.link.get(2 * count..).ok_or(SeasonEndError::Link)?;
    load_own(state, advancing, |state| {
        &state.scalars.diy_competition_context
    })?;
    show_cup(advancing);
    scratch.apply_weights(
        state,
        (&mut *advancing.competition, weights),
        advancing.running.career,
    )?;
    state.park_selected();
    Ok(())
}

/// The career's own cup at the season's end (`Career_ProcessSecondaryCompetitionForNextSeason`'s,
/// `…Tertiary…`'s own branch): a cup's record (else a halt); the parked selection back, its slot
/// loaded, its menu shown (the caller caches it, tells its finish and parks the selection).
fn own_cup<F, S, R>(
    state: &mut CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
    (end, cup): (&CountryEnd<'_>, CupRef),
    slot: fn(&CareerState) -> &[u8],
) -> Result<(), SeasonEndError> {
    match end.world.cup(cup).record.comp.kind {
        CompetitionType::Cup => {}
        CompetitionType::League | CompetitionType::Tournament => {
            return Err(SeasonEndError::Halt(WRONG_RECORD));
        }
    }
    load_own(state, advancing, slot)?;
    show_cup(advancing);
    Ok(())
}

/// The career's own competition's slot `context` (a slot's bytes) loaded into the competition
/// under way and the tournament's state, the parked selection back first
/// (`RestoreSelectedTeams`, `Career_LoadCompetitionSlotStateFromBuffer`).
pub(super) fn load_own<F, S, R>(
    state: &mut CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
    slot: fn(&CareerState) -> &[u8],
) -> Result<(), SeasonEndError> {
    state.restore_selected()?;
    let context = slot(state);
    let image: &[u8; SLOT_LEN] = context
        .get(..SLOT_LEN)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(SeasonEndError::Slot(context.len()))?;
    SlotBuffer::from_image(image).load(advancing.competition, advancing.tournament);
    Ok(())
}

/// A country's competitions at the season's end, none of them the career's own
/// (`Career_ProcessCompetitionForNextSeason`): the tertiary's cached winner none, nor any club of
/// the country before at its league's places ([`BugFixes::SHORT_LEAGUES`]); its league's
/// divisions each advanced from its record (`Career_AutoAdvanceInternationalCompetitionFixtures`),
/// the top's qualified teams cached, its finish told, its moves counted in the scratch, its
/// table kept, its qualified teams' indices gathered; each division's promotion play-off played
/// ([`division_playoff`]); the top table's end told; its cup advanced (the record the world
/// names in its stead), its qualified teams cached, its finish and end told; its league cup
/// likewise, its winner none of a cup of no European place
/// ([`league_cup_europe`](openswos_competition::national_cups::league_cup_europe)); the scratch
/// checked; the country's moves decided by its components.
///
/// # Errors
///
/// [`SeasonEndError`]'s: the state is left part changed, as upstream's halts leave it.
pub fn end_country<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    (end, records): (&CountryEnd<'_>, EndRecords<'_>),
    (play, results, components): (
        &mut RecordPlay<'_, F, S>,
        &mut R,
        &mut dyn SeasonEndComponents,
    ),
    (running, game): (Running, Game),
    show: Show<'_>,
    rng: &mut Rng,
) -> Result<(), SeasonEndError> {
    let EndRecords { entrants, scratch } = records;
    let world = end.world;
    let auto_advance = running.career;
    entrants.tertiary = NONE;
    if end.fixes.contains(BugFixes::SHORT_LEAGUES) {
        entrants.clear_primary();
    }
    let (league, cups) = own_competitions(world, end.country)?;
    let mut advancing = Advancing {
        competition,
        tournament,
        play,
        results,
        running,
        game,
        show,
        rng,
    };
    let record = &world.league(league).record;
    match record.comp.kind {
        CompetitionType::League => {}
        // A world's leagues are leagues (its checks): upstream's paths of the others unreached.
        CompetitionType::Cup | CompetitionType::Tournament => return Err(SeasonEndError::Record),
    }
    let comp_id = record.comp.comp_id.byte();
    let file = record.comp.team_number.byte();
    let divisions = record.divisions_count.byte();
    components.begin(state);
    let mut gathered = Vec::new();
    for division in 0..divisions {
        let index = usize::from(division);
        let teams = record
            .divisions
            .get(index)
            .ok_or(SeasonEndError::Record)?
            .teams
            .byte();
        if end.own.league && u16::from(division) == state.scalars.current_division_index {
            // The career's own division: its slot, its table's menu.
            load_own(state, &mut advancing, |state| {
                &state.scalars.primary_competition_context
            })?;
            show_table(state, &mut advancing)?;
            if division == 0 {
                entrants.cache_primary(state, advancing.competition, auto_advance)?;
                components.uefa_keep_table(state, advancing.competition, auto_advance)?;
            }
            state.park_selected();
        } else {
            let resolved = WorldDivision::resolve(
                world,
                CompetitionRef::League(league),
                Source::Record,
                index,
            )
            .map_err(|_| SeasonEndError::Record)?;
            let start = resolved.start(end.pitch);
            advancing.advance(
                state,
                &FromRecord {
                    start: RecordStart::Division(&start),
                    spec: Spec::Division {
                        file,
                        division,
                        teams: i16::from(teams.cast_signed()),
                    },
                    comp_id,
                },
            )?;
            if end.own.league {
                let held = Held::new(state, auto_advance, advancing.play.phases);
                components.restore_early_table(
                    state,
                    advancing.competition,
                    &held,
                    u16::from(division),
                )?;
            }
            if division == 0 {
                entrants.cache_primary(state, advancing.competition, auto_advance)?;
                components.uefa_keep_table(state, advancing.competition, auto_advance)?;
            }
        }
        if let Some(winner) = advancing.winner(FinishedKind::League) {
            components.competition_finished(Finished {
                comp_id,
                kind: FinishedKind::League,
                division,
                winner,
            });
        }
        scratch.count_moves(state, advancing.competition)?;
        let held = Held::new(state, auto_advance, advancing.play.phases);
        components.keep_table(state, advancing.competition, &held, u16::from(division))?;
        gather_qualified(advancing.competition, &mut gathered)?;
        if gathered.len() > QUALIFIED_INDICES {
            return Err(SeasonEndError::Indices);
        }
    }
    for division in 0..usize::from(divisions) {
        if let Some(playoff) = division_playoff(world, league, division) {
            play_off(state, &mut advancing, (end, &playoff, &gathered), scratch)?;
        }
    }
    components.table_ended(state, end.country);
    if let Some(&cup) = cups.first() {
        if end.own.cup {
            own_cup(state, &mut advancing, (end, cup), |state| {
                &state.scalars.competition_context
            })?;
        } else {
            advance_cup(state, &mut advancing, (end, cup))?;
        }
        entrants.cache_secondary(state, advancing.competition, auto_advance)?;
        finished(
            &advancing,
            components,
            world.cup(cup),
            FinishedKind::SecondCup,
        );
        if end.own.cup {
            state.park_selected();
        }
        let [winner, finalist, ..] = entrants.secondary;
        components.cup_ended(state, end.country, (winner, finalist));
        if let Some(&league_cup) = cups.get(1) {
            if end.own.league_cup {
                own_cup(state, &mut advancing, (end, league_cup), |state| {
                    &state.scalars.tertiary_competition_context
                })?;
            } else {
                advance_cup(state, &mut advancing, (end, league_cup))?;
            }
            entrants.cache_tertiary(state, advancing.competition, auto_advance)?;
            finished(
                &advancing,
                components,
                world.cup(league_cup),
                FinishedKind::ThirdCup,
            );
            if end.own.league_cup {
                state.park_selected();
            }
            if !league_cup_europe(world.national_cups(), league_cup) {
                entrants.tertiary = NONE;
            }
        }
    }
    scratch.validate(state, world.team_numbering())?;
    components.decide(
        end.country,
        (state, entrants),
        &mut scratch.moves,
        auto_advance,
    )?;
    Ok(())
}

/// Cup `cup`'s finish told, of `kind`, its winner any.
fn finished<F, S, R>(
    advancing: &Advancing<'_, '_, F, S, R>,
    components: &mut dyn SeasonEndComponents,
    cup: &Cup,
    kind: FinishedKind,
) where
    F: TeamFiles,
    S: Fn(u8) -> Option<u8>,
    R: CareerLoads,
{
    if let Some(winner) = advancing.winner(kind) {
        components.competition_finished(Finished {
            comp_id: cup.record.comp.comp_id.byte(),
            kind,
            division: 0,
            winner,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::career;
    use crate::state::{Contests, Markets, SeasonTotals, Teams};
    use openswos_career_save_resource::CareerScalars;
    use openswos_competition::national_cups::CupsState;
    use openswos_competition::running::IMAGE_LEN;
    use openswos_competition::tournament::STATE_LEN;
    use openswos_sim::CAREER_RECORD_LEN;
    use openswos_world::fixture::package_of_cups;

    /// A team's word.
    const TEAM: u16 = 0x0E05;

    /// See [`TEAM`].
    const OTHER: u16 = 0x0E07;

    /// No team.
    struct NoTeams;

    impl TableTeams for NoTeams {
        fn name(&self, _: i32) -> Option<Vec<u8>> {
            None
        }

        fn numbers(&self, _: i32) -> Option<openswos_competition::table::TeamNumbers> {
            None
        }
    }

    #[test]
    fn no_world_s_components_keep_every_table_and_change_nothing() {
        let mut none = NoSeasonEndComponents;
        let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        let held = competition.clone();
        let mut scratch = [OTHER.to_be_bytes()[0]; 2];
        let mut state = CareerState {
            scalars: CareerScalars::default(),
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams::default(),
            contests: Contests::default(),
            seasons: Vec::new().into(),
            world: Default::default(),
        };
        let career = state.clone();
        none.begin(&mut state);
        assert_eq!(
            none.keep_table(&mut state, &competition, &NoTeams, 0),
            Ok(())
        );
        assert_eq!(
            none.restore_early_table(&mut state, &mut competition, &NoTeams, 0),
            Ok(())
        );
        let mut entrants = Entrants::fresh();
        let before = entrants.clone();
        assert_eq!(
            none.decide(
                TeamFileNumber(0),
                (&mut state, &mut entrants),
                &mut scratch,
                false
            ),
            Ok(())
        );
        assert_eq!(entrants, before);
        assert_eq!(competition, held);
        assert_eq!(scratch, [OTHER.to_be_bytes()[0]; 2]);
        assert_eq!(state, career);
    }

    #[test]
    fn a_competitions_winner_is_its_result_a_cups_of_none_the_tournaments() {
        let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        let mut tournament = TournamentState::from_image(&[0; STATE_LEN]);
        tournament.set_result_code(OTHER.cast_signed());
        competition.set_result_code(TEAM.cast_signed());
        assert_eq!(
            winner(&competition, &tournament, FinishedKind::SecondCup),
            Some(TEAM)
        );
        competition.set_result_code(NONE.cast_signed());
        assert_eq!(
            winner(&competition, &tournament, FinishedKind::SecondCup),
            None,
            "unfinished"
        );
        tournament.set_competition_finished(1);
        assert_eq!(
            winner(&competition, &tournament, FinishedKind::ThirdCup),
            Some(OTHER)
        );
        assert_eq!(
            winner(&competition, &tournament, FinishedKind::League),
            None,
            "a league's own"
        );
    }

    #[test]
    fn a_world_s_cup_is_advanced_from_this_season_s_clubs() {
        let world = World::from_package(&package_of_cups()).expect("a valid world");
        let [cup] = world.national_cups() else {
            panic!("one cup");
        };
        let mut state = career();
        let spec = with_cup_record(
            &world,
            &mut state,
            (cup.cup, Pitch::Seasonal),
            |_, record| match record.spec {
                Spec::WorldCup { clubs, cup } => Some((clubs.to_vec(), cup.cup)),
                Spec::Listed(_)
                | Spec::Division { .. }
                | Spec::Cup { .. }
                | Spec::Tournament { .. } => None,
            },
        );
        assert_eq!(spec, Ok(Some(Some((cup.real.clone(), cup.cup)))));
        assert_ne!(state.world.cups, CupsState::default(), "its clubs kept");
    }
}
