//! The Copa Libertadores' entrants at a season's end and its slot (docs/PLAN.md M7 #8i1;
//! upstream src/career_copa.c `Career_PrepareCopaLibertadoresQualificationState`,
//! `Career_ProcessCompetitionForCopaLibertadoresQualification`,
//! `Career_CopaLibertadoresQualifiedTeamCount`, `Career_CopaLibertadoresExpectedTeamCount`,
//! `Career_UpdateCopaLibertadoresCompetitionSlot`): each of the cup's countries, once, its
//! league's champion and runner-up into the cup's career copy's list and the transfer market's
//! pool; the copy advanced from its record at the season's end. A world plays it when its rules
//! name it (`rules/season.json`'s `end.copa`: upstream's `copa_in_world`, the world's countries
//! South America's, and `Conti_ReplacesCopa`, its other confederations' cups not in its place):
//! the caller's [`CopaWorld`].

use openswos_rng::Rng;

use super::country::{Advancing, SeasonEndError, load_own};
use super::menus::edit_slot;
use crate::career::auto_advance::{Running, Show};
use crate::career::european_entries::{Entrants, append_to_pool};
use crate::career::from_record::{CareerLoads, FromRecord, RecordPlay, RecordStart};
use crate::career::match_stats::Game;
use crate::career::selection::Spec;
use crate::career::state::CareerState;
use crate::career::team_file::TeamFiles;
use crate::competition::running::{RunningCompetition, TeamBytes};
use crate::competition::start::Pitch;
use crate::competition::tournament::{TournamentState, WorldTournament};
use crate::world::{CompetitionRef, Source, World};

/// A team's number's bytes in a list.
const TEAM_BYTES: usize = 2;

/// The primary grid's places a country sends: its champion, its runner-up.
const SENT: usize = 2;

/// The Copa as a world plays it: the career contest its copy is played in (none when the world
/// plays none), its countries (upstream's `s_copaEligibleMaster`), its entrants' count when all
/// are in (`Career_CopaLibertadoresExpectedTeamCount`'s 20).
#[derive(Debug, Clone, Copy)]
pub struct CopaWorld<'a> {
    /// Its copy's career contest.
    pub contest: Option<usize>,
    /// Its countries.
    pub countries: &'a [u8],
    /// Its entrants' count when all are in.
    pub expected: u16,
}

/// The Copa's qualification under way (`s_copaEligibleWork`, `s_copaTeamListWritePtr`,
/// `s_copaQualifiedTeamCount`): its countries not yet in, its list's next place, its entrants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopaQualification {
    /// The countries not yet in.
    pending: Vec<u8>,
    /// The list's next place, none when the world plays it not.
    next: Option<usize>,
    /// The teams qualified.
    count: u16,
}

impl CopaQualification {
    /// The qualification prepared (`Career_PrepareCopaLibertadoresQualificationState`): every
    /// country pending, none in, the list's first place next (when the world plays it).
    #[must_use]
    pub fn prepare(copa: &CopaWorld<'_>) -> Self {
        Self {
            pending: copa.countries.to_vec(),
            next: copa.contest.map(|_| 0),
            count: 0,
        }
    }

    /// Country `country`'s entrants (`Career_ProcessCompetitionForCopaLibertadoresQualification`):
    /// a pending country, once, its primary grid's champion and runner-up each into the copy's
    /// list and the pool (`appendTeamToCopaList`); none of a world not playing it.
    ///
    /// # Errors
    ///
    /// The pool's halts; a list past its bytes (upstream writes past it).
    pub fn process(
        &mut self,
        state: &mut CareerState,
        (copa, entrants): (&CopaWorld<'_>, &Entrants),
        country: u8,
    ) -> Result<(), SeasonEndError> {
        let Some(at) = self.pending.iter().position(|&pending| pending == country) else {
            return Ok(());
        };
        self.pending.remove(at);
        let (Some(contest), Some(_)) = (copa.contest, self.next) else {
            return Ok(());
        };
        for record in entrants.records.iter().take(SENT) {
            let next = self.next.ok_or(SeasonEndError::Past)?;
            let [file, ordinal, ..] = *record;
            let list = state
                .contests
                .team_lists
                .get_mut(contest)
                .ok_or(SeasonEndError::Past)?;
            list.get_mut(next..next + TEAM_BYTES)
                .ok_or(SeasonEndError::Past)?
                .copy_from_slice(&[file, ordinal]);
            self.next = Some(next + TEAM_BYTES);
            self.count = self.count.wrapping_add(1);
            append_to_pool(state, record)?;
        }
        Ok(())
    }

    /// The teams qualified (`Career_CopaLibertadoresQualifiedTeamCount`).
    #[must_use]
    pub fn qualified(&self) -> u16 {
        self.count
    }
}

/// The Copa's entrants' count when all are in (`Career_CopaLibertadoresExpectedTeamCount`):
/// none of a world not playing it.
#[must_use]
pub fn expected_entrants(copa: &CopaWorld<'_>) -> u16 {
    if copa.contest.is_some() {
        copa.expected
    } else {
        0
    }
}

/// The Copa's slot at the season's end (`Career_UpdateCopaLibertadoresCompetitionSlot`): none
/// of a world not playing it; the career's own (`own`, `_quaternaryCompetitionPtr` its copy)
/// from the European cups' slot, its slot's menu ([`edit_slot`]), the selection parked; else its
/// copy advanced from its record as a tournament, its teams and seeds its copy's list.
///
/// # Errors
///
/// [`SeasonEndError`]'s: the state is left part changed, as upstream's halts leave it.
pub fn update_copa<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    (world, copa, pitch, own): (&World, &CopaWorld<'_>, Pitch, bool),
    (play, results): (&mut RecordPlay<'_, F, S>, &mut R),
    (running, game): (Running, Game),
    show: Show<'_>,
    rng: &mut Rng,
) -> Result<(), SeasonEndError> {
    let Some(contest) = copa.contest else {
        return Ok(());
    };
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
    if own {
        load_own(state, &mut advancing, |state| {
            &state.scalars.euro_cups_competition_context
        })?;
        edit_slot(state, &mut advancing)?;
        state.park_selected();
        return Ok(());
    }
    let competition = world
        .career()
        .get(contest)
        .and_then(|contest| contest.competition)
        .ok_or(SeasonEndError::Record)?;
    let CompetitionRef::Tournament(record) = competition else {
        return Err(SeasonEndError::Record);
    };
    let list: Vec<u16> = state
        .contests
        .team_lists
        .get(contest)
        .map_or(&[][..], Vec::as_slice)
        .as_chunks::<TEAM_BYTES>()
        .0
        .iter()
        .map(|&pair| u16::from_be_bytes(pair))
        .collect();
    let seeds: Vec<TeamBytes> = list.iter().map(|team| team.to_be_bytes()).collect();
    let teams = world
        .tournament(record)
        .record
        .rounds
        .first()
        .map_or(0, |round| round.team_count.byte().cast_signed());
    let listed: Vec<u16> = list
        .iter()
        .copied()
        .take(usize::try_from(teams).unwrap_or_default())
        .collect();
    let resolved = WorldTournament::resolve(world, competition, Source::CareerCopy)
        .map_err(|_| SeasonEndError::Record)?
        .with_seeds(&seeds);
    let start = resolved.start(pitch);
    let header = world.header(competition);
    let spec = if header.team_list_offset.byte() == 0 {
        Spec::Tournament {
            file: header.team_number.byte(),
            teams: i16::from(teams),
        }
    } else {
        Spec::Listed(&listed)
    };
    advancing.advance(
        state,
        &FromRecord {
            start: RecordStart::Tournament(&start),
            spec,
            comp_id: header.comp_id.byte(),
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::european_entries::GRIDS;
    use crate::career::roster::tests::career;
    use crate::sim::RECORD_LEN;

    /// The Copa's countries in the tests.
    const COUNTRIES: [u8; 2] = [43, 46];

    /// The Copa's copy's career contest in the tests.
    const CONTEST: usize = 1;

    /// A world playing the Copa, or none.
    fn copa(plays: bool) -> CopaWorld<'static> {
        CopaWorld {
            contest: plays.then_some(CONTEST),
            countries: &COUNTRIES,
            expected: 4,
        }
    }

    /// Entrants of `country`'s champion and runner-up.
    fn entrants(country: u8) -> Entrants {
        let mut records = vec![[0; RECORD_LEN]; GRIDS];
        records[0][..2].copy_from_slice(&[country, 1]);
        records[1][..2].copy_from_slice(&[country, 2]);
        Entrants {
            records,
            primary: [0; 9],
            secondary: [0; 3],
            tertiary: 0,
            holders: [0; 3],
        }
    }

    /// The tests' career: the copy's list of four pairs, an empty pool.
    fn state() -> CareerState {
        let mut state = career();
        state.contests.team_lists = vec![Vec::new(), vec![0; 4 * TEAM_BYTES]];
        state.scalars.tmd_team_count = 0;
        state.teams.tmd = Vec::new();
        state
    }

    #[test]
    fn each_country_sends_its_champion_and_runner_up_once() {
        let copa = copa(true);
        let mut state = state();
        let mut qualification = CopaQualification::prepare(&copa);
        for country in [46, 8, 46, 43] {
            qualification
                .process(&mut state, (&copa, &entrants(country)), country)
                .expect("processed");
        }
        assert_eq!(qualification.qualified(), 4);
        assert_eq!(
            state.contests.team_lists[CONTEST],
            [46, 1, 46, 2, 43, 1, 43, 2]
        );
        assert_eq!(state.scalars.tmd_team_count, 4);
        assert_eq!(expected_entrants(&copa), 4);
    }

    #[test]
    fn a_world_not_playing_it_sends_none() {
        let copa = copa(false);
        let mut state = state();
        let mut qualification = CopaQualification::prepare(&copa);
        qualification
            .process(&mut state, (&copa, &entrants(43)), 43)
            .expect("processed");
        assert_eq!(qualification.qualified(), 0);
        assert_eq!(state.scalars.tmd_team_count, 0);
        assert_eq!(expected_entrants(&copa), 0);
    }

    #[test]
    fn a_list_past_its_bytes_is_refused() {
        let copa = copa(true);
        let mut state = state();
        state.contests.team_lists[CONTEST] = vec![0; TEAM_BYTES];
        let mut qualification = CopaQualification::prepare(&copa);
        assert_eq!(
            qualification.process(&mut state, (&copa, &entrants(43)), 43),
            Err(SeasonEndError::Past)
        );
    }
}
