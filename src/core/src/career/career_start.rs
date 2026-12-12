//! A career's club taken on (docs/PLAN.md M7 #9c1; upstream src/menus.c `InitCareerVariables`,
//! `InitUserTactics`; src/career_init.c `Career_InitializeSelectedTeamAndStartingBalance`,
//! `Career_ContinueToNextSeasonInitTeamAndFunds`; src/career_teams.c `GetTeamLeague`;
//! src/transfer_market.c `Career_BuildForeignMarketPoolFromSelectedTeam`): a game's variables
//! begun (the session's seeds, no club, the first season, the user tactics the 4-4-2's); a club
//! taken with its starting balance (its division by its file, its record the career's and the
//! first selected team's, its controls the manager's, its line-up its own); the next season's
//! club and funds (the old club's players into the career pool, the funds by a drawn share).

use thiserror::Error;

use openswos_career_save_resource::SaveTactics;
use openswos_common::{FixedName, Tactics};
use openswos_rng::Rng;
use openswos_tac_resource::{TACTICS_NAME_LEN, TeamTactics};

use super::european_entries::{EntrantsError, append_to_pool, in_pool, remove_from_pool};
use super::pool::{PoolError, add_pool_player};
use super::roster::WorldSquad;
use super::state::{CareerState, CareerStateError};
use super::team_file::{TeamFileError, TeamFiles, TeamReader, load_team_file_as_is, team_pointer};
use crate::sim::{MatchTeam, PLAYER_LEN, RECORD_LEN};

/// The user tactics' slots (`_teamTacticsUSERA` to `…F`), their names.
pub const USER_TACTICS: usize = 6;

/// See [`USER_TACTICS`].
const USER_NAMES: [&[u8]; USER_TACTICS] = [
    b"USER A", b"USER B", b"USER C", b"USER D", b"USER E", b"USER F",
];

/// The outfield players whose spots the 4-4-2 and the sweeper take of the 5-3-2 (the ninth and
/// the tenth: `positions[8..9]`).
const TAKEN_SPOTS: std::ops::Range<usize> = 8..10;

/// No team (`0xFFFF`): no club, no menus' team, no offer accepted, a new club.
const NONE: u16 = u16::MAX;

/// A game's first season's year (`_seasonPlaying` 96).
pub(crate) const FIRST_YEAR: u8 = 96;

/// A club's controls: the manager as its coach, as its player-coach (`teamControls` 2, 3).
const COACH: u8 = 2;

/// See [`COACH`].
const PLAYER_COACH: u8 = 3;

/// A team record's controls' offset, its line-up's (`playerNumbers[16]`), its players' first.
const CONTROLS_AT: usize = 4;

/// See [`CONTROLS_AT`].
const LINE_UP_AT: usize = 60;

/// See [`CONTROLS_AT`].
const PLAYERS_AT: usize = 76;

/// A team's file's players (`playerNumbers[16]`), a club's at its start.
const FILE_PLAYERS: usize = 16;

/// A player's flags cleared joining the pool: on loan (bit 1), in form (bit 0).
const LOAN: u8 = 0x02;

/// See [`LOAN`].
const IN_FORM: u8 = 0x01;

/// The funds' unit (thousands of pounds); the share's draw (`Rand2() × 25 >> 8`) and its least
/// (80 to 104 percent).
const THOUSAND: u32 = 1000;

/// See [`THOUSAND`].
const SHARE: (u32, u32) = (25, 80);

/// A percent's whole.
const PERCENT: u32 = 100;

/// A draw's shift.
const DRAW_SHIFT: u32 = 8;

/// Why a career's club cannot be taken on as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CareerStartError {
    /// A team file or a team read.
    #[error(transparent)]
    TeamFile(#[from] TeamFileError),
    /// The career pool.
    #[error(transparent)]
    Pool(#[from] PoolError),
    /// The transfer market's pool.
    #[error(transparent)]
    Entrants(#[from] EntrantsError),
    /// The club's state.
    #[error(transparent)]
    State(#[from] CareerStateError),
    /// A tactics' table short of its slots, or a selected team's line-up placing a player past
    /// the club's record (upstream reads or writes past them).
    #[error("an index {0} past its table")]
    Past(usize),
}

/// The first generator started by the game's clock `tick` as the career's menu opens (src/menus.c
/// `CareerMenu`): the clock's high byte its counter, its low byte its key's index. Faithful to
/// the original: its key is the one it had, until the counter wraps.
pub fn seed_by_clock(rng: &mut Rng, tick: u16) {
    let [seed, xor_index] = tick.to_be_bytes();
    rng.primary.seed = seed;
    rng.primary.xor_index = xor_index;
}

/// The user tactics begun (`InitUserTactics`): the session's 4-4-2 and sweeper given the 5-3-2's
/// ninth and tenth outfield players' spots; each user slot of the session's the 4-4-2's, named
/// `USER A` to `F` over its name's first bytes (and its 0). The user slots, as the career keeps
/// them.
///
/// # Errors
///
/// [`CareerStartError::Past`] for a table short of the user slots.
pub fn user_tactics(
    table: &mut [TeamTactics],
) -> Result<[TeamTactics; USER_TACTICS], CareerStartError> {
    let slot = |tactics: Tactics| usize::from(tactics as u8);
    let first_user = slot(Tactics::UserA);
    if table.len() < first_user + USER_TACTICS {
        return Err(CareerStartError::Past(table.len()));
    }
    take_spots(table);
    let four = &table[slot(Tactics::FourFourTwo)];
    let users = USER_NAMES.map(|name| {
        let mut user = four.clone();
        let mut bytes = *user.name.as_bytes();
        bytes[..name.len()].copy_from_slice(name);
        bytes[name.len()] = 0;
        user.name = FixedName::<TACTICS_NAME_LEN>::from_bytes(bytes);
        user
    });
    table[first_user..first_user + USER_TACTICS].clone_from_slice(&users);
    Ok(users)
}

/// The 4-4-2 and the sweeper of the presets `table` (twelve at least) given the 5-3-2's ninth
/// and tenth outfield players' spots (`InitUserTactics`' copy, which upstream also makes on
/// SWOS 2020's improved set: src/tactics_expert.c `TacticsExpert_Set`).
pub(crate) fn take_spots(table: &mut [TeamTactics]) {
    let slot = |tactics: Tactics| usize::from(tactics as u8);
    let spots = table[slot(Tactics::FiveThreeTwo)].players[TAKEN_SPOTS].to_vec();
    for taker in [slot(Tactics::FourFourTwo), slot(Tactics::Sweep)] {
        table[taker].players[TAKEN_SPOTS].clone_from_slice(&spots);
    }
}

/// The session's tactics `table`'s user slots a loaded career's own (upstream's loader reads
/// them into `_teamTacticsUSERA` to `F`, the session's slots themselves).
///
/// # Errors
///
/// [`CareerStartError::Past`] for a table short of the user slots.
pub fn load_user_tactics(
    state: &CareerState,
    table: &mut [TeamTactics],
) -> Result<(), CareerStartError> {
    let first_user = usize::from(Tactics::UserA as u8);
    let len = table.len();
    let users = table
        .get_mut(first_user..first_user + USER_TACTICS)
        .ok_or(CareerStartError::Past(len))?;
    let scalars = &state.scalars;
    let saved = [
        &scalars.team_tactics_user_a,
        &scalars.team_tactics_user_b,
        &scalars.team_tactics_user_c,
        &scalars.team_tactics_user_d,
        &scalars.team_tactics_user_e,
        &scalars.team_tactics_user_f,
    ];
    for (slot, SaveTactics(tactics)) in users.iter_mut().zip(saved) {
        slot.clone_from(tactics);
    }
    Ok(())
}

/// A game's variables begun (`InitCareerVariables`): the session's seed the game's tick
/// `tick` (its low byte its copy); the game `game_type`, no contest begun, no team file loaded,
/// no career loaded, no club, no menus' team, the first season of year 96, no pool; the second
/// generator reseeded from 0; the user tactics begun ([`user_tactics`]).
///
/// # Errors
///
/// As [`user_tactics`]'s; the state is left.
pub fn start_variables(
    state: &mut CareerState,
    (game_type, tick): (u16, u16),
    table: &mut [TeamTactics],
    rng: &mut Rng,
) -> Result<(), CareerStartError> {
    let users = user_tactics(table)?;
    let scalars = &mut state.scalars;
    scalars.random_seed = tick;
    scalars.new_random_seed_copy = tick.to_le_bytes()[0];
    scalars.game_type = game_type;
    scalars.contest_started = 0;
    scalars.career_loaded_flag = 0;
    scalars.sel_team_number = NONE;
    scalars.current_team_number = NONE;
    scalars.current_season_showing = 0;
    scalars.season_playing = FIRST_YEAR;
    scalars.tmd_team_count = 0;
    state.teams.file = None;
    rng.randomize2(0, state.scalars.random_seed);
    let [a, b, c, d, e, f] = users.map(SaveTactics);
    let scalars = &mut state.scalars;
    scalars.team_tactics_user_a = a;
    scalars.team_tactics_user_b = b;
    scalars.team_tactics_user_c = c;
    scalars.team_tactics_user_d = d;
    scalars.team_tactics_user_e = e;
    scalars.team_tactics_user_f = f;
    Ok(())
}

/// Team `team`'s division (`GetTeamLeague`): its file loaded as it is (no season's moves), its
/// record's (a signed byte); the file loaded none before and after.
///
/// # Errors
///
/// [`TeamFileError::NotInFile`] for a team its file holds not (upstream scans past it); a
/// file's.
pub fn team_league<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    team: u16,
) -> Result<i8, CareerStartError> {
    state.teams.file = None;
    load_team_file_as_is(state, reader, team.to_be_bytes()[0])?;
    let league = state
        .teams
        .file
        .as_ref()
        .and_then(|file| {
            file.records
                .iter()
                .find(|record| u16::from_be_bytes([record[0], record[1]]) == team)
        })
        .map(|record| MatchTeam::selected(record).league().cast_signed())
        .ok_or(TeamFileError::NotInFile(team));
    state.teams.file = None;
    Ok(league?)
}

/// A club taken on with its starting balance `balance`
/// (`Career_InitializeSelectedTeamAndStartingBalance`): the balance kept, no offer accepted, a
/// new club; its division by its file ([`team_league`]); its record (read, [`team_pointer`]) the
/// career club's and the first selected team's, the only one; its controls the manager's (a
/// coach's, a player-coach's); its line-up its own sixteen; sixteen players; the world told
/// ([`WorldSquad::club_loaded`]); no file loaded; no balance, sponsor or investment.
///
/// # Errors
///
/// [`CareerStartError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn take_club<F: TeamFiles, W: WorldSquad>(
    state: &mut CareerState,
    (reader, world): (&TeamReader<'_, F>, &mut W),
    (team, balance): (u16, i32),
) -> Result<(), CareerStartError> {
    let scalars = &mut state.scalars;
    scalars.starting_balance = balance;
    scalars.team_no_offer_accepted = NONE;
    scalars.staying_in_old_club = NONE;
    scalars.num_selected_teams_inner = 0;
    let league = team_league(state, reader, team)?;
    state.scalars.career_team_league = i16::from(league).cast_unsigned();
    let held = team_pointer(state, reader, team)?;
    let record = *state
        .held_record(held)
        .ok_or(TeamFileError::NotInFile(team))?;
    state.scalars.sel_team_number = team;
    state.club[..RECORD_LEN].copy_from_slice(&record);
    let first = state
        .teams
        .selected
        .first_mut()
        .ok_or(CareerStartError::Past(0))?;
    *first = record;
    state.scalars.num_selected_teams_inner = 1;
    let controls = if state.scalars.coach_or_player != 0 {
        COACH
    } else {
        PLAYER_COACH
    };
    state.club[CONTROLS_AT] = controls;
    state.teams.selected[0][CONTROLS_AT] = controls;
    let held = team_pointer(state, reader, team)?;
    let line_up: [u8; FILE_PLAYERS] = state
        .held_record(held)
        .ok_or(TeamFileError::NotInFile(team))?[LINE_UP_AT..LINE_UP_AT + FILE_PLAYERS]
        .try_into()
        .expect("a line-up");
    let scalars = &mut state.scalars;
    if scalars.current_match_players.len() < FILE_PLAYERS {
        return Err(CareerStartError::Past(scalars.current_match_players.len()));
    }
    scalars.current_match_players[..FILE_PLAYERS].copy_from_slice(&line_up);
    scalars.career_num_players = u16::try_from(FILE_PLAYERS).expect("sixteen");
    world.club_loaded(state);
    state.teams.file = None;
    let scalars = &mut state.scalars;
    scalars.new_balance = 0;
    scalars.sensisoft_plc_sponsorship_factor = 0;
    scalars.additional_investments = 0;
    Ok(())
}

/// The next season's club and funds (`Career_ContinueToNextSeasonInitTeamAndFunds`): the
/// transfer list empty, one more season completed; a club manager's old club's players into the
/// career pool ([`pool_from_club`]); the funds `funds` by a drawn 80 to 104 percent (the second
/// generator), in whole thousands (each step in a word); the club `team` taken on with them
/// ([`take_club`]).
///
/// # Errors
///
/// [`CareerStartError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn next_club<F: TeamFiles, W: WorldSquad>(
    state: &mut CareerState,
    (reader, world): (&TeamReader<'_, F>, &mut W),
    (team, funds): (u16, u32),
    rng: &mut Rng,
) -> Result<(), CareerStartError> {
    state.scalars.num_players_on_transfer_market = 0;
    state.scalars.career_seasons_completed = state.scalars.career_seasons_completed.wrapping_add(1);
    if state.scalars.is_national_selector == 0 {
        pool_from_club(state, world)?;
    }
    let low_word =
        |value: u32| u32::from(value.to_le_bytes()[0]) | u32::from(value.to_le_bytes()[1]) << 8;
    let thousands = low_word(funds / THOUSAND);
    let (range, least) = SHARE;
    let share = ((u32::from(rng.rand2()) * range) >> DRAW_SHIFT) + least;
    let adjusted = low_word(thousands * share / PERCENT);
    let balance = (adjusted * THOUSAND).cast_signed();
    take_club(state, (reader, world), (team, balance))
}

/// The old club's players into the career pool (`Career_BuildForeignMarketPoolFromSelectedTeam`):
/// the world told ([`WorldSquad::job_change`]); the club's record's sixteen players placed by
/// the first selected team's line-up (each of the club's order's into the record its byte
/// names); the line-up its order, sixteen players; each of them (the last first) off loan, of no
/// cards or injuries, out of form, of no form, into the pool ([`add_pool_player`]); the club's
/// record in the transfer market's pool again when it was there.
///
/// # Errors
///
/// [`CareerStartError::Past`] for a line-up's byte past the record; the pool's.
pub fn pool_from_club<W: WorldSquad>(
    state: &mut CareerState,
    world: &mut W,
) -> Result<(), CareerStartError> {
    world.job_change(state);
    let indices: [u8; FILE_PLAYERS] = state
        .teams
        .selected
        .first()
        .ok_or(CareerStartError::Past(0))?[LINE_UP_AT..LINE_UP_AT + FILE_PLAYERS]
        .try_into()
        .expect("a line-up");
    let mut temp: [u8; RECORD_LEN] = state.club[..RECORD_LEN].try_into().expect("a record");
    let players = state.club_players()?;
    let order = state.club_order().to_vec();
    for (place, &index) in indices.iter().enumerate() {
        let record = usize::from(*order.get(place).ok_or(CareerStartError::Past(place))?);
        let source = player_bytes(&players, record)?;
        let offset = (i16::from(index.cast_signed()).cast_unsigned())
            .wrapping_mul(u16::try_from(PLAYER_LEN).expect("a player's bytes"));
        let at = PLAYERS_AT + usize::from(offset);
        temp.get_mut(at..at + PLAYER_LEN)
            .ok_or(CareerStartError::Past(at))?
            .copy_from_slice(&source);
    }
    state.club[..RECORD_LEN].copy_from_slice(&temp);
    let scalars = &mut state.scalars;
    if scalars.current_match_players.len() < FILE_PLAYERS {
        return Err(CareerStartError::Past(scalars.current_match_players.len()));
    }
    scalars.current_match_players[..FILE_PLAYERS].copy_from_slice(&indices);
    scalars.career_num_players = u16::try_from(FILE_PLAYERS).expect("sixteen");
    let club = state.scalars.sel_team_number;
    for place in (0..FILE_PLAYERS).rev() {
        let record = usize::from(state.club_order()[place]);
        let mut players = state.club_players()?;
        if record >= players.records() {
            return Err(CareerStartError::Past(record));
        }
        players.set_position_and_face(
            record,
            players.position_and_face(record) & !(LOAN | IN_FORM),
        );
        players.set_cards_injuries(record, 0);
        players.set_form(record, 0);
        state.set_club_players(&players)?;
        let player = player_bytes(&state.club_players()?, record)?;
        add_pool_player(
            state,
            (club, u8::try_from(place).expect("a place")),
            &player,
        )?;
    }
    if in_pool(state, club).is_some() {
        remove_from_pool(state, club);
        let record: [u8; RECORD_LEN] = state.club[..RECORD_LEN].try_into().expect("a record");
        append_to_pool(state, &record)?;
    }
    Ok(())
}

/// The record bytes of `team`'s player of record `record`.
fn player_bytes(team: &MatchTeam, record: usize) -> Result<[u8; PLAYER_LEN], CareerStartError> {
    let at = PLAYERS_AT + record * PLAYER_LEN;
    team.image()
        .get(at..at + PLAYER_LEN)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(CareerStartError::Past(record))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::career::match_stats::Game;
    use crate::career::roster::NoWorldSquad;
    use crate::career::roster::tests::{career, numbering};
    use crate::career::state::Teams;
    use crate::competition::team_pool::TeamPools;
    use openswos_common::ByteReader;

    /// A tactics record's bytes; its name's; the tactics a session holds.
    const TACTICS_LEN: usize = 370;

    /// See [`TACTICS_LEN`].
    const NAME_BYTES: usize = 9;

    /// See [`TACTICS_LEN`].
    const SESSION_TACTICS: u8 = 18;

    /// The session's table: each tactic's spots its own index, named by it.
    pub(crate) fn table() -> Vec<TeamTactics> {
        (0..SESSION_TACTICS)
            .map(|index| {
                let mut bytes = [0; TACTICS_LEN];
                bytes[..NAME_BYTES].copy_from_slice(b"TACTICS\0\0");
                bytes[NAME_BYTES..NAME_BYTES + 350].fill(index);
                TeamTactics::read(&mut ByteReader::new(&bytes)).expect("a record")
            })
            .collect()
    }

    #[test]
    fn the_clock_starts_the_first_generator_s_counter_its_key_kept() {
        let mut rng = Rng::default();
        rng.primary = openswos_rng::Generator::new(0x34, 0x12);
        let (key, second) = (rng.primary.xor_key, rng.secondary);
        seed_by_clock(&mut rng, 0x0156);
        assert_eq!((rng.primary.seed, rng.primary.xor_index), (0x01, 0x56));
        assert_eq!((rng.primary.xor_key, rng.secondary), (key, second));
    }

    #[test]
    fn the_user_tactics_are_the_4_4_2_s_after_its_spots_are_the_5_3_2_s() {
        let mut table = table();
        let five = table[3].players[TAKEN_SPOTS].to_vec();
        let users = user_tactics(&mut table).expect("begun");
        assert_eq!(table[0].players[TAKEN_SPOTS], five[..]);
        assert_eq!(table[8].players[TAKEN_SPOTS], five[..], "the sweeper's too");
        assert_ne!(table[0].players[0], table[3].players[0], "the rest its own");
        assert_eq!(users[0].players, table[0].players);
        assert_eq!(&users[0].name.as_bytes()[..7], b"USER A\0");
        assert_eq!(&users[5].name.as_bytes()[..], b"USER F\0\0\0");
        assert_eq!(table[12], users[0], "the session's user slots");
        let mut short = table[..17].to_vec();
        assert_eq!(user_tactics(&mut short), Err(CareerStartError::Past(17)));
    }

    #[test]
    fn a_loaded_career_s_user_tactics_are_the_session_s_user_slots() {
        let mut state = career();
        let mut begun = table();
        start_variables(&mut state, (1, 0), &mut begun, &mut Rng::default()).expect("begun");
        let mut table = table();
        load_user_tactics(&state, &mut table).expect("loaded");
        let users = usize::from(Tactics::UserA as u8)..usize::from(Tactics::UserA as u8) + 6;
        assert_eq!(table[users.clone()], begun[users.clone()], "the career's");
        let fresh = self::table();
        assert_eq!(
            table[..users.start],
            fresh[..users.start],
            "the rest the session's"
        );
        assert_eq!(table[users.end..], fresh[users.end..]);
        let mut short = table[..17].to_vec();
        assert_eq!(
            load_user_tactics(&state, &mut short),
            Err(CareerStartError::Past(17))
        );
    }

    #[test]
    fn a_game_s_variables_are_begun() {
        let mut state = career();
        state.scalars.career_loaded_flag = 1;
        state.scalars.current_season_showing = 9;
        let mut table = table();
        let mut rng = Rng::default();
        start_variables(&mut state, (4, 0x1234), &mut table, &mut rng).expect("begun");
        let scalars = &state.scalars;
        assert_eq!(
            (scalars.random_seed, scalars.new_random_seed_copy),
            (0x1234, 0x34)
        );
        assert_eq!((scalars.game_type, scalars.career_loaded_flag), (4, 0));
        assert_eq!(
            (scalars.sel_team_number, scalars.current_team_number),
            (NONE, NONE)
        );
        assert_eq!(
            (scalars.current_season_showing, scalars.season_playing),
            (0, FIRST_YEAR)
        );
        let mut expected = Rng::default();
        expected.randomize2(0, 0x1234);
        assert_eq!(rng, expected, "the second generator reseeded");
        assert_eq!(
            &scalars.team_tactics_user_c.0.name.as_bytes()[..6],
            b"USER C"
        );
    }

    /// A world of one team file of `records`.
    struct OneFile(u8, Vec<[u8; RECORD_LEN]>);

    impl TeamFiles for OneFile {
        fn records(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            (number == self.0).then(|| self.1.clone())
        }

        fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
    }

    /// File 3's two clubs, the second of division 2, its line-up reversed.
    fn file() -> OneFile {
        let records = (0..2u8)
            .map(|ordinal| {
                let mut record = [0; RECORD_LEN];
                record[0] = 3;
                record[1] = ordinal;
                record[25] = ordinal * 2;
                for (place, byte) in record[LINE_UP_AT..LINE_UP_AT + FILE_PLAYERS]
                    .iter_mut()
                    .enumerate()
                {
                    *byte = u8::try_from(FILE_PLAYERS - 1 - place).expect("a record");
                }
                record
            })
            .collect();
        OneFile(3, records)
    }

    #[test]
    fn a_club_is_taken_on_with_its_balance() {
        let files = file();
        let numbering = numbering(false);
        let reader = TeamReader {
            files: &files,
            numbering: &numbering,
            game: Game::Career,
            auto_advance: false,
        };
        let mut state = career();
        state.teams = Teams {
            selected: vec![[0; RECORD_LEN]; 4],
            ..state.teams.clone()
        };
        state.scalars.coach_or_player = 1;
        state.scalars.new_balance = 500;
        state.scalars.diy_league_season_state_table = vec![1; 2560];
        assert_eq!(
            team_league(&mut state, &reader, 0x0301),
            Ok(2),
            "its file's, unmoved"
        );
        assert_eq!(state.teams.file, None);
        take_club(&mut state, (&reader, &mut NoWorldSquad), (0x0301, 7000)).expect("taken");
        let scalars = &state.scalars;
        assert_eq!(scalars.sel_team_number, 0x0301);
        assert_eq!((scalars.starting_balance, scalars.new_balance), (7000, 0));
        assert_eq!(scalars.career_team_league, 2);
        assert_eq!(
            (scalars.team_no_offer_accepted, scalars.staying_in_old_club),
            (NONE, NONE)
        );
        assert_eq!(scalars.num_selected_teams_inner, 1);
        assert_eq!(state.club[CONTROLS_AT], COACH);
        assert_eq!(state.teams.selected[0][..2], [3, 1]);
        assert_eq!(
            state.club[25], 3,
            "the club's record of the file loaded, moved"
        );
        assert_eq!(scalars.current_match_players[0], 15, "its own line-up");
        assert_eq!(scalars.career_num_players, 16);
        assert_eq!(
            team_league(&mut state, &reader, 0x0309),
            Err(CareerStartError::TeamFile(TeamFileError::NotInFile(0x0309)))
        );
    }
}
