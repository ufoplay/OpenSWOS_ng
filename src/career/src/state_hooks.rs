//! A world's knockout components and league phases' host as a career plays them (docs/PLAN.md
//! M8 #6l3). The engine's hooks ([`CupHooks`], [`PhaseHost`]) know no career, while a world's
//! components act on the career's state as upstream's act on their globals: the career lends
//! its state at each of the engine's calls ([`StateHooks`], [`StateHost`]). Hooks of no state
//! are the engine's as they are (the blanket implementations).

use openswos_rng::Rng;

use super::calendar::split_days;
use super::cup_record::HeardMatch;
use super::state::CareerState;
use openswos_competition::cup::{CupHooks, DecidedTie, TieSide};
use openswos_competition::league::split::{SplitDays, SplitState};
use openswos_competition::league_phase::{CLUBS, Cards, CareerResult, PhaseError, PhaseHost};
use openswos_competition::running::RunningCompetition;
use openswos_competition::states::ContestHost;
use openswos_competition::table::{Score, TableTeams};
use openswos_competition::tournament::TournamentState;

/// `run` with the career's split leagues' state lent apart from `career`, put back after (the
/// engine's league calls take both, the state lent to a host).
pub(crate) fn with_split<T>(
    career: &mut CareerState,
    run: impl FnOnce(&mut SplitState, &mut CareerState) -> T,
) -> T {
    let mut split = std::mem::take(&mut career.world.split);
    let ran = run(&mut split, career);
    career.world.split = split;
    ran
}

/// A world's knockout components, each call told the career's state `career`
/// ([`CupHooks`]' calls).
pub trait CareerCupHooks {
    /// [`CupHooks::cup_made`].
    fn cup_made(
        &mut self,
        career: &mut CareerState,
        competition: &mut RunningCompetition,
        rng: &mut Rng,
    );
    /// [`CupHooks::level_winner`].
    fn level_winner(
        &mut self,
        career: &mut CareerState,
        competition: &RunningCompetition,
        sides: (u16, u16),
    ) -> Option<TieSide>;
    /// [`CupHooks::tie_decided`], the tournament under way's copy's id the second of
    /// `competition` (`_diyFileBufferCopy.header.field_2E`).
    fn tie_decided(
        &mut self,
        career: &mut CareerState,
        competition: (&RunningCompetition, u8),
        tie: DecidedTie,
    );
    /// [`CupHooks::round_arranged`].
    fn round_arranged(&mut self, career: &mut CareerState, competition: &mut RunningCompetition);
    /// [`CupHooks::round_sized`].
    fn round_sized(&mut self, career: &mut CareerState, competition: &mut RunningCompetition);
    /// [`CupHooks::cup_won`].
    fn cup_won(&mut self, career: &mut CareerState, competition: &RunningCompetition, winner: u16);
}

impl<H: CupHooks> CareerCupHooks for H {
    fn cup_made(
        &mut self,
        _: &mut CareerState,
        competition: &mut RunningCompetition,
        rng: &mut Rng,
    ) {
        CupHooks::cup_made(self, competition, rng);
    }

    fn level_winner(
        &mut self,
        _: &mut CareerState,
        competition: &RunningCompetition,
        sides: (u16, u16),
    ) -> Option<TieSide> {
        CupHooks::level_winner(self, competition, sides)
    }

    fn tie_decided(
        &mut self,
        _: &mut CareerState,
        (competition, _): (&RunningCompetition, u8),
        tie: DecidedTie,
    ) {
        CupHooks::tie_decided(self, competition, tie);
    }

    fn round_arranged(&mut self, _: &mut CareerState, competition: &mut RunningCompetition) {
        CupHooks::round_arranged(self, competition);
    }

    fn round_sized(&mut self, _: &mut CareerState, competition: &mut RunningCompetition) {
        CupHooks::round_sized(self, competition);
    }

    fn cup_won(&mut self, _: &mut CareerState, competition: &RunningCompetition, winner: u16) {
        CupHooks::cup_won(self, competition, winner);
    }
}

/// A world's knockout components lent the career's state for one of the engine's calls, the
/// tournament under way's copy's id.
pub(crate) struct StateHooks<'h> {
    /// The components.
    hooks: &'h mut dyn CareerCupHooks,
    /// The career's state.
    career: &'h mut CareerState,
    /// The tournament under way's copy's id (`_diyFileBufferCopy.header.field_2E`).
    copy_id: u8,
}

impl<'h> StateHooks<'h> {
    /// `hooks` lent `career`, the tournament under way's copy's id `copy_id`.
    pub(crate) fn new(
        hooks: &'h mut dyn CareerCupHooks,
        career: &'h mut CareerState,
        copy_id: u8,
    ) -> Self {
        Self {
            hooks,
            career,
            copy_id,
        }
    }
}

impl CupHooks for StateHooks<'_> {
    fn cup_made(&mut self, competition: &mut RunningCompetition, rng: &mut Rng) {
        self.hooks.cup_made(self.career, competition, rng);
    }

    fn level_winner(
        &mut self,
        competition: &RunningCompetition,
        sides: (u16, u16),
    ) -> Option<TieSide> {
        self.hooks.level_winner(self.career, competition, sides)
    }

    fn tie_decided(&mut self, competition: &RunningCompetition, tie: DecidedTie) {
        self.hooks
            .tie_decided(self.career, (competition, self.copy_id), tie);
    }

    fn round_arranged(&mut self, competition: &mut RunningCompetition) {
        self.hooks.round_arranged(self.career, competition);
    }

    fn round_sized(&mut self, competition: &mut RunningCompetition) {
        self.hooks.round_sized(self.career, competition);
    }

    fn cup_won(&mut self, competition: &RunningCompetition, winner: u16) {
        self.hooks.cup_won(self.career, competition, winner);
    }
}

/// The world around a league phase, each call told the career's state `career`
/// ([`PhaseHost`]'s calls).
pub trait CareerPhaseHost {
    /// [`PhaseHost::file_country`].
    fn file_country(&self, career: &CareerState, file: u8) -> u8;
    /// [`PhaseHost::season`].
    fn season(&self, career: &CareerState) -> u8;
    /// [`PhaseHost::pot_key`].
    fn pot_key(&mut self, career: &mut CareerState, competition: u8, team: u16, value: u32) -> u32;
    /// [`PhaseHost::stage_started`].
    fn stage_started(&mut self, career: &mut CareerState, competition: u8, teams: &[u16; CLUBS]);
    /// [`PhaseHost::played_cards`].
    fn played_cards(
        &mut self,
        career: &mut CareerState,
        home: u16,
        away: u16,
    ) -> Option<[Cards; 2]>;
    /// [`PhaseHost::result`].
    fn result(
        &mut self,
        career: &mut CareerState,
        competition: u8,
        teams: (u16, u16),
        score: Score,
    );
    /// [`PhaseHost::prized_club`].
    fn prized_club(&self, career: &CareerState) -> Option<u16>;
    /// [`PhaseHost::career_result`].
    fn career_result(&mut self, career: &mut CareerState, result: CareerResult<'_>);
    /// [`PhaseHost::phase_ended`]: its final table's team words, then their points.
    fn phase_ended(
        &mut self,
        career: &mut CareerState,
        competition: u8,
        table: (&[u16; CLUBS], &[u16; CLUBS]),
    );
    /// [`PhaseHost::knockout_drawn`].
    fn knockout_drawn(
        &mut self,
        career: &mut CareerState,
        competition: u8,
        stage: i16,
        teams: &[u16],
    );
    /// A match of contest `competition` played or simulated, the club's or not, before the
    /// club's records of it and the contest's progress (upstream `CupRecord_Match`: the cups'
    /// summary, [`crate::cup_record`]).
    fn match_heard(&mut self, career: &mut CareerState, competition: u8, heard: &HeardMatch);
    /// [`PhaseHost::state_contest`].
    fn state_contest<'s>(&'s mut self, career: &'s mut CareerState) -> Option<ContestHost<'s>>;
    /// [`PhaseHost::groups_ending`].
    ///
    /// # Errors
    ///
    /// [`PhaseError`] for a group's place the hook cannot read.
    fn groups_ending(
        &mut self,
        career: &mut CareerState,
        competition: &RunningCompetition,
        teams: &dyn TableTeams,
    ) -> Result<(), PhaseError>;
    /// [`PhaseHost::groups_ended`].
    fn groups_ended(
        &mut self,
        career: &mut CareerState,
        competition: u8,
        tournament: &mut TournamentState,
    );
}

impl<H: PhaseHost> CareerPhaseHost for H {
    fn file_country(&self, _: &CareerState, file: u8) -> u8 {
        PhaseHost::file_country(self, file)
    }

    fn season(&self, _: &CareerState) -> u8 {
        PhaseHost::season(self)
    }

    fn pot_key(&mut self, _: &mut CareerState, competition: u8, team: u16, value: u32) -> u32 {
        PhaseHost::pot_key(self, competition, team, value)
    }

    fn stage_started(&mut self, _: &mut CareerState, competition: u8, teams: &[u16; CLUBS]) {
        PhaseHost::stage_started(self, competition, teams);
    }

    fn played_cards(&mut self, _: &mut CareerState, home: u16, away: u16) -> Option<[Cards; 2]> {
        PhaseHost::played_cards(self, home, away)
    }

    fn result(&mut self, _: &mut CareerState, competition: u8, teams: (u16, u16), score: Score) {
        PhaseHost::result(self, competition, teams.0, teams.1, score);
    }

    fn prized_club(&self, _: &CareerState) -> Option<u16> {
        PhaseHost::prized_club(self)
    }

    fn career_result(&mut self, _: &mut CareerState, result: CareerResult<'_>) {
        PhaseHost::career_result(self, result);
    }

    fn phase_ended(
        &mut self,
        _: &mut CareerState,
        competition: u8,
        (order, points): (&[u16; CLUBS], &[u16; CLUBS]),
    ) {
        PhaseHost::phase_ended(self, competition, order, points);
    }

    fn knockout_drawn(&mut self, _: &mut CareerState, competition: u8, stage: i16, teams: &[u16]) {
        PhaseHost::knockout_drawn(self, competition, stage, teams);
    }

    /// A league phase's host of no career keeps no summary.
    fn match_heard(&mut self, _: &mut CareerState, _: u8, _: &HeardMatch) {}

    fn state_contest<'s>(&'s mut self, _: &'s mut CareerState) -> Option<ContestHost<'s>> {
        PhaseHost::state_contest(self)
    }

    fn groups_ending(
        &mut self,
        _: &mut CareerState,
        competition: &RunningCompetition,
        teams: &dyn TableTeams,
    ) -> Result<(), PhaseError> {
        PhaseHost::groups_ending(self, competition, teams)
    }

    fn groups_ended(
        &mut self,
        _: &mut CareerState,
        competition: u8,
        tournament: &mut TournamentState,
    ) {
        PhaseHost::groups_ended(self, competition, tournament);
    }
}

/// The world around a league phase lent the career's state for one of the engine's calls.
pub(crate) struct StateHost<'h> {
    /// The world around the phase.
    host: &'h mut dyn CareerPhaseHost,
    /// The career's state.
    career: &'h mut CareerState,
}

impl<'h> StateHost<'h> {
    /// `host` lent `career`.
    pub(crate) fn new(host: &'h mut dyn CareerPhaseHost, career: &'h mut CareerState) -> Self {
        Self { host, career }
    }
}

impl PhaseHost for StateHost<'_> {
    fn file_country(&self, file: u8) -> u8 {
        self.host.file_country(self.career, file)
    }

    fn season(&self) -> u8 {
        self.host.season(self.career)
    }

    fn pot_key(&mut self, competition: u8, team: u16, value: u32) -> u32 {
        self.host.pot_key(self.career, competition, team, value)
    }

    fn stage_started(&mut self, competition: u8, teams: &[u16; CLUBS]) {
        self.host.stage_started(self.career, competition, teams);
    }

    fn played_cards(&mut self, home: u16, away: u16) -> Option<[Cards; 2]> {
        self.host.played_cards(self.career, home, away)
    }

    fn result(&mut self, competition: u8, home: u16, away: u16, score: Score) {
        self.host
            .result(self.career, competition, (home, away), score);
    }

    fn prized_club(&self) -> Option<u16> {
        self.host.prized_club(self.career)
    }

    fn career_result(&mut self, result: CareerResult<'_>) {
        self.host.career_result(self.career, result);
    }

    fn phase_ended(&mut self, competition: u8, order: &[u16; CLUBS], points: &[u16; CLUBS]) {
        self.host
            .phase_ended(self.career, competition, (order, points));
    }

    fn knockout_drawn(&mut self, competition: u8, stage: i16, teams: &[u16]) {
        self.host
            .knockout_drawn(self.career, competition, stage, teams);
    }

    fn state_contest(&mut self) -> Option<ContestHost<'_>> {
        self.host.state_contest(self.career)
    }

    fn groups_ending(
        &mut self,
        competition: &RunningCompetition,
        teams: &dyn TableTeams,
    ) -> Result<(), PhaseError> {
        self.host.groups_ending(self.career, competition, teams)
    }

    fn groups_ended(&mut self, competition: u8, tournament: &mut TournamentState) {
        self.host.groups_ended(self.career, competition, tournament);
    }

    fn split_days(&mut self, days: &SplitDays) -> Result<(), PhaseError> {
        split_days(self.career, days).map_err(|_| PhaseError::SplitCalendar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_competition::cup::NoComponents;
    use openswos_competition::league_phase::NoPhaseHost;

    /// Hooks that count the career's state's seasons up at each call they hear.
    struct Counting;

    impl CareerCupHooks for Counting {
        fn cup_made(&mut self, career: &mut CareerState, _: &mut RunningCompetition, _: &mut Rng) {
            career.scalars.season_playing += 1;
        }

        fn level_winner(
            &mut self,
            career: &mut CareerState,
            _: &RunningCompetition,
            _: (u16, u16),
        ) -> Option<TieSide> {
            career.scalars.season_playing += 1;
            Some(TieSide::Second)
        }

        fn tie_decided(
            &mut self,
            career: &mut CareerState,
            _: (&RunningCompetition, u8),
            _: DecidedTie,
        ) {
            career.scalars.season_playing += 1;
        }

        fn round_arranged(&mut self, career: &mut CareerState, _: &mut RunningCompetition) {
            career.scalars.season_playing += 1;
        }

        fn round_sized(&mut self, career: &mut CareerState, _: &mut RunningCompetition) {
            career.scalars.season_playing += 1;
        }

        fn cup_won(&mut self, career: &mut CareerState, _: &RunningCompetition, _: u16) {
            career.scalars.season_playing += 1;
        }
    }

    #[test]
    fn the_engine_s_calls_reach_the_hooks_with_the_career_s_state() {
        let (mut career, mut competition, mut rng) = (
            CareerState::fresh(),
            RunningCompetition::default(),
            Rng::default(),
        );
        let mut counting = Counting;
        let mut hooks = StateHooks::new(&mut counting, &mut career, 0);
        CupHooks::cup_made(&mut hooks, &mut competition, &mut rng);
        let tie = DecidedTie {
            first: 1,
            second: 2,
            second_won: false,
        };
        CupHooks::tie_decided(&mut hooks, &competition, tie);
        CupHooks::round_arranged(&mut hooks, &mut competition);
        CupHooks::round_sized(&mut hooks, &mut competition);
        CupHooks::cup_won(&mut hooks, &competition, 2);
        let winner = CupHooks::level_winner(&mut hooks, &competition, (1, 2));
        assert_eq!(winner, Some(TieSide::Second));
        assert_eq!(career.scalars.season_playing, 6);
    }

    #[test]
    fn hooks_of_no_state_are_the_engine_s_as_they_are() {
        let (mut career, mut competition, mut rng) = (
            CareerState::fresh(),
            RunningCompetition::default(),
            Rng::default(),
        );
        competition.set_match_pairs_per_round(2);
        let before = (career.clone(), competition.clone());
        let mut none = NoComponents;
        let mut hooks = StateHooks::new(&mut none, &mut career, 0);
        CupHooks::cup_made(&mut hooks, &mut competition, &mut rng);
        CupHooks::round_arranged(&mut hooks, &mut competition);
        assert_eq!(
            CupHooks::level_winner(&mut hooks, &competition, (1, 2)),
            None
        );
        let mut no_host = NoPhaseHost;
        let mut host = StateHost::new(&mut no_host, &mut career);
        assert_eq!(PhaseHost::file_country(&host, 7), 7);
        assert_eq!(PhaseHost::season(&host), 0);
        assert_eq!(PhaseHost::pot_key(&mut host, 1, 2, 30), 30);
        assert_eq!(PhaseHost::prized_club(&host), None);
        assert!(PhaseHost::state_contest(&mut host).is_none());
        assert_eq!((career, competition), before);
        assert_eq!(rng, Rng::default());
    }

    #[test]
    fn a_split_s_days_are_written_into_the_career_s_calendar() {
        let mut career = CareerState::fresh();
        // One entry of slot 3, a header and a match, the club's number `[9, 9]`.
        career.scalars.team_selection_key_cache = vec![3, 0, 22, 0, 0, 0, 0, 0, 0, 0];
        career.scalars.team_selection_key_cache.resize(22, 0xEE);
        career.scalars.team_selection_key_cache_count = 1;
        career.club[..2].copy_from_slice(&[9, 9]);
        let mut no_host = NoPhaseHost;
        let days = SplitDays {
            slot: 3,
            before: 0,
            from: 0,
            days: vec![vec![[-1, -1]]],
        };
        let mut host = StateHost::new(&mut no_host, &mut career);
        assert_eq!(PhaseHost::split_days(&mut host, &days), Ok(()));
        assert_eq!(
            career.scalars.team_selection_key_cache[5..16],
            [1, 1, 0, 0, 0, 1, 0, 9, 9, 9, 9],
            "the club's match, its side the first"
        );
        // Its stride past upstream's buffer: the next entry's walk refused.
        career.scalars.team_selection_key_cache[2..4].copy_from_slice(&u16::MAX.to_le_bytes());
        career.scalars.team_selection_key_cache_count = 2;
        let mut host = StateHost::new(&mut no_host, &mut career);
        assert_eq!(
            PhaseHost::split_days(&mut host, &days),
            Err(PhaseError::SplitCalendar),
            "a walk past the calendar"
        );
    }
}
