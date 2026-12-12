//! The career club's play-off over the career (docs/PLAN.md M8 #6l9; upstream
//! src/world_playoff.c's globals and `simulate_early`, `read_table`; src/world_cups.c
//! `WorldCups_Plays`, `WorldCups_PlayLeagueCupEarly`; src/league_playoffs.c `season_of`): what
//! a contest's build reads of the career ([`ContestCareer`]): the career club, the world's
//! seasons, its leagues' rules and their knockouts' season, another division's season simulated
//! now as the season end will (an international advance, the selected teams parked), the league
//! cup played now when the club does not play it; and the contest's names it sets, kept in the
//! session.

use openswos_common::TeamFileNumber;
use openswos_rng::Rng;
use openswos_world_rules_resource::ContestNames;
use thiserror::Error;

use super::auto_advance::Running;
use super::calendar::{CalendarError, week_now};
use super::contest_slot::{GroupsSlotError, groups_template, write_contest, write_groups};
use super::from_record::{CareerLoads, FromRecordError, Held, advance_from_record};
use super::match_stats::Game;
use super::new_season::Placing;
use super::play_offs::{PlayOffsError, PlayOffsWorld, advance_division};
use super::round_names::round_names;
use super::season_end::with_cup_record;
use super::season_start::StartPlay;
use super::slot_cups::SlotCupError;
use super::state::{CareerState, CareerStateError};
use super::team_file::TeamFiles;
use super::world_calendar::slot3_changed;
use crate::competition::cup::{RecordError, slot_header};
use crate::competition::league::PlayError;
use crate::competition::league_playoffs::PlayoffRules;
use crate::competition::league_playoffs::season_end::SeasonEndState;
use crate::competition::national_cups::{
    CareerClub, CountryClubs, CupSeason, CupSlot, CupsError, NationalCup, enter, league_cup_winner,
    plays,
};
use crate::competition::rules_library::{KnockoutSeason, Knockouts, Levels, RulesError};
use crate::competition::running::RunningCompetition;
use crate::competition::slot_cup::SlotTie;
use crate::competition::slot_cups::PlayOffsHolder;
use crate::competition::tournament::TournamentState;
use crate::competition::world_playoff::{
    ContestCareer, EarlySeasons, LeagueEnd, LeagueEnded, LevelNames, PlayOff, PlayedHost,
    PlayoffState, RecordFacts, TableRow, career_season, final_table,
};
use crate::world::{CupRef, World};

/// Why the career could not answer a contest's build as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ContestError {
    /// The rules library's refusal.
    #[error(transparent)]
    Rules(#[from] RulesError),
    /// A table's place or team.
    #[error(transparent)]
    Play(#[from] PlayError),
    /// Another division's season simulated.
    #[error(transparent)]
    Season(#[from] PlayOffsError),
    /// The league cup played now.
    #[error(transparent)]
    Cup(#[from] FromRecordError),
    /// The league cup's clubs.
    #[error(transparent)]
    Cups(#[from] CupsError),
    /// The selected teams put back.
    #[error(transparent)]
    State(#[from] CareerStateError),
    /// The league cup's record does not resolve.
    #[error("the league cup's record does not resolve")]
    Record,
}

/// Why the career club's play-off could not be built or written as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PlayOffDayError {
    /// The build's.
    #[error(transparent)]
    Contest(#[from] ContestError),
    /// The world's header play-off's record.
    #[error(transparent)]
    Header(#[from] RecordError),
    /// The contest written into slot 4.
    #[error(transparent)]
    Slot4(#[from] SlotCupError),
    /// A contest of groups written into the European cups' slot.
    #[error(transparent)]
    Groups(#[from] GroupsSlotError),
    /// The calendar's entry now.
    #[error(transparent)]
    Calendar(#[from] CalendarError),
}

impl From<RulesError> for PlayOffDayError {
    fn from(error: RulesError) -> Self {
        Self::Contest(ContestError::Rules(error))
    }
}

/// Whether the career's slot 4 holds another contest (`_diyCompetitionPtr`), no world's cup's
/// decided tie giving way (`CupD_InSlot4`, `SuperCup_InSlot4`, `Ic2026_InSlot4` not 1).
fn slot4_taken(state: &CareerState) -> bool {
    let parts = &state.world;
    let holder = parts.session.holders.play_offs;
    holder != PlayOffsHolder::Empty && parts.slot_cups.slot_tie(holder) != Some(SlotTie::Decided)
}

/// No contest's names (upstream's statics before a build sets them).
pub(crate) fn no_names() -> ContestNames {
    ContestNames {
        name: String::new(),
        short: String::new(),
    }
}

/// The career club's team file's country in `world` (`World_FileCountry(_careerTeam.team.countryNumber)`).
fn club_country(world: &World, state: &CareerState) -> TeamFileNumber {
    world
        .team_numbering()
        .file_country(TeamFileNumber(state.club[0]))
}

/// `run` with the career's view of the world's cup `cup` (`entrants`' reads: its country's
/// groups, this season's table, the career club).
fn with_cup_season<T>(
    world: &World,
    state: &CareerState,
    cup: &NationalCup,
    run: impl FnOnce(CountryClubs<'_>, &CupSeason<'_>, CareerClub) -> T,
) -> T {
    let numbering = world.team_numbering();
    let table: Vec<i8> = state
        .scalars
        .diy_league_season_state_table
        .iter()
        .map(|offset| offset.cast_signed())
        .collect();
    let scalars = &state.scalars;
    run(
        CountryClubs {
            groups: world.league_groups(cup.country),
            cup_clubs: world.cup_clubs(cup.country),
        },
        &CupSeason {
            base: numbering.base(cup.country),
            table: &table,
            numbering,
        },
        CareerClub {
            word: scalars.sel_team_number,
            division: scalars.current_division_index,
            game: scalars.game_type,
        },
    )
}

/// Whether the career club plays the world's cup `index` this season (`WorldCups_Plays`): it is
/// among its clubs, read in `world` over the career's state.
///
/// # Errors
///
/// [`CupsError`] for a cup's clubs past its data.
pub(crate) fn plays_world_cup(
    world: &World,
    state: &CareerState,
    index: usize,
) -> Result<bool, CupsError> {
    let cups = world.national_cups();
    let Some(cup) = cups.get(index) else {
        return Ok(false);
    };
    with_cup_season(world, state, cup, |clubs, season, career| {
        plays((cups, &state.world.cups), index, clubs, season, career)
    })
}

/// The world's cup of record `record`, its clubs this season written into its record
/// (`WorldCups_Entrants`, upstream's `cup_of` the record): read in `world` over the career's
/// state, kept with the career's cups ([`enter`]); none of a record no world's cup's.
///
/// # Errors
///
/// [`CupsError`] for a cup's clubs past its data.
pub(crate) fn enter_world_cup<'w>(
    world: &'w World,
    state: &mut CareerState,
    record: CupRef,
) -> Result<Option<(&'w NationalCup, Vec<u16>)>, CupsError> {
    let cups = world.national_cups();
    let Some((index, cup)) = cups.iter().enumerate().find(|(_, cup)| cup.cup == record) else {
        return Ok(None);
    };
    let mut kept = std::mem::take(&mut state.world.cups);
    let entered = with_cup_season(world, state, cup, |clubs, season, career| {
        enter((cups, &mut kept), index, clubs, season, career)
    });
    state.world.cups = kept;
    Ok(Some((cup, entered?)))
}

/// The career as a contest's build reads it: the career, the competition in play another
/// division's season or the league cup is simulated in, the play-offs' world (the world, the
/// career's league, the pitch, the records' play), the results with how the teams are held and
/// the game, the generators; the world's contests' default names.
pub struct CareerContest<'c, 'w, 'p, F, S, R> {
    /// The career, its contest out of it while one is built.
    state: &'c mut CareerState,
    /// The competition in play.
    playing: (&'c mut RunningCompetition, &'c mut TournamentState),
    /// The play-offs' world.
    world: &'c mut PlayOffsWorld<'w, 'p, F, S>,
    /// The results, how the teams are held, the game.
    results: (&'c mut R, Running, Game),
    /// The generators.
    rng: &'c mut Rng,
    /// The world's contests' default names, none for a world of no contests.
    defaults: ContestNames,
}

impl<'c, 'w, 'p, F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>
    CareerContest<'c, 'w, 'p, F, S, R>
{
    /// The career `state` as a contest's build reads it, the competition in play `playing`,
    /// the play-offs' `world`, the `results`, the generators `rng`.
    pub fn new(
        state: &'c mut CareerState,
        playing: (&'c mut RunningCompetition, &'c mut TournamentState),
        world: &'c mut PlayOffsWorld<'w, 'p, F, S>,
        results: (&'c mut R, Running, Game),
        rng: &'c mut Rng,
    ) -> Self {
        let defaults = world
            .world
            .playoff_contests()
            .map_or_else(no_names, |contests| contests.default_names.clone());
        Self {
            state,
            playing,
            world,
            results,
            rng,
            defaults,
        }
    }

    /// The career.
    pub fn state(&mut self) -> &mut CareerState {
        self.state
    }

    /// The career club's play-off on the calendar's day of key `key` (`WorldPlayoff_Advance`):
    /// a contest's next part or a stage's knockout due built ([`PlayoffState::advance`], the
    /// stage's knockout kept unless one was due meanwhile), then written into slot 4 (`k_slot4`).
    /// Nothing in a world of no play-offs.
    ///
    /// # Errors
    ///
    /// [`PlayOffDayError`]'s; the state is left part changed, as upstream's halts leave it.
    pub fn day_played(&mut self, key: u8) -> Result<(), PlayOffDayError> {
        if self.world.world.playoff_contests().is_none() {
            return Ok(());
        }
        let taken = slot4_taken(self.state);
        let mut contest = std::mem::take(&mut self.state.world.play_off);
        let mut pending = self.state.world.split.stage_knockout.take();
        let laid = contest.advance(self, pending.as_mut(), taken, u16::from(key));
        let split = &mut self.state.world.split;
        split.stage_knockout = split.stage_knockout.take().or(pending);
        self.state.world.play_off = contest;
        if laid? {
            self.put_in_slot4()?;
        }
        Ok(())
    }

    /// The career's league's end, its competition the one in play (`WorldPlayoff_CareerLeagueEnded`
    /// beside the cups' `…_InSlot4`): the contest the club plays of its division's final table
    /// ([`PlayoffState::career_league_ended`]), written into slot 4 or the European cups' slot.
    /// Whether the play-offs' slot's own rebuild runs: no contest of the career club's, no
    /// world's cup's tie in the slot.
    ///
    /// # Errors
    ///
    /// [`PlayOffDayError`]'s; the state is left part changed, as upstream's halts leave it.
    pub fn league_ended(&mut self) -> Result<bool, PlayOffDayError> {
        let world = self.world.world;
        let holder = self.state.world.session.holders.play_offs;
        let cup_tie = self.state.world.slot_cups.slot_tie(holder).is_some();
        let Some(contests) = world.playoff_contests() else {
            return Ok(!cup_tie);
        };
        let ended = self.playing.0.clone();
        let held = Held::new(self.state, self.results.1.career, world.league_phases());
        let country = club_country(world, self.state);
        let header = slot_header(world)?;
        let end = LeagueEnd {
            competition: &ended,
            teams: &held,
            division: self.state.scalars.current_division_index,
            country: country.0,
            groups: world.league_groups(country),
            contests,
            slot_taken: slot4_taken(self.state),
            euro_slot_taken: self.state.world.session.quaternary.is_some(),
            key: week_now(&self.state.scalars)?,
            header_begin: header.begin_month.cast_unsigned(),
            cup_winner: league_cup_winner(world.national_cups(), &self.state.world.cups, country),
        };
        let mut names = self
            .state
            .world
            .session
            .level_names
            .take()
            .unwrap_or_else(|| LevelNames::of(contests));
        let mut contest = std::mem::take(&mut self.state.world.play_off);
        let outcome = contest.career_league_ended(self, &end, &mut names);
        self.state.world.play_off = contest;
        self.state.world.session.level_names = Some(names);
        match outcome? {
            LeagueEnded::None => Ok(!cup_tie),
            LeagueEnded::Kept => Ok(false),
            LeagueEnded::Slot4 => {
                self.put_in_slot4()?;
                Ok(false)
            }
            LeagueEnded::Groups => {
                self.put_in_groups()?;
                Ok(false)
            }
        }
    }

    /// The career's contest written into slot 4 (`put_in_slot4`): its record over the world's
    /// header play-off ([`PlayoffState::record`], the session's names), set into the slot
    /// ([`write_contest`]), the slot's holder another contest.
    fn put_in_slot4(&mut self) -> Result<(), PlayOffDayError> {
        let world = self.world.world;
        let Some(contests) = world.playoff_contests() else {
            return Ok(());
        };
        let header = slot_header(world)?;
        let country = club_country(world, self.state).0;
        let parts = &self.state.world;
        let contest = &parts.play_off;
        let play_off = PlayOff::of(
            contests,
            world.league_playoffs(TeamFileNumber(contest.country)),
            contest,
        )?;
        let level_names = parts
            .session
            .level_names
            .clone()
            .unwrap_or_else(|| LevelNames::of(contests));
        let knockout = parts
            .session
            .knockout_names
            .clone()
            .unwrap_or_else(no_names);
        let record = contest.record(
            &RecordFacts {
                header: &header,
                play_off: &play_off,
                contests,
                level_names: &level_names,
                country,
            },
            &knockout,
        );
        let (running, game) = (self.results.1, self.results.2);
        let round_names = round_names(world);
        let mut play = StartPlay {
            play: &mut *self.world.play,
            round_names: &round_names,
            friendly: self.world.friendly,
        };
        write_contest(
            self.state,
            (&mut *self.playing.0, &mut *self.playing.1),
            (world, self.world.pitch),
            (&mut play, running, game),
            (&record, &play_off),
            self.rng,
        )?;
        self.state.world.session.holders.play_offs = PlayOffsHolder::Other;
        Ok(())
    }

    /// The career's contest of groups written into the European cups' slot (`groups_playoff`'s
    /// slot write): its names its play-off's again, its record over the world's template
    /// ([`PlayoffState::groups_slot`]), set into the slot ([`write_groups`]), the slot's
    /// contest kept in the session when it changed.
    fn put_in_groups(&mut self) -> Result<(), PlayOffDayError> {
        let world = self.world.world;
        let Some(contests) = world.playoff_contests() else {
            return Ok(());
        };
        let (template, record) = groups_template(world)?;
        let parts = &mut self.state.world;
        let rules = world.league_playoffs(TeamFileNumber(parts.play_off.country));
        let mut knockout = parts
            .session
            .knockout_names
            .clone()
            .unwrap_or_else(no_names);
        let groups = parts.play_off.groups_slot(
            &record,
            (contests.groups_id, rules, &contests.default_names),
            &mut knockout,
        );
        parts.session.knockout_names = Some(knockout);
        let Some(groups) = groups? else {
            return Ok(());
        };
        let round_names = round_names(world);
        let mut play = StartPlay {
            play: &mut *self.world.play,
            round_names: &round_names,
            friendly: self.world.friendly,
        };
        let mut placing = Placing {
            world,
            pitch: self.world.pitch,
            play: &mut play,
            game: self.results.2,
        };
        let changed = write_groups(
            self.state,
            (&mut *self.playing.0, &mut *self.playing.1),
            &mut placing,
            (template, &groups),
            self.rng,
        )?;
        slot3_changed(self.state, changed);
        Ok(())
    }

    /// The league cup of the career club's country played now when it is not decided yet nor
    /// the club's to play (`WorldCups_PlayLeagueCupEarly`: as the season end will, an
    /// international advance, the selected teams parked).
    fn play_league_cup_early(&mut self, country: TeamFileNumber) -> Result<(), ContestError> {
        let world = self.world.world;
        let cups = world.national_cups();
        let Some(index) = cups
            .iter()
            .position(|cup| cup.country == country && cup.slot == CupSlot::League)
        else {
            return Ok(());
        };
        if league_cup_winner(cups, &self.state.world.cups, country) != 0
            || plays_world_cup(world, self.state, index)?
        {
            return Ok(());
        }
        let (results, running, game) = (&mut *self.results.0, self.results.1, self.results.2);
        let international = Running {
            international: true,
            ..running
        };
        let (competition, tournament) = (&mut *self.playing.0, &mut *self.playing.1);
        let (state, play, rng) = (&mut *self.state, &mut *self.world.play, &mut *self.rng);
        state.park_selected();
        let mut show = |_: &mut RunningCompetition, _| {};
        with_cup_record(
            world,
            state,
            (cups[index].cup, self.world.pitch),
            |state, record| {
                advance_from_record(
                    state,
                    (competition, tournament),
                    (record, play),
                    (results, international, game),
                    &mut show,
                    rng,
                )
            },
        )?
        .ok_or(ContestError::Record)??;
        state.restore_selected()?;
        Ok(())
    }
}

impl<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads> EarlySeasons
    for CareerContest<'_, '_, '_, F, S, R>
{
    type Error = ContestError;

    /// Upstream `simulate_early` (`read_table` before the selected teams are put back).
    fn season(&mut self, division: u8) -> Result<Vec<TableRow>, ContestError> {
        let (results, running, game) = (&mut *self.results.0, self.results.1, self.results.2);
        let (competition, tournament) = (&mut *self.playing.0, &mut *self.playing.1);
        let league = self.world.league;
        self.state.park_selected();
        let mut show = |_: &mut RunningCompetition, _| {};
        advance_division(
            self.state,
            (&mut *competition, &mut *tournament),
            (&mut *self.world, league, u16::from(division)),
            (results, running, game),
            &mut show,
            self.rng,
        )?;
        let held = Held::new(self.state, running.career, self.world.world.league_phases());
        let clubs = usize::from(competition.num_teams().cast_unsigned());
        let (rows, _) = final_table(competition, &held, clubs)?;
        self.state.restore_selected()?;
        Ok(rows)
    }

    /// Upstream `WorldCups_PlayLeagueCupEarly`, then `WorldCups_LeagueCupWinner`, of the career
    /// club's country.
    fn league_cup_winner(&mut self) -> Result<Option<u16>, ContestError> {
        let world = self.world.world;
        let country = club_country(world, self.state);
        self.play_league_cup_early(country)?;
        let winner = league_cup_winner(world.national_cups(), &self.state.world.cups, country);
        Ok((winner != 0).then_some(winner))
    }
}

impl<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads> ContestCareer
    for CareerContest<'_, '_, '_, F, S, R>
{
    fn club(&self) -> u16 {
        self.state.scalars.sel_team_number
    }

    fn seasons(&self) -> u8 {
        self.state.world.cups.seasons
    }

    fn rules(&self, country: u8) -> Option<&PlayoffRules> {
        self.world.world.league_playoffs(TeamFileNumber(country))
    }

    fn default_names(&self) -> &ContestNames {
        &self.defaults
    }

    /// Upstream `season_of`: the country's stage tables (not made), its first global number,
    /// its levels.
    fn with_season<T>(
        &mut self,
        country: u8,
        state: &PlayoffState,
        f: impl FnOnce(&Knockouts, &PlayoffRules, &mut KnockoutSeason<'_>) -> T,
    ) -> Option<T> {
        let world = self.world.world;
        let number = TeamFileNumber(country);
        let rules = world.league_playoffs(number)?;
        let levels = world.league_groups(number).map(|groups| Levels {
            first: groups.levels.iter().map(|level| level.first).collect(),
        });
        let base = world.team_numbering().base(number);
        let club = self.state.scalars.sel_team_number;
        let parts = &mut self.state.world;
        let mut host = PlayedHost {
            state,
            titles: &parts.stage_titles,
            seasons: parts.cups.seasons,
        };
        let SeasonEndState {
            knockouts,
            promedio,
            winners,
        } = &mut parts.season_end;
        let mut season = career_season(
            club,
            parts.split.stages.found_mut(country),
            (promedio, winners),
            &mut host,
            base,
            levels.as_ref(),
        );
        Some(f(knockouts, rules, &mut season))
    }

    fn set_names(&mut self, names: ContestNames) {
        self.state.world.session.knockout_names = Some(names);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::auto_advance::tests::HomeWins;
    use crate::career::play_offs::tests::NoFiles;
    use crate::career::play_offs::tests::with_world;
    use crate::career::roster::tests::career;
    use crate::fixture::{package, package_of_cups};
    use crate::sim::Squads;

    /// `run` over a career contest of `state` in `world`.
    fn with_contest<T>(
        world: &World,
        state: &mut CareerState,
        run: impl FnOnce(&mut CareerContest<'_, '_, '_, NoFiles, fn(u8) -> Option<u8>, HomeWins>) -> T,
    ) -> T {
        with_world(world, |play_offs| {
            let (mut competition, mut tournament) =
                (RunningCompetition::default(), TournamentState::default());
            let mut results = HomeWins(Squads {
                selected: Vec::new(),
                career: None,
            });
            let mut rng = Rng::default();
            let mut contest = CareerContest::new(
                state,
                (&mut competition, &mut tournament),
                play_offs,
                (&mut results, Running::default(), Game::Career),
                &mut rng,
            );
            run(&mut contest)
        })
    }

    #[test]
    fn a_world_of_no_play_offs_reads_no_rules_nor_season() {
        let world = World::from_package(&package()).expect("a valid world");
        let mut state = career();
        let before = state.clone();
        with_contest(&world, &mut state, |contest| {
            assert_eq!(contest.rules(8), None);
            assert_eq!(contest.default_names().name, "");
            assert_eq!(
                contest.with_season(8, &PlayoffState::default(), |_, _, _| ()),
                None
            );
            assert_eq!(contest.league_cup_winner(), Ok(None), "no league cup");
            contest.set_names(ContestNames {
                name: "PLAY-OFF".to_owned(),
                short: "P-O".to_owned(),
            });
        });
        assert_eq!(
            state
                .world
                .session
                .knockout_names
                .as_ref()
                .map(|names| names.short.as_str()),
            Some("P-O")
        );
        state.world.session.knockout_names = None;
        assert_eq!(state, before);
    }

    #[test]
    fn a_world_s_cup_s_record_lists_this_season_s_clubs() {
        let world = World::from_package(&package()).expect("a valid world");
        let mut state = career();
        let before = state.clone();
        assert_eq!(
            enter_world_cup(&world, &mut state, CupRef(0)),
            Ok(None),
            "no world's cup"
        );
        assert_eq!(state, before);
        let world = World::from_package(&package_of_cups()).expect("a valid world");
        let [cup] = world.national_cups() else {
            panic!("one cup");
        };
        let entered = enter_world_cup(&world, &mut state, cup.cup).expect("entered");
        assert_eq!(
            entered,
            Some((cup, cup.real.clone())),
            "the first season's: its real list"
        );
        assert_ne!(state.world.cups, before.world.cups, "its clubs kept");
    }

    #[test]
    fn a_world_of_no_play_offs_rebuilds_the_slot_but_for_a_cup_s_tie() {
        let world = World::from_package(&package()).expect("a valid world");
        let mut state = career();
        let before = state.clone();
        with_contest(&world, &mut state, |contest| {
            assert_eq!(contest.day_played(1), Ok(()));
            assert_eq!(contest.league_ended(), Ok(true), "an empty slot");
            let parts = &mut contest.state().world;
            parts.session.holders.play_offs = PlayOffsHolder::LevelCup;
            assert_eq!(
                contest.league_ended(),
                Ok(false),
                "the level cup's tie, decided"
            );
            contest.state().world.slot_cups.level_cup.built = true;
            assert_eq!(contest.league_ended(), Ok(false), "its tie, live");
            contest.state().world.session.holders.play_offs = PlayOffsHolder::Other;
            assert_eq!(contest.league_ended(), Ok(true), "another contest's");
        });
        state.world.session.holders.play_offs = PlayOffsHolder::Empty;
        state.world.slot_cups.level_cup.built = false;
        assert_eq!(state, before);
    }
}
