//! The career club's continental games into the European cups' slot (docs/PLAN.md M8 #6h4b;
//! upstream src/conti_season.c `make_main`'s templates, `keep_leaving_line`, `into_slot3`): a
//! contest made ([`ContiContest`]) as the slot takes it, its main rounds' records written over
//! the world's templates ([`MainRecords`]); the season's record's line of the contest leaving
//! the slot kept with the club's result in it, then the contest set into the slot.

use super::contests::{ContiContest, MainTemplates};
use super::daily::NextGame;
use crate::career::euro_slot::{BuiltContest, EuroContest, EuroSlotError, into_euro_slot};
use crate::career::new_season::Placing;
use crate::career::season_end::Quaternary;
use crate::career::season_extra::{SeasonExtras, c_name};
use crate::career::state::CareerState;
use crate::career::team_file::TeamFiles;
use crate::competition::cup::{CupRecord, RecordError as CupRecordError};
use crate::competition::running::RunningCompetition;
use crate::competition::tournament::{
    RecordError as TournamentRecordError, SeedRoom, TournamentRecord, TournamentState,
};
use crate::world::{ContinentalTemplates, World};
use openswos_rng::Rng;
use thiserror::Error;

/// Why a world's main rounds' templates do not read as records.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TemplateError {
    /// The group stage's tournament's.
    #[error(transparent)]
    Groups(#[from] TournamentRecordError),
    /// The knockout's cup's.
    #[error(transparent)]
    Knockout(#[from] CupRecordError),
}

/// The records a world's main rounds' contests are written over, as `make_main` copies them
/// (`*t = _euroCup`, `*k = _cupWinnersCup`): the template tournament's with its seeds, the
/// template cup's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MainRecords {
    /// A group stage's.
    pub groups: TournamentRecord,
    /// A knockout main round's.
    pub knockout: CupRecord,
}

impl MainRecords {
    /// `world`'s ([`World::continental_templates`]), none for a world of no continental cups.
    ///
    /// # Errors
    ///
    /// [`TemplateError`] for a template whose record holds more than its type's.
    pub fn of(world: &World) -> Result<Option<Self>, TemplateError> {
        let Some(templates) = world.continental_templates() else {
            return Ok(None);
        };
        let tournament = world.tournament(templates.groups);
        let seeds: Vec<[u8; 2]> = tournament
            .seeds
            .iter()
            .map(|seed| seed.to_bytes())
            .collect();
        let groups =
            TournamentRecord::from_tournament(&tournament.record, &seeds, SeedRoom::Tournament)?;
        let knockout = CupRecord::from_cup(&world.cup(templates.knockout).record)?;
        Ok(Some(Self { groups, knockout }))
    }

    /// The templates as the contests' making reads them.
    #[must_use]
    pub const fn templates(&self) -> MainTemplates<'_> {
        MainTemplates {
            groups: &self.groups,
            knockout: &self.knockout,
        }
    }
}

impl ContiContest {
    /// The contest as the European cups' slot takes it, its main round's record written over
    /// the world's `templates` and named by its cup's long name (`comp_name_table`'s first, its
    /// short one kept); its suspensions the continental track's (upstream
    /// `continental_record`'s `COMPID_contiTie`, `COMPID_contiMain`).
    #[must_use]
    pub fn built(self, templates: ContinentalTemplates) -> BuiltContest {
        match self {
            Self::Tie(tie) => BuiltContest::Cup(tie),
            Self::Groups {
                record,
                names: [name, short],
            } => BuiltContest::Tournament {
                record,
                template: templates.groups,
                name,
                short,
                continental: true,
                country: None,
            },
            Self::Knockout {
                record,
                names: [name, short],
                teams,
            } => BuiltContest::Knockout {
                record,
                template: templates.knockout,
                name,
                short,
                teams,
                continental: true,
            },
        }
    }
}

/// The season's record's line of the contest leaving the European cups' slot kept
/// (`keep_leaving_line`) as the contest named `incoming` takes it: the season shown's row's
/// third name (the slot's contest's) frozen in its extra lines with the club's result there
/// `code` ([`SeasonExtras::freeze`]); not for no season's row, no contest leaving, one of
/// `incoming`'s name or no result. Whether it was kept.
pub fn keep_leaving_line(
    state: &CareerState,
    extras: &mut SeasonExtras,
    (incoming, code): (&str, i8),
) -> bool {
    let Ok(row) = state.current_season() else {
        return false;
    };
    let out = c_name(&row.cup_3.0);
    if out.is_empty() || out == c_name(incoming.as_bytes()) || code == 0 {
        return false;
    }
    let season = usize::from(state.scalars.current_season_showing);
    extras.freeze(season, out, code)
}

/// The career club's next game `next` into the European cups' slot mid-season (`into_slot3`),
/// its main round written over the world's `templates` ([`ContiContest::built`]): the leaving
/// contest's line kept ([`keep_leaving_line`]), then the slot's entries so far retired and the
/// game set into the slot when the club is among its clubs ([`into_euro_slot`]). The contest
/// the slot plays now, none when the club is not among its clubs.
///
/// # Errors
///
/// [`EuroSlotError`]'s: the state is left part changed, as upstream's halts leave it.
pub fn into_slot3<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    placing: &mut Placing<'_, '_, '_, F, S>,
    (extras, (next, templates)): (&mut SeasonExtras, (NextGame, ContinentalTemplates)),
    rng: &mut Rng,
) -> Result<Option<Quaternary>, EuroSlotError> {
    let NextGame {
        contest,
        index,
        leaving,
    } = next;
    let built = contest.built(templates);
    keep_leaving_line(state, extras, (built.name(), leaving));
    into_euro_slot(
        state,
        playing,
        placing,
        (EuroContest::Built(&built), index),
        rng,
    )
}

#[cfg(test)]
mod tests {
    use openswos_career_save_resource::SeasonInformation;
    use openswos_competitions_json_resource::SymbolId;
    use openswos_save_json_resource::SaveString;

    use super::*;
    use crate::career::conti_season::{MAIN_INDEX, TIE_INDEX};
    use crate::career::euro_slot::tests::placed;
    use crate::career::params::SEASONS;
    use crate::career::season_start::tests::empty_slots;
    use crate::competition::conti::tests::cups;
    use crate::competition::slot_cup::{BuiltCup, SlotCup};
    use crate::fixture::package;
    use crate::world::CompetitionRef;

    /// The fixture world with the fixture's continental cups.
    fn world() -> World {
        let mut package = package();
        package.rules.continental_cups = Some(cups());
        World::from_package(&package).expect("a valid world")
    }

    /// The world's templates.
    fn templates(world: &World) -> ContinentalTemplates {
        world.continental_templates().expect("its templates")
    }

    /// A tie of the career club's rivals `teams`, named `name`.
    fn tie(name: &str, teams: Vec<u16>) -> BuiltCup {
        BuiltCup {
            cup: SlotCup {
                comp_id: 242,
                team_number: -1,
                weeks: [0x31, 0x33],
                round_rules: vec![0x94],
                names: [name.to_owned(), "SHORT".to_owned()],
                teams,
                continental: true,
            },
            substitutes: 0x35,
            away_goals: false,
        }
    }

    /// The fixture's career of a career's most seasons' rows, its season's row's third name
    /// `leaving`.
    fn leaving(name: &[u8]) -> CareerState {
        let mut state = empty_slots();
        state.seasons = vec![SeasonInformation::default(); usize::from(SEASONS.1)];
        state.current_season_mut().expect("a season").cup_3 = SaveString(name.to_vec());
        state
    }

    #[test]
    fn the_main_records_are_the_world_s_templates() {
        assert_eq!(
            MainRecords::of(&World::from_package(&package()).expect("a valid world")),
            Ok(None),
            "no continental cups"
        );
        let world = world();
        let records = MainRecords::of(&world).expect("read").expect("some");
        let euro_cup = world
            .competition(&SymbolId("_euroCup".to_owned()))
            .expect("the European Cup");
        let CompetitionRef::Tournament(euro_cup) = euro_cup else {
            panic!("a tournament");
        };
        let tournament = world.tournament(euro_cup);
        let seeds: Vec<[u8; 2]> = tournament
            .seeds
            .iter()
            .map(|seed| seed.to_bytes())
            .collect();
        assert_eq!(
            records.groups,
            TournamentRecord::from_tournament(&tournament.record, &seeds, SeedRoom::Tournament)
                .expect("a record")
        );
        assert_eq!(
            records.knockout,
            CupRecord::from_cup(&world.cup(templates(&world).knockout).record).expect("a record")
        );
        let templates = records.templates();
        assert!(std::ptr::eq(templates.groups, &records.groups));
        assert!(std::ptr::eq(templates.knockout, &records.knockout));
    }

    #[test]
    fn a_contest_is_built_over_the_world_s_templates_by_its_long_name() {
        let world = world();
        let templates = templates(&world);
        let records = MainRecords::of(&world).expect("read").expect("some");
        let names = ["LONG".to_owned(), "SHORT".to_owned()];
        let built = ContiContest::Tie(tie("TIE", vec![1, 2])).built(templates);
        assert_eq!(built, BuiltContest::Cup(tie("TIE", vec![1, 2])));
        assert_eq!(built.name(), "TIE");
        let groups = ContiContest::Groups {
            record: records.groups.clone(),
            names: names.clone(),
        };
        assert_eq!(
            groups.built(templates),
            BuiltContest::Tournament {
                record: records.groups,
                template: templates.groups,
                name: "LONG".to_owned(),
                short: "SHORT".to_owned(),
                continental: true,
                country: None,
            }
        );
        let knockout = ContiContest::Knockout {
            record: records.knockout.clone(),
            names,
            teams: vec![3, 4],
        }
        .built(templates);
        assert_eq!(knockout.name(), "LONG");
        assert_eq!(
            knockout,
            BuiltContest::Knockout {
                record: records.knockout,
                template: templates.knockout,
                name: "LONG".to_owned(),
                short: "SHORT".to_owned(),
                teams: vec![3, 4],
                continental: true,
            }
        );
    }

    #[test]
    fn the_leaving_contest_s_line_is_kept_with_the_club_s_result() {
        let state = leaving(b"CAF CL\0");
        let season = usize::from(state.scalars.current_season_showing);
        let mut extras = SeasonExtras::default();
        assert!(
            !keep_leaving_line(&state, &mut extras, ("CAF CL", -111)),
            "the same contest"
        );
        assert!(
            !keep_leaving_line(&state, &mut extras, ("CAF CC", 0)),
            "no result"
        );
        assert!(
            !keep_leaving_line(&leaving(b""), &mut extras, ("CAF CC", -111)),
            "none leaving"
        );
        assert!(!keep_leaving_line(
            &leaving(b"\0CAF CL"),
            &mut extras,
            ("CAF CC", 1)
        ));
        assert_eq!(extras, SeasonExtras::default());
        assert!(keep_leaving_line(&state, &mut extras, ("CAF CC", -111)));
        let line = extras.get(season, 0).expect("a line");
        assert_eq!(
            (&line.name[..], line.code, line.frozen),
            (&b"CAF CL"[..], -111, true)
        );
        let mut past = state;
        past.scalars.current_season_showing = u16::MAX;
        let mut none = SeasonExtras::default();
        assert!(
            !keep_leaving_line(&past, &mut none, ("CAF CC", -111)),
            "no season's row"
        );
    }

    #[test]
    fn a_game_without_the_club_keeps_the_leaving_line_and_leaves_the_slot() {
        let world = world();
        let templates = templates(&world);
        let mut state = leaving(b"CAF CL");
        let club = state.scalars.sel_team_number;
        state.scalars.competition_slot_updated_flag = 0;
        let records = MainRecords::of(&world).expect("read").expect("some");
        let rivals = vec![club.wrapping_add(1), club.wrapping_add(2)];
        let games = [
            (ContiContest::Tie(tie("CAF CC", rivals.clone())), TIE_INDEX),
            (
                ContiContest::Groups {
                    record: records.groups.clone(),
                    names: ["CAF CC".to_owned(), "CC".to_owned()],
                },
                MAIN_INDEX,
            ),
            (
                ContiContest::Knockout {
                    record: records.knockout.clone(),
                    names: ["CAF CC".to_owned(), "CC".to_owned()],
                    teams: rivals,
                },
                MAIN_INDEX,
            ),
        ];
        for (contest, index) in games {
            let mut ours = state.clone();
            let mut extras = SeasonExtras::default();
            let next = NextGame {
                contest,
                index,
                leaving: -112,
            };
            let selected = placed(&world, |placing| {
                into_slot3(
                    &mut ours,
                    (
                        &mut RunningCompetition::default(),
                        &mut TournamentState::default(),
                    ),
                    placing,
                    (&mut extras, (next, templates)),
                    &mut Rng::default(),
                )
            });
            assert_eq!(selected, Ok(None), "{index}");
            let mut expected = state.clone();
            expected.scalars.competition_slot_updated_flag = 1;
            assert_eq!(ours, expected, "{index}: only the slots marked updated");
            let season = usize::from(state.scalars.current_season_showing);
            assert_eq!(extras.count(season), 1, "{index}: the leaving line kept");
        }
    }
}
