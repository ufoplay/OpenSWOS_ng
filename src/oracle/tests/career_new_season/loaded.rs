//! `openswos_core::career::new_season::loaded::after_load` against upstream's src/career_init.c
//! `RebuildPointersAfterLoad` (its competitions' pointers none first, as a fresh load finds
//! them): the new seasons' careers as saved, their competitions in play the season's start's and
//! upstream's pointers; England's divisions played through, their qualifiers none (the save
//! holds none) then again; the competition, the tournament's state and the career after alike.

use openswos_core::career::new_season::loaded::{Loaded, NoLoadComponents, after_load};
use openswos_core::career::season_end::Quaternary;
use openswos_core::competition::running::IMAGE_LEN;
use openswos_core::competition::slot::SlotBuffer;
use openswos_core::competition::tournament::STATE_LEN;
use openswos_core::competition::tournament::TournamentState;
use openswos_core::world::CompetitionRef;
use openswos_oracle::league::CompiledRecord;
use season_harness::{competitions, prepare_division};

use super::*;

/// England's divisions whose leagues the qualifiers' cases play through.
const DIVISIONS: u8 = 4;

/// The qualifiers' entries a league's image holds (`qualifiedTeamsByDivision`).
const QUALIFIED: usize = 16;

/// The competitions' addresses upstream's pointers would hold for `loaded` (current, secondary,
/// tertiary, quaternary, the play-offs'; 0 for none).
fn addresses_of(oracle: &mut Oracle, loaded: &Loaded) -> [usize; 5] {
    let Loaded { in_play, cups } = *loaded;
    let mut record = |record: Option<CompiledRecord>| {
        record.map_or(0, |record| {
            oracle
                .competition_addresses(Some(record), 0)
                .0
                .expect("a compiled record")
        })
    };
    let current = record(
        in_play
            .country
            .league
            .then_some(CompiledRecord::CountryLeague(ENGLAND)),
    );
    let [secondary, tertiary] = [0, 1].map(|slot| {
        cups[slot].then_some(CompiledRecord::CountryCup {
            country: ENGLAND,
            slot,
        })
    });
    let (secondary, tertiary) = (record(secondary), record(tertiary));
    let playoff = record(in_play.country.playoff.map(|playoff| {
        CompiledRecord::Bound(
            WORLD
                .header(CompetitionRef::Playoff(playoff))
                .comp_id
                .byte(),
        )
    }));
    let mut copy = |contest: Option<usize>| {
        contest.map_or(0, |contest| oracle.competition_addresses(None, contest).1)
    };
    let current = if current == 0 {
        copy(in_play.primary)
    } else {
        current
    };
    [
        current,
        secondary,
        tertiary,
        copy(in_play.quaternary.map(|quaternary| match quaternary {
            Quaternary::Contest(contest) => contest,
            Quaternary::Built => panic!("no world's built contest here"),
        })),
        playoff,
    ]
}

/// A competition and a tournament's state none under way, as a load finds them.
fn none_under_way() -> (RunningCompetition, TournamentState) {
    (
        RunningCompetition::from_image(&[0; IMAGE_LEN]),
        TournamentState::from_image(&[0; STATE_LEN]),
    )
}

#[test]
fn a_loaded_career_s_slots_are_upstream_s() {
    let mut oracle = Oracle::lock();
    let (records, (_, counted), _) = oracle.national_jobs();
    let national: Vec<NationalTeam> = records
        .into_iter()
        .take(usize::from(counted))
        .map(|(team, nationality, club_file, skill)| NationalTeam {
            team,
            nationality,
            club_file,
            skill,
        })
        .collect();
    let numbering = squad_names::WORLD.team_numbering().clone();
    for index in 0..CASES {
        let club = club_of(index);
        let [file, ordinal] = club.to_be_bytes();
        let base = numbering.base(TeamFileNumber(file));
        let up = u16::from(ORDINAL_OFFSET) + u16::try_from(CLUBS).expect("few");
        let scratch = scratch_of(index, (base + u16::from(ordinal), base + up));
        let setting = Setting {
            files: files_of(&WORLD, TeamFileNumber(ENGLAND)),
            index,
            club,
            contests: contests_of(&mut oracle, index),
            adjust: no_adjust,
        };
        reset_primary(&mut oracle);
        let (outcome, played) = play_prepared(
            &mut oracle,
            &setting,
            |ours| prepare(ours, index),
            |ours| {
                let begun =
                    on_ours(ours, &national, &scratch).map_err(|error| error.to_string())?;
                (ours.competition, ours.tournament) = none_under_way();
                let loaded = after_load(
                    &mut ours.state,
                    (&mut ours.competition, &mut ours.tournament),
                    (&WORLD, ENGLAND),
                    &*ours.play,
                    &mut NoLoadComponents,
                    None,
                )
                .map_err(|error| error.to_string())?;
                Ok::<_, String>((begun, loaded))
            },
        );
        let id = format!("case {index}");
        let (begun, loaded) = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        assert_eq!(
            (loaded.in_play, loaded.cups),
            (begun.in_play, begun.cups),
            "{id}: the competitions in play the season's start's"
        );
        oracle
            .career_new_season(&scratch)
            .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
        let (advanced, pointers) = oracle
            .rebuild_after_load()
            .unwrap_or_else(|code| panic!("{id}: upstream's rebuild halts with {code:#06x}"));
        assert_eq!(
            addresses_of(&mut oracle, &loaded),
            pointers,
            "{id}: the competitions' pointers"
        );
        compare(&mut oracle, &id, played, advanced);
    }
}

/// The career of England's division `division` played through prepared on ours: its league's
/// slot its qualifiers none, as a save holds it; the other slots none.
fn prepare_played(ours: &mut Ours<'_, '_>, index: usize, division: u8) {
    prepare(ours, index);
    let (league, _) = competitions(&WORLD, TeamFileNumber(ENGLAND));
    ours.state.scalars.current_division_index = u16::from(division);
    prepare_division(ours, (league, ENGLAND, division));
    ours.state
        .restore_selected()
        .expect("the league's selection");
    let primary = CareerSlot::Primary.buffer(&ours.state).expect("the slot");
    let mut view = primary.competition();
    for entry in 0..QUALIFIED {
        view.set_qualified_team_by_division(entry, 0);
    }
    let mut image = *primary.image();
    image[..IMAGE_LEN].copy_from_slice(view.image());
    CareerSlot::Primary.store(&mut ours.state, &SlotBuffer::from_image(&image));
}

#[test]
fn a_loaded_league_s_qualifiers_are_upstream_s() {
    let mut oracle = Oracle::lock();
    for division in 0..DIVISIONS {
        let index = usize::from(division);
        let (league, _) = competitions(&WORLD, TeamFileNumber(ENGLAND));
        let teams: u8 = WORLD
            .league(match league {
                CompetitionRef::League(league) => league,
                CompetitionRef::Cup(_)
                | CompetitionRef::Tournament(_)
                | CompetitionRef::Playoff(_) => {
                    panic!("a league")
                }
            })
            .record
            .divisions
            .iter()
            .take(index)
            .map(|division| division.teams.byte())
            .sum();
        let club = u16::from_be_bytes([ENGLAND, ORDINAL_OFFSET + teams]);
        let setting = Setting {
            files: files_of(&WORLD, TeamFileNumber(ENGLAND)),
            index,
            club,
            contests: contests_of(&mut oracle, 0),
            adjust: no_adjust,
        };
        let (outcome, played) = play_prepared(
            &mut oracle,
            &setting,
            |ours| prepare_played(ours, index, division),
            |ours| {
                (ours.competition, ours.tournament) = none_under_way();
                after_load(
                    &mut ours.state,
                    (&mut ours.competition, &mut ours.tournament),
                    (&WORLD, ENGLAND),
                    &*ours.play,
                    &mut NoLoadComponents,
                    None,
                )
            },
        );
        let id = format!("division {division}");
        let loaded = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        let primary = CareerSlot::Primary
            .buffer(&played.state)
            .expect("the slot")
            .competition();
        // The play-offs' places, the promotion's (`competitionFinished`) and the relegation's
        // (`numRounds`): none of the top division's.
        let places = usize::from(primary.competition_finished().cast_unsigned())
            + usize::from(primary.num_rounds().cast_unsigned());
        assert_eq!(places == 0, division == 0, "{id}: its play-offs' places");
        assert!(
            (0..places).all(|entry| primary.qualified_team_by_division(entry) != 0),
            "{id}: the qualifiers again"
        );
        let (advanced, pointers) = oracle
            .rebuild_after_load()
            .unwrap_or_else(|code| panic!("{id}: upstream's rebuild halts with {code:#06x}"));
        assert_eq!(
            addresses_of(&mut oracle, &loaded),
            pointers,
            "{id}: the competitions' pointers"
        );
        compare(&mut oracle, &id, played, advanced);
    }
}
