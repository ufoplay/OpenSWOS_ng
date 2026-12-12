//! `openswos_core::career::state`'s teams against upstream's src/career_teams.c: random selected
//! teams, transfer market's teams and a current team (their numbers mostly a few, so they repeat),
//! the career club's record and number, the current team's number, the selected and the market's
//! teams counted mostly all and now and then fewer; a team's number one of theirs or any, an
//! automatic advance or not: the team the cache holds (`findTeamInCache`, through
//! `CareerTeams_FindInCache`) and the transfer market's (`findTeamInTmdBuffer`) alike; the teams
//! set and read back as themselves.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::state::{CareerState, Contests, HeldTeam, Markets, SeasonTotals, Teams};
use openswos_core::sim::{CAREER_RECORD_LEN, RECORD_LEN};
use openswos_oracle::Oracle;
use proptest::prelude::*;

/// The teams' numbers drawn: a few, so they repeat.
const NUMBERS: [u16; 6] = [0x0101, 0x0102, 0x0203, 0x0A00, 0xFF01, 0x0000];

/// A team's number: one of a few, or any.
fn number() -> impl Strategy<Value = u16> {
    prop_oneof![5 => prop::sample::select(NUMBERS.to_vec()), 1 => any::<u16>()]
}

/// A record whose number is drawn.
fn record() -> impl Strategy<Value = [u8; RECORD_LEN]> {
    (prop::collection::vec(any::<u8>(), RECORD_LEN), number()).prop_map(|(bytes, number)| {
        let mut record: [u8; RECORD_LEN] = bytes.try_into().expect("a record");
        record[..2].copy_from_slice(&number.to_be_bytes());
        record
    })
}

/// A club's buffer whose number is drawn.
fn buffer() -> impl Strategy<Value = Box<[u8; CAREER_RECORD_LEN]>> {
    (
        prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
        number(),
    )
        .prop_map(|(bytes, number)| {
            let mut buffer: [u8; CAREER_RECORD_LEN] = bytes.try_into().expect("a buffer");
            buffer[..2].copy_from_slice(&number.to_be_bytes());
            Box::new(buffer)
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_teams_held_are_upstream_s(
        (selected, tmd) in (prop::collection::vec(record(), 0..12), prop::collection::vec(record(), 0..8)),
        (current, club) in (buffer(), buffer()),
        (current_number, club_number, fewer) in (number(), number(), (0..3usize, 0..3usize)),
        (number, auto_advance) in (number(), any::<bool>()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let counted = |teams: usize, fewer: usize| u16::try_from(teams.saturating_sub(fewer)).expect("few");
        let scalars = CareerScalars {
            current_team_number: current_number,
            sel_team_number: club_number,
            num_selected_teams_inner: counted(selected.len(), fewer.0),
            tmd_team_count: counted(tmd.len(), fewer.1),
            current_match_players: (0..32).collect(),
            ..CareerScalars::default()
        };
        let state = CareerState {
            scalars,
            club,
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams { selected: selected.into(), tmd: tmd.into(), current, file: None, ..Teams::default() },
            contests: Contests::default(), seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &state).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let code = |team: HeldTeam| match team {
            HeldTeam::Current => 0,
            HeldTeam::Club => 1,
            HeldTeam::Selected(at) => 2 + at,
            HeldTeam::Tmd(at) => 1000 + at,
            HeldTeam::File(at) => 2000 + at,
        };
        prop_assert_eq!(
            oracle.career_cached_team(number, auto_advance),
            state.cached_team(number, auto_advance).map(code),
            "the cache's"
        );
        let tmd = match state.held_team(number, auto_advance) {
            Some(HeldTeam::Tmd(at)) => Some(at),
            Some(HeldTeam::Current | HeldTeam::Club | HeldTeam::Selected(_) | HeldTeam::File(_)) | None => {
                let counted = usize::from(state.scalars.tmd_team_count);
                state.teams.tmd.iter().take(counted).position(|record| u16::from_be_bytes([record[0], record[1]]) == number)
            }
        };
        prop_assert_eq!(oracle.career_tmd_team(number), tmd, "the transfer market's");
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?.teams, state.teams);
    }
}
