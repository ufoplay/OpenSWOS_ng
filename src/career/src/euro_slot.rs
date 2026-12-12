//! The European cups' slot taking a contest mid-season (docs/PLAN.md M8 #6g2b2; upstream
//! src/uefa_coef.c `slot3` and `UefaQual_Daily`'s writes; src/conti_season.c `into_slot3`, but
//! its season record's line): a world's component's contest (the career club's next qualifying
//! tie) or a career contest's copy (the league phase its ties reached), set into the slot as the
//! season's start sets one.

use openswos_competitions_json_resource::CompetitionType;
use openswos_rng::Rng;
use openswos_world_rules_resource::TieContest;
use thiserror::Error;

use super::calendar::{CalendarError, retire};
use super::new_season::{
    NewSeasonError, Placing, european_contests, select_built, select_european,
};
use super::retired_rows::HeldNames;
use super::season_end::Quaternary;
use super::season_start::retire_earlier;
use super::slots::CareerSlot;
use super::state::CareerState;
use super::team_file::TeamFiles;
use super::uefa_qualifying::TieStep;
use openswos_competition::cup::CupRecord;
use openswos_competition::running::RunningCompetition;
use openswos_competition::slot_cup::BuiltCup;
use openswos_competition::tournament::{TournamentRecord, TournamentState};
use openswos_competition::uefa_access::CUPS;
use openswos_world::{CupRef, TournamentRef};

/// A team's bytes in a contest's list (`{file, ordinal}`).
const TEAM_BYTES: usize = 2;

/// A contest a world's component builds for the European cups' slot, none of the world's
/// (upstream's records `UefaQual_SeasonTie`, `UefaQual_RestoreTie`, `Conti_SeasonTie` and
/// `Conti_RestoreTie` give).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuiltContest {
    /// A knockout (a qualifying tie, a continental cup's tie).
    Cup(BuiltCup),
    /// A tournament written over a world's (a continental cup's main round, a group stage:
    /// upstream src/conti_season.c `make_main`'s `s_groups`).
    Tournament {
        /// Its record.
        record: TournamentRecord,
        /// The tournament it is written over: its header's country and team list.
        template: TournamentRef,
        /// Its name.
        name: String,
        /// Its short name.
        short: String,
        /// Whether its suspensions are the continental track's.
        continental: bool,
        /// Its header's country when its own, not the template's (a world's contest of groups:
        /// upstream src/world_playoff.c `groups_record`'s `teamNumber`): the adjective before
        /// its name, the file a list it does not state is drawn from.
        country: Option<u8>,
    },
    /// A knockout written over a world's cup (a continental cup's knockout main round:
    /// `make_main`'s `s_knockout`).
    Knockout {
        /// Its record.
        record: CupRecord,
        /// The cup it is written over: its header's country and team list.
        template: CupRef,
        /// Its name.
        name: String,
        /// Its short name.
        short: String,
        /// Its clubs (`{file, ordinal}` words, the file high), each tie's host first: its
        /// record's `teams` first.
        teams: Vec<u16>,
        /// Whether its suspensions are the continental track's.
        continental: bool,
    },
}

impl BuiltContest {
    /// Its name (its record's first: upstream `comp_name_table`'s).
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Cup(built) => {
                let [name, _] = &built.cup.names;
                name
            }
            Self::Tournament { name, .. } | Self::Knockout { name, .. } => name,
        }
    }

    /// Its record's competition id and type word (upstream's built records' `compId`, `type`).
    #[must_use]
    pub(crate) fn record_id(&self) -> (u8, CompetitionType) {
        match self {
            Self::Cup(built) => (built.cup.comp_id, CompetitionType::Cup),
            Self::Tournament { record, .. } => (record.comp_id, CompetitionType::Tournament),
            Self::Knockout { record, .. } => (record.comp_id, CompetitionType::Cup),
        }
    }

    /// Its record's names, long and short (upstream's built records' `name[0]`, `name[1]`),
    /// which the slot taking it holds.
    #[must_use]
    pub(crate) fn held_names(&self) -> HeldNames {
        match self {
            Self::Cup(built) => {
                let [long, short] = &built.cup.names;
                HeldNames::of_pair(long, short)
            }
            Self::Tournament { name, short, .. } | Self::Knockout { name, short, .. } => {
                HeldNames::of_pair(name, short)
            }
        }
    }
}

/// What the European cups' slot takes mid-season.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EuroContest<'a> {
    /// A career contest's copy (a European cup's).
    Copy(usize),
    /// A contest a world's component built.
    Built(&'a BuiltContest),
}

/// Why a contest cannot be set into the European cups' slot as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EuroSlotError {
    /// The slot's retired entries.
    #[error(transparent)]
    Calendar(#[from] CalendarError),
    /// The contest set into the slot.
    #[error(transparent)]
    Slot(#[from] NewSeasonError),
    /// A European cup's copy's list shorter than the clubs written into it.
    #[error("contest {0}'s list holds fewer clubs than its league phase's")]
    List(usize),
}

/// `contest` into the European cups' slot mid-season (`slot3`): the slot's entries so far
/// retired, the contest set into the slot with its index `index` when the career club is among
/// its clubs (as the season's start sets one: `select_built`, `select_european`), the slots
/// marked updated. The contest the slot plays now, none when the club is not among its clubs
/// (the slot as it was).
///
/// Faithful to the original: `slot3` keeps the calendar's position (`_teamSelectionKeyCacheIndex`,
/// `_teamSelectionKeyCacheOffset`) about the selection, which never moves it (only the day's
/// advance does): nothing to keep here.
///
/// # Errors
///
/// [`EuroSlotError`]'s: the state is left part changed, as upstream's halts leave it.
pub fn into_euro_slot<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    placing: &mut Placing<'_, '_, '_, F, S>,
    (contest, index): (EuroContest<'_>, u16),
    rng: &mut Rng,
) -> Result<Option<Quaternary>, EuroSlotError> {
    match contest {
        EuroContest::Copy(_) => retire(state, CareerSlot::EuroCups.index())?,
        EuroContest::Built(built) => {
            let names = built.held_names();
            retire_earlier(state, CareerSlot::EuroCups, built.record_id(), &names)
                .map_err(NewSeasonError::from)?;
        }
    }
    let selected = match contest {
        EuroContest::Copy(copy) => select_european(state, playing, placing, (copy, index), rng)?
            .then_some(Quaternary::Contest(copy)),
        EuroContest::Built(built) => {
            select_built(state, playing, placing, (built, index), rng)?.then_some(Quaternary::Built)
        }
    };
    state.scalars.competition_slot_updated_flag = 1;
    Ok(selected)
}

/// The names of the contest the European cups' slot holds forgotten, but a contest's of
/// competition id `kept`.
///
/// Faithful to the original: each of the three cups' ties has its own record, and all three are
/// cleared before the next tie or the league phase is set into the slot (`UefaQual_Daily`'s
/// `clear_tie`): the slot's rows of another cup's tie are retired without names.
fn ties_cleared(state: &mut CareerState, kept: Option<u8>) -> Result<(), EuroSlotError> {
    let slot = CareerSlot::EuroCups;
    let held = slot.buffer(state).map_err(NewSeasonError::from)?;
    if Some(held.competition().comp_id()) != kept {
        state.world.session.slot_names[usize::from(slot.index())] = None;
    }
    Ok(())
}

/// The career club's day of a qualifying tie decided, `step` (`UefaQual_Daily`'s writes): its
/// next tie, of the world's tie contests `contests`, into the European cups' slot; or, its ties
/// over, each cup's final list into its copy's list (its first clubs, the rest as they were) and
/// the league phase it reached into the slot (out of Europe, the slot keeps its last tie). The
/// contest the slot plays now, when it changed.
///
/// # Errors
///
/// [`EuroSlotError`]'s: the state is left part changed, as upstream's halts leave it.
pub(crate) fn write_tie_step<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    placing: &mut Placing<'_, '_, '_, F, S>,
    (contests, step): (&[TieContest; CUPS], &TieStep),
    rng: &mut Rng,
) -> Result<Option<Quaternary>, EuroSlotError> {
    match step {
        TieStep::Next(tie) => {
            let built = BuiltContest::Cup(tie.record(contests));
            let (comp_id, _) = built.record_id();
            ties_cleared(state, Some(comp_id))?;
            into_euro_slot(
                state,
                playing,
                placing,
                (EuroContest::Built(&built), tie.slot_index()),
                rng,
            )
        }
        TieStep::Done { lists, destination } => {
            let copies = european_contests(placing.world)?;
            for (&contest, list) in copies.iter().zip(lists) {
                let written = state
                    .contests
                    .team_lists
                    .get_mut(contest)
                    .and_then(|written| written.get_mut(..list.len() * TEAM_BYTES))
                    .ok_or(EuroSlotError::List(contest))?;
                let (teams, _) = written.as_chunks_mut::<TEAM_BYTES>();
                for (team, &word) in teams.iter_mut().zip(list) {
                    *team = word.to_be_bytes();
                }
            }
            let Some(cup) = destination else {
                return Ok(None);
            };
            let copy = *copies
                .get(cup.index())
                .ok_or(EuroSlotError::Slot(NewSeasonError::Record))?;
            let index = u16::try_from(cup.index()).expect("three cups");
            ties_cleared(state, None)?;
            into_euro_slot(
                state,
                playing,
                placing,
                (EuroContest::Copy(copy), index),
                rng,
            )
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::match_stats::Game;
    use crate::play_offs::tests::{NoFiles, with_world};
    use crate::roster::tests::career;
    use crate::round_names::engine_names;
    use crate::season_start::StartPlay;
    use crate::season_start::tests::empty_slots;
    use crate::uefa_qualifying::SeasonTie;
    use openswos_competition::slot_cup::SlotCup;
    use openswos_competition::start::Pitch;
    use openswos_competition::uefa_access::{Cup, Round};
    use openswos_competitions_json_resource::SymbolId;
    use openswos_world::World;
    use openswos_world::fixture::package;
    use openswos_world_rules_resource::EuropeanEnd;

    /// A contest's list's bytes in the cases: room for three clubs.
    const LIST_LEN: usize = 6;

    /// A list's byte before a case writes it.
    const UNWRITTEN: u8 = 0xEE;

    /// `f` with the fixture world's placing.
    pub(crate) fn placed<T>(
        world: &World,
        f: impl FnOnce(&mut Placing<'_, '_, '_, NoFiles, fn(u8) -> Option<u8>>) -> T,
    ) -> T {
        with_world(world, |play_offs| {
            let mut play = StartPlay {
                play: &mut *play_offs.play,
                round_names: &engine_names,
            };
            let mut placing = Placing {
                world,
                pitch: Pitch::Seasonal,
                play: &mut play,
                game: Game::Career,
            };
            f(&mut placing)
        })
    }

    /// `step` written into `state` in `world`.
    fn written(
        world: &World,
        state: &mut CareerState,
        step: &TieStep,
    ) -> Result<Option<Quaternary>, EuroSlotError> {
        let contests = [0, 1, 2].map(|cup| TieContest {
            competition: u8::try_from(cup).expect("a cup"),
            names: [String::new(), String::new()],
        });
        placed(world, |placing| {
            write_tie_step(
                state,
                (
                    &mut RunningCompetition::default(),
                    &mut TournamentState::default(),
                ),
                placing,
                (&contests, step),
                &mut Rng::default(),
            )
        })
    }

    /// The fixture world, its European cups' contests the European Cup's, the friendly's, the
    /// European Cup's again.
    fn european_world() -> World {
        let mut package = package();
        let season = package.rules.season.as_mut().expect("the season");
        season.end.european = Some(EuropeanEnd {
            cups: ["_euroCup", "_friendly", "_euroCup"]
                .map(|id| SymbolId(id.to_owned()))
                .to_vec(),
            seeds: Vec::new(),
        });
        World::from_package(&package).expect("a valid world")
    }

    /// The world of [`european_world`]'s career with its European cups' copies' lists
    /// unwritten: the world, the career, the copies.
    fn with_lists() -> (World, CareerState, Vec<usize>) {
        let world = european_world();
        let copies = european_contests(&world).expect("the cups' copies");
        assert_eq!(copies.len(), CUPS, "the world's three cups");
        let mut state = career();
        let last = copies.iter().max().copied().unwrap_or_default();
        state.contests.team_lists = vec![vec![UNWRITTEN; LIST_LEN]; last + 1].into();
        (world, state, copies)
    }

    #[test]
    fn the_ties_over_each_cup_s_list_takes_its_first_clubs() {
        let (world, mut state, copies) = with_lists();
        let before = state.clone();
        let step = TieStep::Done {
            lists: [vec![0x0801, 0x0A02], vec![0x1203], Vec::new()],
            destination: None,
        };
        assert_eq!(
            written(&world, &mut state, &step),
            Ok(None),
            "out of Europe"
        );
        let mut expected = before;
        let lists = &mut expected.contests.team_lists;
        lists[copies[0]][..4].copy_from_slice(&[0x08, 0x01, 0x0A, 0x02]);
        lists[copies[1]][..2].copy_from_slice(&[0x12, 0x03]);
        assert_eq!(
            copies[2], copies[0],
            "the third cup's copy the first's, its list kept"
        );
        assert_eq!(state, expected, "the rest as it was, the slot too");
    }

    #[test]
    fn a_copy_s_list_shorter_than_its_clubs_is_refused() {
        let (world, mut state, copies) = with_lists();
        let step = TieStep::Done {
            lists: [Vec::new(), vec![1, 2, 3, 4], Vec::new()],
            destination: Some(Cup::Champions),
        };
        assert_eq!(
            written(&world, &mut state, &step),
            Err(EuroSlotError::List(copies[1]))
        );
    }

    #[test]
    fn a_next_tie_s_names_are_its_cup_s_earlier_tie_s_rows_another_s_rows_have_none() {
        /// The slot's row's date key.
        const KEY: u8 = 0x31;
        /// A calendar entry's bytes in the case.
        const STRIDE: u8 = 22;
        let world = World::from_package(&package()).expect("a valid world");
        let slot = usize::from(CareerSlot::EuroCups.index());
        for (held, kept) in [(0, Some(&b"Q0"[..])), (1, None)] {
            let mut state = empty_slots();
            let mut competition = RunningCompetition::default();
            competition.set_kind(CompetitionType::Cup);
            competition.set_comp_id(held);
            let mut buffer = CareerSlot::EuroCups.buffer(&state).expect("the slot");
            buffer.store(&competition, &TournamentState::default());
            CareerSlot::EuroCups.store(&mut state, &buffer);
            state.world.session.slot_names[slot] = Some(HeldNames::of_pair("HELD", "H."));
            let scalars = &mut state.scalars;
            scalars.team_selection_key_cache[..4].copy_from_slice(&[
                CareerSlot::EuroCups.index(),
                KEY,
                STRIDE,
                0,
            ]);
            scalars.team_selection_key_cache_count = 1;
            scalars.team_selection_key_cache_index = 0;
            let contests = [0, 1, 2].map(|cup: u8| TieContest {
                competition: cup,
                names: [format!("QUAL. {cup}"), format!("Q{cup}")],
            });
            let tie = SeasonTie {
                club: 0x0101,
                round: Round::ClQ2,
                opponent: 0x0102,
            };
            placed(&world, |placing| {
                write_tie_step(
                    &mut state,
                    (
                        &mut RunningCompetition::default(),
                        &mut TournamentState::default(),
                    ),
                    placing,
                    (&contests, &TieStep::Next(tie)),
                    &mut Rng::default(),
                )
            })
            .expect("written");
            let rows = state.world.retired_rows.rows();
            assert_eq!(rows.first().map(|row| row.short.as_slice()), kept);
        }
    }

    #[test]
    fn a_tie_without_the_club_leaves_the_slot_and_keeps_the_position() {
        let world = World::from_package(&package()).expect("a valid world");
        let mut state = empty_slots();
        let club = state.scalars.sel_team_number;
        let scalars = &mut state.scalars;
        scalars.team_selection_key_cache_count = 0;
        scalars.team_selection_key_cache_index = 3;
        scalars.team_selection_key_cache_offset = 7;
        scalars.competition_slot_updated_flag = 0;
        let before = state.clone();
        let tie = BuiltContest::Cup(BuiltCup {
            cup: SlotCup {
                comp_id: 239,
                team_number: -1,
                weeks: [0x31, 0x33],
                round_rules: vec![0x94],
                names: ["QUAL. CL".to_owned(), "QUAL. CL".to_owned()],
                teams: vec![club.wrapping_add(1), club.wrapping_add(2)],
                continental: false,
            },
            substitutes: 0x35,
            away_goals: false,
        });
        let selected = placed(&world, |placing| {
            into_euro_slot(
                &mut state,
                (
                    &mut RunningCompetition::default(),
                    &mut TournamentState::default(),
                ),
                placing,
                (EuroContest::Built(&tie), 4),
                &mut Rng::default(),
            )
        });
        assert_eq!(selected, Ok(None));
        let mut expected = before;
        expected.scalars.competition_slot_updated_flag = 1;
        assert_eq!(state, expected, "only the slots marked updated");
    }
}
