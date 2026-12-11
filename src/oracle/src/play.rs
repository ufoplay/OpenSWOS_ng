//! A league played (upstream src/diy_competition.c): its next fixture
//! (`DIY_GetCurrentFixtureTeamPtrs`), its progress after a match
//! (`DIY_AdvanceLeagueProgressAfterMatch`), a match's result recorded
//! (`DIY_PlayOrSimulateLeagueFixture`, its result given cached, so no simulation runs; or
//! upstream's simulated, [`crate::sim_play`]), its
//! qualifiers (`DIY_UpdateLeagueQualifiers`), its season's moves
//! (`DIY_UpdatePromotionRelegationScratchCounts`), each from an image of the competition.

use crate::Oracle;
use crate::ffi;
use crate::played::{GameCall, StandIn};
use crate::running::IMAGE_LEN;
use crate::tournament::STATE_LEN;

/// The team word [`Oracle::set_team_words`] gives the record of a team of global number
/// `number` (`countryNumber`, `teamOrdinal`, big-endian): its bytes swapped, a word unlike the
/// number.
#[must_use]
pub fn team_word(number: u16) -> u16 {
    number.swap_bytes()
}

/// The teams a league's functions read: each selected team's name (`teamName`) and global team
/// number (`globalTeamNumber`), by its identity, and the career club's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Teams {
    /// The selected teams' names and numbers, by identity.
    pub selected: Vec<(Vec<u8>, u16)>,
    /// The career club's.
    pub career: (Vec<u8>, u16),
}

/// What `DIY_PlayOrSimulateLeagueFixture` reads: the competition, the tournament's state, the
/// teams, the match's result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultSetup {
    /// The competition under way before.
    pub competition: Box<[u8; IMAGE_LEN]>,
    /// The tournament's state before.
    pub state: Box<[u8; STATE_LEN]>,
    /// The teams.
    pub teams: Teams,
    /// The home side's goals and the away side's (below 0x8000: the cache holds a signed word),
    /// or none: upstream's simulation in the session set
    /// ([`Oracle::set_simulation`](crate::Oracle::set_simulation)).
    pub goals: Option<(u16, u16)>,
}

/// The season's moves as upstream counts them: each team's change in the scratch of the
/// teams' divisions (by the global numbers [`Teams`] gives), and the career club's flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovesCounted {
    /// Each selected team's change, by identity.
    pub selected: Vec<i8>,
    /// The career club's change.
    pub career: i8,
    /// `_playPromotedAnimation`.
    pub promoted: bool,
    /// `_playRelegatedAnimation`.
    pub relegated: bool,
}

/// An auto-advance's outcome: the competition, the tournament's state, the DIY menus shown (0
/// the league's, 1 the cup's, each its view-only argument).
pub type Advanced = (Box<[u8; IMAGE_LEN]>, Box<[u8; STATE_LEN]>, Vec<(u8, u16)>);

/// The chairman's messages shown: each its code and the name it shows.
pub type Messages = Vec<(u16, Vec<u8>)>;

/// A unit of upstream's season's flow (src/career_status.c, src/menus.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeasonFlowCall {
    /// `Career_HandleRetirement`.
    Retirement,
    /// `Career_PostMatchUpdate`.
    PostMatch,
    /// `SeasonFinished`.
    Finished,
}

/// A competition's finish upstream tells the career's mods (`ModHooks_CompetitionFinished`):
/// the season, its id, its kind (`MODCOMP_*`), its division, its winner.
pub type FinishedCall = (u16, u8, u8, u8, u16);

/// The career's own records of a country's season end (`_currentCompetitionPtr` its league,
/// `_secondaryCompetitionPtr` its cup, `_tertiaryCompetitionPtr` its league cup,
/// `_diyCompetitionPtr` a division's play-off: `_div1Playoffs` of 1, `_div2Playoffs` of 2,
/// `_div3Playoffs` of 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OwnRecords {
    /// Its league.
    pub league: bool,
    /// Its cup.
    pub cup: bool,
    /// Its league cup.
    pub league_cup: bool,
    /// A division's play-off.
    pub playoff: Option<u8>,
}

/// An entry chosen in a scripted menu (src/diy_competition.c's handlers): a league's (its
/// next match, a result, a computer's fixture's result, its exit, a match played) or a cup's
/// (its state's entry, a result, a computer's tie's result, its exit, a match played), the
/// entries' ordinals; a played match's the oracle's stand-in's ([`StandIn`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuCommand {
    /// `DIYLeagueTournamentNextMatch`.
    LeagueNext,
    /// `DIYLeagueTournamentResult`.
    LeagueResult(u16),
    /// `DIYLeagueTournamentViewResult`.
    LeagueViewResult(u16),
    /// `DIYLeagueTournamentExit`.
    LeagueExit,
    /// `DIYCupOnSelect1`.
    CupNext,
    /// `DIYCupOnSelect5`.
    CupResult(u16),
    /// `DIYCupOnSelect8`.
    CupViewResult(u16),
    /// `DIYCupOnSelect10`.
    CupExit,
    /// `DIYLeagueTournamentMatch`, its match the stand-in's.
    LeagueMatch(u16, StandIn),
    /// `DIYLeagueTournamentOnSelect4`, its match the stand-in's.
    LeagueWatch(u16, StandIn),
    /// `DIYLeagueTournamentViewMatch`, its match the stand-in's.
    LeagueViewMatch(u16, StandIn),
    /// `DIYCupOnSelect3`, its match the stand-in's.
    CupMatch(u16, StandIn),
    /// `DIYCupOnSelect4`, its match the stand-in's.
    CupWatch(u16, StandIn),
    /// `DIYCupOnSelect6`, its match the stand-in's.
    CupViewMatch(u16, StandIn),
    /// `DIYCupOnSelect7`, its match the stand-in's.
    CupViewWatch(u16, StandIn),
}

/// A match day's sequence of src/career_teams.c.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DaySequence {
    /// `Career_PlayMatchMenuLoop`.
    PlayMatchMenuLoop,
    /// `Career_NextMatch`.
    NextMatch,
    /// `CareerPlayMatch`.
    CareerPlayMatch,
}

/// A calendar record of a slot's competition (src/diy_competition.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalendarRecord {
    /// A league's fixtures (`DIY_RecordLeagueFixtureResultAndAdvanceProgress`), the friendly's
    /// name its own when it is; with `reset`, as a tournament's first stage of a league
    /// (`DIY_PostLoadCompetitionDispatch`: its slot's format a league's, the fixtures recorded,
    /// its progress reset after, `diy_ResetCompetitionStatsAndProgress`).
    League {
        /// Whether the competition is named the friendly.
        friendly: bool,
        /// Whether its progress is reset after.
        reset: bool,
    },
    /// A cup's round (`DIY_RecordCupBracketProgress`).
    Bracket,
}

/// A call of the career's calendar (src/career_teams.c's key cache).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalendarCall {
    /// Room for an entry of `bytes` sorted by `key` (`TeamSelectionKeyCache_InsertSpaceSorted`).
    Insert {
        /// The key.
        key: u16,
        /// The room's bytes.
        bytes: u16,
    },
    /// The entries of a competition slot's bytes (`TeamSelectionKeyCache_BuildFromCompetitionBlock`).
    Build(Vec<u8>),
    /// Entry `index`'s offset (`TeamSelectionKeyCache_GetListPtr`).
    List(u16),
    /// An entry's element's offset (`TeamSelectionKeyCache_GetListElementPtr`).
    Element {
        /// The entry.
        index: u16,
        /// The element.
        element: u16,
    },
    /// The current entry's element's offset (`TeamSelectionKeyCache_GetCurrentSelectedElementPtr`).
    CurrentElement,
    /// The career's finished flag (`Career_UpdateCareerFinishedFlag`).
    Finished,
    /// The next day (`Career_AdvanceToNextTeamSelectionKeyCacheEntry`).
    Advance,
    /// A slot's entries retired (`Career_RetireSlotCalendarEntries`).
    Retire(u8),
}

/// The career's own competitions in play at the season's update: a club coach's country's
/// records, the career contests whose copies a national coach's primary slot and the European
/// cups' slot play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SeasonOwn {
    /// A club coach's country's records.
    pub country: OwnRecords,
    /// The primary slot's career contest.
    pub primary: Option<usize>,
    /// The European cups' slot's career contest.
    pub quaternary: Option<usize>,
}

/// A country's season end's outcome: the last competition advanced, the scratch after, the
/// finishes told.
pub type CountryEnded = (Advanced, Vec<u8>, Vec<FinishedCall>);

/// The bytes of a slot (`sizeof(CompetitionSlotBuffer)`).
pub const SLOT_BYTES: usize = STATE_LEN + IMAGE_LEN;

/// A slot call's outcome: the slot, the competition, the tournament's state.
pub type SlotOutcome = (
    Box<[u8; SLOT_BYTES]>,
    Box<[u8; IMAGE_LEN]>,
    Box<[u8; STATE_LEN]>,
);

/// A scratch call's outcome: the competition, the scratch, the indices gathered.
pub type ScratchOutcome = (Box<[u8; IMAGE_LEN]>, Vec<u8>, Vec<u16>);

/// Which of upstream's advances from a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FromRecordCall {
    /// `Career_AutoAdvanceCupCompetitionFromRecord`.
    Cup,
    /// `Career_AutoAdvanceLeagueCompetitionFromRecord`.
    League,
    /// `Career_AutoAdvanceInternationalCompetitionFixtures` of a division.
    International(u16),
}

/// Which of upstream's auto-advances.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvanceCall {
    /// `Career_AutoAdvanceLeagueFixtures`.
    League,
    /// `Career_AutoAdvanceCupMatches`.
    Cup,
    /// `Career_AutoAdvanceCompetitionSlots`.
    Stages,
}

/// An auto-advance's competition, its tournament's state, its teams, which advance and what
/// runs (an advance of the career, the season's update, an international advance, a league team
/// highlighted).
#[derive(Debug, Clone)]
pub struct AdvanceSetup {
    /// The competition under way.
    pub competition: Box<[u8; IMAGE_LEN]>,
    /// The tournament's state.
    pub state: Box<[u8; STATE_LEN]>,
    /// The teams.
    pub teams: Teams,
    /// Which advance.
    pub call: AdvanceCall,
    /// What runs.
    pub running: (bool, bool, bool, bool),
}

impl Oracle {
    /// The games the played matches of the last scripted run's menus were started with, in
    /// turn (taken).
    #[must_use]
    pub fn scripted_games(&mut self) -> Vec<GameCall> {
        ffi::played::take_scripted()
    }
}

impl Oracle {
    /// Upstream's auto-advance of `setup`, its matches simulated by upstream's simulation (as
    /// [`Oracle::set_simulation`] sets it), the career a loaded one: the competition, the
    /// tournament's state and the DIY menus shown (0 the league's, 1 the cup's, each its
    /// view-only argument).
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    #[allow(
        clippy::type_complexity,
        reason = "the three results, as the C returns them"
    )]
    pub fn auto_advance(&mut self, setup: &AdvanceSetup) -> Result<crate::play::Advanced, u16> {
        ffi::play::auto_advance(setup)
    }

    /// Upstream's season end's scratch `call` (0 `DIY_UpdatePromotionRelegationScratchCounts`, 1
    /// `DIY_ApplyPromotionRelegationWeightsToScratch` of `weights`, 2
    /// `DIY_ValidateLeagueScratchBuffer`, 3 `DIY_CopyCompetitionTeamIndexTable`, 4
    /// `DIY_LoadLeagueScratchFromTable`, 5 `DIY_SaveLeagueScratchToTable`) on competition `image`
    /// and scratch `scratch`, the career's held teams its loads, `second_files` the countries
    /// over two team files (country, second file): the competition, the scratch and the indices
    /// gathered after.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn scratch_call(
        &mut self,
        call: u8,
        image: &[u8; IMAGE_LEN],
        (scratch, weights, second_files): (&[u8], &[u8], &[(u8, u8)]),
    ) -> Result<ScratchOutcome, u16> {
        ffi::play::scratch_call(call, image, (scratch, weights, second_files))
    }

    /// Upstream's advance of compiled record `record` (`call`), its matches simulated by
    /// upstream's simulation (as [`Oracle::set_simulation`] sets it), the career's held teams
    /// the teams' loads (the career set before), what runs and the session's pitch type
    /// (`session`): the competition, the tournament's state and the DIY menus shown; none when
    /// the tables have no such record.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn advance_from_record(
        &mut self,
        record: crate::league::CompiledRecord,
        call: FromRecordCall,
        session: ((bool, bool, bool, bool), u16),
    ) -> Option<Result<Advanced, u16>> {
        ffi::play::from_record(record, call, session)
    }

    /// Upstream's season-end update of European cup `cup`'s slot (0
    /// `Career_UpdateEuroCupCompetitionSlot`, 1 `…CupWinnersCup…`, 2 `…UefaCup…`), the career's
    /// own when `own` names its career contest (`_quaternaryCompetitionPtr` its copy; its slot
    /// and the parked selection the career's set), its matches simulated (as [`Oracle::set_simulation`] sets it), the career's
    /// held teams their loads, what runs and the session's pitch type (`session`): the
    /// competition, the tournament's state and the menus shown after (the qualified teams'
    /// caches [`Oracle::european_entrants`]').
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn update_european_slot(
        &mut self,
        cup: u8,
        session: ((bool, bool, bool, bool), u16),
        own: Option<usize>,
    ) -> Result<Advanced, u16> {
        ffi::play::update_european_slot(cup, session, own)
    }

    /// Upstream's season-end update of a national coach's finals' qualifiers (0
    /// `Career_UpdateEuropeanChampionshipCompetitions`, 1 `Career_UpdateWorldCupCompetitions`),
    /// the career's own the qualifier `own` names by its career contest (`_currentCompetitionPtr`
    /// its copy; its slot and the parked selection the career's set), its matches simulated (as [`Oracle::set_simulation`] sets
    /// it), the career's held teams their loads, what runs and the session's pitch type
    /// (`session`): the competition, the tournament's state and the menus shown after (the
    /// finals' copies' lists the career's contests').
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn update_national(
        &mut self,
        call: u8,
        session: ((bool, bool, bool, bool), u16),
        own: Option<usize>,
    ) -> Result<Advanced, u16> {
        ffi::play::update_national(call, session, own)
    }

    /// Upstream's `Career_LoadCompetitionSlotStateFromBuffer` (or with `store` its
    /// `Career_StoreCompetitionSlotStateToBuffer`) of slot `slot`, the competition under way
    /// `image` and the tournament's state `state` set first: the slot, the competition and the
    /// tournament's state after.
    pub fn slot_call(
        &mut self,
        store: bool,
        slot: &[u8; SLOT_BYTES],
        (image, state): (&[u8; IMAGE_LEN], &[u8; STATE_LEN]),
    ) -> SlotOutcome {
        ffi::play::slot_call(store, slot, (image, state))
    }

    /// Upstream's Copa Libertadores' qualification: prepared, then each step's country processed,
    /// its primary grid's champion and runner-up the step's records: the teams qualified and
    /// expected (the copy's list and the pool the career's).
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn copa_qualify(
        &mut self,
        steps: &[(u8, [[u8; crate::career::POOL_TEAM_LEN]; 2])],
    ) -> Result<(u16, u16), u16> {
        ffi::play::copa_qualify(steps)
    }

    /// Upstream's season-end update of the Copa's slot, the career's own when `own` (career
    /// contest `contest` its copy's), as [`Oracle::update_european_slot`]'s.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn update_copa(
        &mut self,
        session: ((bool, bool, bool, bool), u16),
        own: (usize, bool),
    ) -> Result<Advanced, u16> {
        ffi::play::update_copa(session, own)
    }

    /// Upstream's season end of country `country`'s competitions
    /// (`Career_ProcessCompetitionForNextSeason`), the career's own those `own` names, its matches
    /// simulated (as [`Oracle::set_simulation`] sets it), the career's held teams their loads,
    /// what runs and the session's pitch type (`session`), the scratch `scratch` (the qualified
    /// teams' caches as [`Oracle::set_european_entrants`] sets them): the last competition
    /// advanced, the scratch after and the finishes told.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn end_country(
        &mut self,
        country: u8,
        session: ((bool, bool, bool, bool), u16),
        (scratch, own): (&[u8], OwnRecords),
    ) -> Result<CountryEnded, u16> {
        ffi::play::end_country(country, session, (scratch, own))
    }

    /// Upstream's match day on the calendar's current slot, the slots' table the career's
    /// buffers, the competition under way and the tournament's state cleared first: its matches
    /// up to the club's (`Career_ProcessCurrentCompetitionSlotForMatch`), or with `after` on
    /// after it (`Career_ProcessCurrentCompetitionSlotAfterMatch`): the competition, the
    /// tournament's state and the menus after.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_match_day(
        &mut self,
        session: ((bool, bool, bool, bool), u16),
        after: bool,
    ) -> Result<Advanced, u16> {
        ffi::match_day::match_day(session, after)
    }

    /// Upstream's season's flow `call` on the career's globals, the slots' table the career's
    /// buffers, the competitions' pointers none (the league's slot the one played on), the
    /// competition under way and the tournament's state cleared first: the competition, the
    /// tournament's state and the menus after.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_season_flow(
        &mut self,
        session: ((bool, bool, bool, bool), u16),
        call: SeasonFlowCall,
    ) -> Result<Advanced, u16> {
        ffi::match_day::season_flow(session, call)
    }

    /// Upstream's match day's sequence `sequence`, its menus' entries chosen by `script` in
    /// turn through upstream's handlers (the competition under way and the tournament's state
    /// cleared first): the competition, the tournament's state and the menus after, the
    /// entries the script had left.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_day_sequence(
        &mut self,
        session: ((bool, bool, bool, bool), u16),
        sequence: DaySequence,
        script: Vec<MenuCommand>,
    ) -> Result<(Advanced, Vec<MenuCommand>), u16> {
        ffi::match_day::sequence(session, sequence, script)
    }

    /// Upstream's competition of record `record` set into the career's slot `slot`
    /// (`Career_SetCurrentCompetitionSlot`, of division `division`, its teams the selection's
    /// when `selected`): the competition, the tournament's state and no menus after.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_set_slot(
        &mut self,
        record: crate::league::CompiledRecord,
        (slot, division, selected): (u16, u16, bool),
    ) -> Result<Advanced, u16> {
        ffi::match_day::set_slot(record, (slot, division, selected))
    }

    /// Upstream's world's cup's record `record` written into the career's slot `slot`
    /// (src/world_cupd.c `build_tie`'s writes for the play-offs' slot, 4; `build_cup64`'s for
    /// the league cup's, 2), the record over `_div1Playoffs`' header as `make_record` builds it:
    /// the competition, the tournament's state and the menus after.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    ///
    /// # Panics
    ///
    /// For another slot, or more clubs than upstream's league cup's record holds.
    pub fn career_slot_cup(
        &mut self,
        record: &crate::level_cup::CupDRecord,
        slot: u16,
    ) -> Result<Advanced, u16> {
        ffi::match_day::slot_cup(record, slot)
    }

    /// Upstream's world's built cup's record `record` (src/uefa_coef.c `make_tie`'s: zeroed, a
    /// cup's type `kind`, its substitutes `substitutes`) into the European cups' slot mid-season
    /// as src/uefa_coef.c `slot3` sets it, its index `index`: the competition, the tournament's
    /// state and the menus after.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    ///
    /// # Panics
    ///
    /// For more clubs than upstream's league cup's record holds.
    pub fn career_euro_slot(
        &mut self,
        record: &crate::level_cup::CupDRecord,
        (kind, substitutes): (i8, i8),
        index: u16,
    ) -> Result<Advanced, u16> {
        ffi::match_day::euro_slot(record, (kind, substitutes), index)
    }

    /// Upstream's European cups' slot taking a record laid out as upstream's mid-season (a cup's
    /// or a tournament's by its header's type: src/conti_season.c `make_main`'s `s_groups`,
    /// `s_knockout`), as [`Oracle::career_euro_slot`] sets one.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    ///
    /// # Panics
    ///
    /// For a header not of its type's length.
    pub fn career_euro_slot_bytes(
        &mut self,
        record: &crate::conti_season::RecordBytes,
        index: u16,
    ) -> Result<Advanced, u16> {
        ffi::match_day::euro_slot_bytes(record, index)
    }

    /// Upstream's new season (`InitializeNewSeason`) on the career's globals, the divisions'
    /// scratch `scratch` (the season update's): the competition, the tournament's state and no
    /// menus after, the chairman's messages shown (each its code and name).
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_new_season(&mut self, scratch: &[u8]) -> Result<(Advanced, Messages), u16> {
        ffi::match_day::new_season(scratch)
    }

    /// The country of the competition upstream's career plays in its primary slot
    /// (`_currentCompetitionPtr`'s `teamNumber`, which its writer saves as
    /// `primary_country_code`); none without one. Read in lockstep
    /// ([`Oracle::keep_competition_pointers`]): otherwise each call clears the pointers.
    #[must_use]
    pub fn current_competition_country(&mut self) -> Option<u8> {
        ffi::match_day::current_competition_country()
    }

    /// The career's competitions' pointers kept between the calls (`keep`: a career played in
    /// lockstep, upstream's as its own calls leave them), or cleared before and after each (the
    /// default: each call's career its own).
    pub fn keep_competition_pointers(&mut self, keep: bool) {
        ffi::match_day::keep_pointers(keep);
    }

    /// Upstream's new career of club `team` at tick `tick` (`InitCareer`) on the career's
    /// globals: the competition, the tournament's state and no menus after, the chairman's
    /// messages shown.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_init(&mut self, team: u16, tick: u16) -> Result<(Advanced, Messages), u16> {
        ffi::match_day::init_career(team, tick)
    }

    /// Upstream's season game's start of compiled record `record`'s country, of division
    /// `division` (`InitNewSeason`): the competition, the tournament's state and no menus after.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn season_game(
        &mut self,
        record: crate::league::CompiledRecord,
        division: u16,
    ) -> Result<Advanced, u16> {
        ffi::match_day::season_game(record, division)
    }

    /// Upstream's loaded career's rebuild (`RebuildPointersAfterLoad`) on the career's
    /// globals, the competitions' pointers none first, a club's career: the competition, the
    /// tournament's state and no menus after, and the current, secondary, tertiary, quaternary
    /// and play-offs' competitions' addresses after.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn rebuild_after_load(&mut self) -> Result<(Advanced, [usize; 5]), u16> {
        ffi::match_day::rebuild_after_load()
    }

    /// The address of compiled record `record` (none of no such record) and of career contest
    /// `contest`'s copy (0 past the contests), as [`Oracle::rebuild_after_load`] reads them.
    #[must_use]
    pub fn competition_addresses(
        &mut self,
        record: Option<crate::league::CompiledRecord>,
        contest: usize,
    ) -> (Option<usize>, usize) {
        ffi::match_day::addresses(record, contest)
    }

    /// The files upstream's loads are given (`LoadFileEx`: each its name and bytes; none, every
    /// load unreachable).
    pub fn set_loaded_files(&mut self, files: Vec<(String, Vec<u8>)>) {
        ffi::career::set_files(files);
    }

    /// Upstream's play-offs' caches rebuilt at the league's end of England's division
    /// `division` (`DIY_RebuildCompetitionAndTeamSelectionCaches`), the competition under way
    /// and the tournament's state cleared first: the competition, the tournament's state and
    /// the menus after.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_play_offs(
        &mut self,
        session: ((bool, bool, bool, bool), u16),
        division: u16,
    ) -> Result<Advanced, u16> {
        ffi::match_day::play_offs(session, division)
    }

    /// Upstream's calendar record `record` of the career's slot `slot` loaded (the competition
    /// under way and the tournament's state cleared first): the competition and the tournament's
    /// state after.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_record(&mut self, slot: usize, record: CalendarRecord) -> Result<Advanced, u16> {
        ffi::match_day::record(slot, record)
    }

    /// The career's calendar's buffer set to `cache`, whole (the rest none).
    ///
    /// # Panics
    ///
    /// Past upstream's buffer.
    pub fn set_calendar(&mut self, cache: &[u8]) {
        ffi::calendar::set_cache(cache);
    }

    /// The career's calendar's buffer as upstream holds it, whole.
    #[must_use]
    pub fn calendar(&mut self) -> Vec<u8> {
        ffi::calendar::cache()
    }

    /// Upstream's calendar `call` on the career's globals, a career's game (`career`) or a
    /// season's: the offset it gives (an insert's, an entry's; none of the others).
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn calendar_call(&mut self, call: CalendarCall, career: bool) -> Result<usize, u16> {
        ffi::calendar::calendar(call, career)
    }

    /// Upstream's retire of slot `slot`'s entries (`Career_RetireSlotCalendarEntries`) on the
    /// career's globals, a career's game (`career`) or a season's, the slot holding a cup's
    /// record named `names` (long, short: none a null short name; none: no names) for the call:
    /// its outcome as [`Self::calendar_call`]'s, the rows it kept (`RetiredRows_At`; none
    /// before or after).
    pub fn calendar_retire_named(
        &mut self,
        slot: u8,
        names: Option<&(Vec<u8>, Option<Vec<u8>>)>,
        career: bool,
    ) -> (Result<usize, u16>, Vec<crate::rows_save::RetiredRaw>) {
        ffi::calendar::retire_named(slot, names, career)
    }

    /// Upstream's season's update (src/career_season.c
    /// `Career_AdvanceToNextSeason_UpdateCompetitions`) on the career set: the career's own
    /// competitions `own` in play (a club coach's of `country`), the session's flags and pitch
    /// type, the scratch the career's table gives: the last competition advanced, the scratch
    /// after, the finishes told.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn update_season(
        &mut self,
        session: ((bool, bool, bool, bool), u16),
        (country, own): (u8, SeasonOwn),
        scratch: &[u8],
    ) -> Result<CountryEnded, u16> {
        ffi::play::update_season(session, (country, own), scratch)
    }

    /// Upstream's career's next season (`ContinueCareerNextSeason`) as
    /// [`Oracle::update_season`] runs the update, the career's slots' buffers upstream's: as
    /// it, and the chairman's messages shown. A career in lockstep
    /// ([`Oracle::keep_competition_pointers`]) plays its own competitions, `own` unread.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn continue_next_season(
        &mut self,
        session: ((bool, bool, bool, bool), u16),
        (country, own): (u8, SeasonOwn),
        scratch: &[u8],
    ) -> Result<(CountryEnded, Messages), u16> {
        ffi::play::continue_next_season(session, (country, own), scratch)
    }

    /// Upstream's CONTINUE CAREER (`ContinueCareer`): after the career's last season the
    /// manager retired (the chairman's message of retirement, the game's variables a game of
    /// none's), else the next season as [`Oracle::continue_next_season`]'s; as it.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn continue_career(
        &mut self,
        session: ((bool, bool, bool, bool), u16),
        (country, own): (u8, SeasonOwn),
        scratch: &[u8],
    ) -> Result<(CountryEnded, Messages), u16> {
        ffi::play::continue_career(session, (country, own), scratch)
    }
}

impl Oracle {
    /// `DIY_GetCurrentFixtureTeamPtrs` of `image`, the teams `teams`: the image after (a
    /// split's stage frozen, its table sorted by the teams' names), and each side's standings
    /// row, home first (its record's offset in the image, 18 bytes a row).
    ///
    /// Unless a split pairs the match ([`Oracle::set_league_splits`]), the league's round robin
    /// is upstream's compiled one of its groups' size (the European Championships' by their
    /// id): the image must state a size of 2 to 24 and a match within it.
    #[must_use]
    pub fn fixture(
        &mut self,
        image: &[u8; IMAGE_LEN],
        teams: &Teams,
    ) -> (Box<[u8; IMAGE_LEN]>, (usize, usize)) {
        ffi::play::fixture(image, teams)
    }

    /// The records of `teams` given their team words ([`team_word`] of each one's number), as a
    /// kept table reads them (a split's stage tables), until a test writes the records again.
    pub fn set_team_words(&mut self, teams: &Teams) {
        ffi::play::set_team_words(teams);
    }

    /// `DIY_AdvanceLeagueProgressAfterMatch` of `image` after the match of rows `home` and
    /// `away`: the image after.
    #[must_use]
    pub fn advance(
        &mut self,
        image: &[u8; IMAGE_LEN],
        home: usize,
        away: usize,
    ) -> Box<[u8; IMAGE_LEN]> {
        ffi::play::advance(image, home, away)
    }

    /// `DIY_PlayOrSimulateLeagueFixture` of `setup`, its match simulated to the result given:
    /// the competition and the tournament's state after.
    #[must_use]
    pub fn play_result(
        &mut self,
        setup: &ResultSetup,
    ) -> (Box<[u8; IMAGE_LEN]>, Box<[u8; STATE_LEN]>) {
        ffi::play::play_result(setup)
    }

    /// `DIY_UpdateLeagueQualifiers` of `image`, the tournament's state `state`, the teams
    /// `teams`: the image after.
    #[must_use]
    pub fn update_qualifiers(
        &mut self,
        image: &[u8; IMAGE_LEN],
        state: &[u8; STATE_LEN],
        teams: &Teams,
    ) -> Box<[u8; IMAGE_LEN]> {
        ffi::play::update_qualifiers(image, state, teams)
    }

    /// `DIY_UpdatePromotionRelegationScratchCounts` of `image`, the teams `teams` (each its
    /// own global number): what it counts.
    #[must_use]
    pub fn season_moves(&mut self, image: &[u8; IMAGE_LEN], teams: &Teams) -> MovesCounted {
        ffi::play::season_moves(image, teams)
    }
}
