//! The world's team files as the career reads them (docs/PLAN.md M7 #6c2; upstream src/teams.c
//! `LoadTeamFile`'s cache, `SetTeamGlobalNumbers`, `GetPlayer`, `GetPlayerAtIndex`;
//! src/career_teams.c `GetTeamPointer`): a team the career does not hold is read from its
//! country's team file, loaded once (`_teamFileBuffer`, its number `_lastLoadedExtNumber`) and
//! kept, changed as the career changes its teams, until another is loaded or the career pool
//! changes; its teams' global numbers set by the world's numbering, the career pool's players put
//! on a team found in it.

use thiserror::Error;

use openswos_common::{Shared, TeamFileNumber, TeamId, TeamOrdinal};

use super::match_stats::Game;
use super::pool::{PoolError, patch_team};
use super::season_scratch::GLOBAL_TEAM_NUMBERS;
use super::state::{CareerState, HeldTeam, TeamFile};
use openswos_competition::team_pool::TeamPools;
use openswos_sim::{CAREER_LINE_UP, MatchTeam, PLAYER_LEN, PLAYERS, RECORD_LEN};
use openswos_world::TeamNumbering;

/// A team record's offset of its line-up (`playerNumbers[16]`).
pub(crate) const LINE_UP_AT: usize = 60;

/// The offset of a team record's first player (`sizeof(TeamFile)`).
const FIRST_PLAYER: usize = RECORD_LEN - PLAYER_LEN * PLAYERS;

/// A player's place past another team's line-up (`GetPlayerAtIndex`'s halt).
pub const PLACE_PAST: u16 = 0x1146;

/// A world's team files (its package's `teams/`; upstream's `TEAM.NNN`, or their JSON).
pub trait TeamFiles {
    /// The records of team file `number` as the world holds them; none for a file it has none
    /// of.
    fn records(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>>;

    /// File `number`'s records, their global numbers set, as the world changes them in a
    /// career's game or a season's (`game`): a pooled file's swapped identities in a career
    /// (`TeamPool_ApplyToFile`: the career's `pools`, a country's state made as its file first
    /// loads), a world of today's renamed national teams.
    fn amend(
        &self,
        number: u8,
        records: &mut [[u8; RECORD_LEN]],
        game: Game,
        pools: &mut TeamPools,
    );
}

/// What reads the career's teams: the world's team files and numbering, the game, whether an
/// automatic advance is in progress (`_careerAutoAdvanceInProgress`).
#[derive(Debug, Clone, Copy)]
pub struct TeamReader<'a, F> {
    /// The world's team files.
    pub files: &'a F,
    /// The world's team numbering.
    pub numbering: &'a TeamNumbering,
    /// A career's game or a season's.
    pub game: Game,
    /// Whether an automatic advance is in progress.
    pub auto_advance: bool,
}

/// Why a team cannot be read as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TeamFileError {
    /// The world has no team file of the number (upstream halts: 0x8008).
    #[error("no team file {0}")]
    NoFile(u8),
    /// A team's file holds none of its number (upstream scans past its records).
    #[error("team {0:#06x} not in its file")]
    NotInFile(u16),
    /// Upstream halts (`PanicHaltLoop`) with this reason.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// A player's place past the order's places (upstream reads past them).
    #[error("a player's place {0} past the order's")]
    Place(u16),
    /// A player's record past a team's (a world club's players 17.., `SquadExtras_GetPlayer`:
    /// none here).
    #[error("a player's record {0} past team {1:#06x}'s")]
    Record(usize, u16),
    /// The career pool.
    #[error(transparent)]
    Pool(#[from] PoolError),
    /// A loaded club's global number past the season's divisions' table (upstream reads past
    /// it).
    #[error("global number {0} past the season's table")]
    Global(u16),
}

/// Team file `number` loaded (`LoadTeamFile`), none if it is already: the world's records, each's
/// global number its file's base and its ordinal (`SetTeamGlobalNumbers`, by its country byte), as
/// the world amends them; in a career's game, each club on its division this season
/// (`league_numbers`).
///
/// # Errors
///
/// [`TeamFileError::NoFile`] when the world has none; the state is left.
pub fn load_team_file<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    number: u8,
) -> Result<(), TeamFileError> {
    load(state, reader, number, reader.game == Game::Career)
}

/// Team file `number` loaded as [`load_team_file`] but its clubs on the divisions it holds
/// (`LoadTeamFile` under `_skipLeagueNumbers`).
///
/// # Errors
///
/// As [`load_team_file`]'s.
pub fn load_team_file_as_is<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    number: u8,
) -> Result<(), TeamFileError> {
    load(state, reader, number, false)
}

/// See [`load_team_file`]: the season's moves applied with `moved`.
fn load<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    number: u8,
    moved: bool,
) -> Result<(), TeamFileError> {
    if state
        .teams
        .file
        .as_ref()
        .is_some_and(|file| file.number == number)
    {
        return Ok(());
    }
    let mut pools = state.world.pools.clone();
    let records = file_records(state, (reader, &mut pools), number, moved)?;
    state.world.pools = pools;
    state.teams.file = Some(TeamFile {
        number,
        records: records.into(),
    });
    Ok(())
}

/// Team file `number`'s records as [`load`] loads them, the world's amends on `pools`.
fn file_records<F: TeamFiles>(
    state: &CareerState,
    (reader, pools): (&TeamReader<'_, F>, &mut TeamPools),
    number: u8,
    moved: bool,
) -> Result<Vec<[u8; RECORD_LEN]>, TeamFileError> {
    let mut records = reader
        .files
        .records(number)
        .ok_or(TeamFileError::NoFile(number))?;
    for record in &mut records {
        let mut team = MatchTeam::selected(record);
        let id = TeamId {
            file: TeamFileNumber(record[0]),
            ordinal: TeamOrdinal(record[1]),
        };
        team.set_global_number(reader.numbering.global_number(id).cast_signed());
        *record = team.image().try_into().expect("a record");
    }
    reader.files.amend(number, &mut records, reader.game, pools);
    if moved {
        league_numbers(state, &mut records)?;
    }
    Ok(records)
}

/// A career's file's clubs on their divisions this season (`setLeagueNumbers`): each's division
/// moved by the season's table's move of its global number (wrapping as a byte; none past a
/// shorter table, within upstream's).
///
/// # Errors
///
/// [`TeamFileError::Global`] for a global number past upstream's table.
fn league_numbers(
    state: &CareerState,
    records: &mut [[u8; RECORD_LEN]],
) -> Result<(), TeamFileError> {
    let table = &state.scalars.diy_league_season_state_table;
    for record in records {
        let mut team = MatchTeam::selected(record);
        let global = team.global_number().cast_unsigned();
        let at = usize::from(global);
        if at >= GLOBAL_TEAM_NUMBERS {
            return Err(TeamFileError::Global(global));
        }
        let moved = table.get(at).copied().unwrap_or(0);
        team.set_league(team.league().wrapping_add(moved));
        *record = team.image().try_into().expect("a record");
    }
    Ok(())
}

/// The team of number `team` (`GetTeamPointer`): the career's held one, else its country's team
/// file's first of its number, loaded, the career pool's players put on it.
///
/// # Errors
///
/// [`TeamFileError::NoFile`], [`TeamFileError::NotInFile`], a pool's; the state is left.
pub fn team_pointer<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    team: u16,
) -> Result<HeldTeam, TeamFileError> {
    if let Some(held) = state.held_team(team, reader.auto_advance) {
        return Ok(held);
    }
    let [country, _] = team.to_be_bytes();
    let mut next = state.clone();
    load_team_file(&mut next, reader, country)?;
    let file = next.teams.file.as_mut().expect("loaded");
    let at = file
        .records
        .iter()
        .position(|record| u16::from_be_bytes([record[0], record[1]]) == team)
        .ok_or(TeamFileError::NotInFile(team))?;
    let mut record = file.records[at];
    patch_team(&next, &mut record, reader.game)?;
    next.teams.file.as_mut().expect("loaded").records[at] = record;
    *state = next;
    Ok(HeldTeam::File(at))
}

/// A copy of the team of number `team` as the career has it (`Career_PeekTeam`): a held one's
/// record, else its file's first of its number as [`team_pointer`] reads it (the file loaded, or
/// loaded aside as [`load_team_file`] loads it), the career pool's players put on the copy; the
/// state left as it was. None when the world has no file of it or its file none of it.
///
/// # Errors
///
/// A pool's, a file's global number past the season's table ([`TeamFileError::Global`]).
pub fn peek_team<F: TeamFiles>(
    state: &CareerState,
    reader: &TeamReader<'_, F>,
    team: u16,
) -> Result<Option<[u8; RECORD_LEN]>, TeamFileError> {
    if let Some(held) = state.held_team(team, reader.auto_advance) {
        return Ok(state.held_record(held).copied());
    }
    let [country, _] = team.to_be_bytes();
    let Some(records) = peek_file(state, reader, country)? else {
        return Ok(None);
    };
    peek_in(state, reader, &records, team)
}

/// Team file `number`'s records as [`peek_team`] reads its teams: the file loaded's, else loaded
/// aside; none when the world has no such file.
///
/// # Errors
///
/// As [`peek_team`]'s.
pub fn peek_file<F: TeamFiles>(
    state: &CareerState,
    reader: &TeamReader<'_, F>,
    number: u8,
) -> Result<Option<Shared<Vec<[u8; RECORD_LEN]>>>, TeamFileError> {
    if let Some(file) = state
        .teams
        .file
        .as_ref()
        .filter(|file| file.number == number)
    {
        return Ok(Some(file.records.clone()));
    }
    let mut pools = state.world.pools.clone();
    let moved = reader.game == Game::Career;
    match file_records(state, (reader, &mut pools), number, moved) {
        Ok(records) => Ok(Some(records.into())),
        Err(TeamFileError::NoFile(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// A copy of the team of number `team` as [`peek_team`] gives it, its file's records `records`
/// ([`peek_file`]'s): a held one's, else the records' first of its number, the career pool's
/// players put on it; none when they hold none.
///
/// # Errors
///
/// A pool's.
pub fn peek_in<F>(
    state: &CareerState,
    reader: &TeamReader<'_, F>,
    records: &[[u8; RECORD_LEN]],
    team: u16,
) -> Result<Option<[u8; RECORD_LEN]>, TeamFileError> {
    if let Some(held) = state.held_team(team, reader.auto_advance) {
        return Ok(state.held_record(held).copied());
    }
    let Some(mut record) = records
        .iter()
        .find(|record| u16::from_be_bytes([record[0], record[1]]) == team)
        .copied()
    else {
        return Ok(None);
    };
    patch_team(state, &mut record, reader.game)?;
    Ok(Some(record))
}

/// A player's record where upstream's `GetPlayer` reaches it: its team, his record in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerRef {
    /// The team.
    pub team: HeldTeam,
    /// His record in it (`_cGetPlayerAtIndexFileIdx` for `GetPlayerAtIndex`).
    pub record: usize,
}

/// The player record `player` reaches: in a career club's buffer (the current team, the club) of
/// its 32, else in a team's record of its 16.
#[must_use]
pub fn player_record(state: &CareerState, player: PlayerRef) -> Option<&[u8; PLAYER_LEN]> {
    let start = FIRST_PLAYER + player.record * PLAYER_LEN;
    let bytes: &[u8] = match player.team {
        HeldTeam::Current => &state.teams.current[..],
        HeldTeam::Club => &state.club[..],
        HeldTeam::Selected(_) | HeldTeam::Tmd(_) | HeldTeam::File(_) => {
            &state.held_record(player.team)?[..]
        }
    };
    bytes.get(start..start + PLAYER_LEN)?.try_into().ok()
}

/// The player record `player` reaches, to change, as [`player_record`]'s.
#[must_use]
pub fn player_record_mut(
    state: &mut CareerState,
    player: PlayerRef,
) -> Option<&mut [u8; PLAYER_LEN]> {
    let start = FIRST_PLAYER + player.record * PLAYER_LEN;
    let bytes: &mut [u8] = match player.team {
        HeldTeam::Current => &mut state.teams.current[..],
        HeldTeam::Club => &mut state.club[..],
        HeldTeam::Selected(_) | HeldTeam::Tmd(_) | HeldTeam::File(_) => {
            &mut state.held_record_mut(player.team)?[..]
        }
    };
    bytes.get_mut(start..start + PLAYER_LEN)?.try_into().ok()
}

/// The player of record `record` of team `team` (`GetPlayer`): the menus' current team's when
/// it is its number, the club's when the club's, else the team read ([`team_pointer`]).
///
/// # Errors
///
/// [`TeamFileError::Record`] past a career club's buffer's 32, or past another's 16 (a world
/// club's players 17.. are its component's); as [`team_pointer`]'s. The state is left.
pub fn player_of<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    team: u16,
    record: usize,
) -> Result<PlayerRef, TeamFileError> {
    let scalars = &state.scalars;
    let (held, records) = if team == scalars.current_team_number {
        (HeldTeam::Current, CAREER_LINE_UP)
    } else if team == scalars.sel_team_number {
        (HeldTeam::Club, CAREER_LINE_UP)
    } else {
        if record >= PLAYERS {
            return Err(TeamFileError::Record(record, team));
        }
        (team_pointer(state, reader, team)?, PLAYERS)
    };
    if record >= records {
        return Err(TeamFileError::Record(record, team));
    }
    Ok(PlayerRef { team: held, record })
}

/// The player in place `place` of team `team` (`GetPlayerAtIndex`): his record by the menus'
/// positions when it is the current team, by the club's line-up when the club, else by its
/// record's line-up; then [`player_of`]. A friendly's long bench (`LongBench_FrOrder`) is not
/// the career's.
///
/// # Errors
///
/// [`TeamFileError::Halt`] for another team's place past its 16 ([`PLACE_PAST`]),
/// [`TeamFileError::Place`] past the order's places; as [`player_of`]'s. The state is left.
pub fn player_at<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    team: u16,
    place: u16,
) -> Result<PlayerRef, TeamFileError> {
    let at = usize::from(place);
    let mut next = state.clone();
    let scalars = &next.scalars;
    let order = if team == scalars.current_team_number {
        scalars.player_positions.get(at).copied()
    } else if team == scalars.sel_team_number {
        scalars.current_match_players.get(at).copied()
    } else {
        if at >= PLAYERS {
            return Err(TeamFileError::Halt(PLACE_PAST));
        }
        let held = team_pointer(&mut next, reader, team)?;
        next.held_record(held).map(|record| record[LINE_UP_AT + at])
    };
    let record = order.ok_or(TeamFileError::Place(place))?;
    let found = player_of(&mut next, reader, team, usize::from(record))?;
    *state = next;
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::add_pool_player;
    use crate::roster::tests::{COUNTRY, career, numbering};

    /// A team of the club's country no career team is, another its file holds none of.
    const OTHER: u16 = 0x0A07;

    /// See [`OTHER`].
    const MISSING: u16 = 0x0A09;

    /// A world of the files it holds, amending none.
    struct Files(Vec<(u8, Vec<[u8; RECORD_LEN]>)>);

    impl TeamFiles for Files {
        fn records(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            self.0
                .iter()
                .find(|(file, _)| *file == number)
                .map(|(_, records)| records.clone())
        }

        fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
    }

    /// A record of team `team`, its line-up its 16 in turn, its bytes past them `byte`.
    fn record(team: u16, byte: u8) -> [u8; RECORD_LEN] {
        let mut record = [byte; RECORD_LEN];
        record[..2].copy_from_slice(&team.to_be_bytes());
        for (at, slot) in record[LINE_UP_AT..LINE_UP_AT + PLAYERS]
            .iter_mut()
            .enumerate()
        {
            *slot = u8::try_from(PLAYERS - 1 - at).expect("a place");
        }
        record
    }

    /// The club's country's file: [`OTHER`] twice (the first's bytes 1).
    fn files() -> Files {
        Files(vec![(COUNTRY, vec![record(OTHER, 1), record(OTHER, 2)])])
    }

    /// `f` with a reader of `files`, no second files, a career's game.
    fn with_reader<T>(files: &Files, f: impl FnOnce(&TeamReader<'_, Files>) -> T) -> T {
        let numbering = numbering(false);
        f(&TeamReader {
            files,
            numbering: &numbering,
            game: Game::Career,
            auto_advance: false,
        })
    }

    #[test]
    fn a_team_not_held_is_its_file_s_first_its_global_number_set() {
        let mut state = career();
        let held = with_reader(&files(), |reader| team_pointer(&mut state, reader, OTHER));
        assert_eq!(held, Ok(HeldTeam::File(0)));
        let file = state.teams.file.as_ref().expect("loaded");
        assert_eq!((file.number, file.records.len()), (COUNTRY, 2));
        // No second files: each file's base 0, the global number the ordinal.
        let team = MatchTeam::selected(&file.records[0]);
        assert_eq!(team.global_number(), 7);
        // A team held is not read from its file.
        let club = state.scalars.sel_team_number;
        let held = with_reader(&files(), |reader| team_pointer(&mut state, reader, club));
        assert_eq!(held, Ok(HeldTeam::Club));
    }

    #[test]
    fn a_file_loaded_is_kept_with_the_career_s_changes_until_the_pool_changes() {
        let mut state = career();
        with_reader(&files(), |reader| team_pointer(&mut state, reader, OTHER)).expect("read");
        state.held_record_mut(HeldTeam::File(0)).expect("the team")[FIRST_PLAYER] = 9;
        with_reader(&files(), |reader| team_pointer(&mut state, reader, OTHER)).expect("read");
        assert_eq!(
            state.held_record(HeldTeam::File(0)).expect("the team")[FIRST_PLAYER],
            9,
            "kept"
        );
        // The pool changed: the file loaded again, its player 3 the pool's.
        add_pool_player(&mut state, (OTHER, 3), &[5; PLAYER_LEN]).expect("added");
        assert_eq!(state.teams.file, None);
        with_reader(&files(), |reader| team_pointer(&mut state, reader, OTHER)).expect("read");
        let record = state.held_record(HeldTeam::File(0)).expect("the team");
        assert_eq!(record[FIRST_PLAYER], 1, "the file's again");
        let third = FIRST_PLAYER + 3 * PLAYER_LEN;
        assert_eq!(record[third..third + PLAYER_LEN], [5; PLAYER_LEN]);
    }

    #[test]
    fn a_file_or_a_team_the_world_has_none_of_is_refused() {
        let mut state = career();
        let before = state.clone();
        let missing = with_reader(&files(), |reader| team_pointer(&mut state, reader, MISSING));
        assert_eq!(missing, Err(TeamFileError::NotInFile(MISSING)));
        let abroad = with_reader(&files(), |reader| team_pointer(&mut state, reader, 0x0B01));
        assert_eq!(abroad, Err(TeamFileError::NoFile(0x0B)));
        assert_eq!(state, before);
    }

    #[test]
    fn a_peeked_team_is_read_as_the_career_reads_it_the_state_left() {
        let mut state = career();
        let before = state.clone();
        // Its file not loaded: loaded aside, its global number set.
        let peeked = with_reader(&files(), |reader| peek_team(&state, reader, OTHER))
            .expect("peeked")
            .expect("a team");
        assert_eq!(MatchTeam::selected(&peeked).global_number(), 7);
        assert_eq!(peeked[FIRST_PLAYER], 1, "its file's first of its number");
        assert_eq!(state, before);
        // Its file loaded and changed: the loaded one's, the pool's players on the copy only.
        with_reader(&files(), |reader| team_pointer(&mut state, reader, OTHER)).expect("read");
        state.held_record_mut(HeldTeam::File(0)).expect("the team")[FIRST_PLAYER] = 9;
        let loaded = state.clone();
        let peeked = with_reader(&files(), |reader| peek_team(&state, reader, OTHER))
            .expect("peeked")
            .expect("a team");
        assert_eq!(peeked[FIRST_PLAYER], 9);
        assert_eq!(state, loaded);
        // A held team's copy.
        let club = state.scalars.sel_team_number;
        let peeked = with_reader(&files(), |reader| peek_team(&state, reader, club));
        assert_eq!(
            peeked,
            Ok(state.club.first_chunk::<RECORD_LEN>().copied()),
            "the club's"
        );
    }

    #[test]
    fn a_team_the_world_has_none_of_peeks_as_none() {
        let state = career();
        let missing = with_reader(&files(), |reader| peek_team(&state, reader, MISSING));
        assert_eq!(missing, Ok(None));
        let abroad = with_reader(&files(), |reader| peek_team(&state, reader, 0x0B01));
        assert_eq!(abroad, Ok(None));
        let file = with_reader(&files(), |reader| peek_file(&state, reader, 0x0B));
        assert_eq!(file, Ok(None));
    }

    #[test]
    fn a_player_is_by_his_team_s_order_his_record_within_it() {
        let mut state = career();
        // The file's team's place 2: its line-up's 13th record.
        let player = with_reader(&files(), |reader| player_at(&mut state, reader, OTHER, 2));
        assert_eq!(
            player,
            Ok(PlayerRef {
                team: HeldTeam::File(0),
                record: 13
            })
        );
        let past = with_reader(&files(), |reader| player_at(&mut state, reader, OTHER, 16));
        assert_eq!(past, Err(TeamFileError::Halt(PLACE_PAST)));
        let mut fresh = career();
        let record = with_reader(&files(), |reader| player_of(&mut fresh, reader, OTHER, 16));
        assert_eq!(record, Err(TeamFileError::Record(16, OTHER)));
        assert_eq!(fresh, career(), "no file loaded for a record refused");
        // A line-up's record past the team's: refused, the file not kept loaded.
        let mut past_record = career();
        let mut world = files();
        world.0[0].1[0][LINE_UP_AT] = 16;
        let refused = with_reader(&world, |reader| {
            player_at(&mut past_record, reader, OTHER, 0)
        });
        assert_eq!(refused, Err(TeamFileError::Record(16, OTHER)));
        assert_eq!(past_record, career());
        // The club's by its line-up, its records 32.
        let club = state.scalars.sel_team_number;
        let own = with_reader(&files(), |reader| player_at(&mut state, reader, club, 4));
        assert_eq!(
            own,
            Ok(PlayerRef {
                team: HeldTeam::Club,
                record: 4
            })
        );
        let past = with_reader(&files(), |reader| player_of(&mut state, reader, club, 32));
        assert_eq!(past, Err(TeamFileError::Record(32, club)));
        let positions = with_reader(&files(), |reader| player_at(&mut state, reader, club, 32));
        assert_eq!(positions, Err(TeamFileError::Place(32)));
    }

    #[test]
    fn a_season_s_game_puts_no_pool_player_on_a_team_read() {
        let mut state = career();
        add_pool_player(&mut state, (OTHER, 3), &[5; PLAYER_LEN]).expect("added");
        let numbering = numbering(false);
        let reader = TeamReader {
            files: &files(),
            numbering: &numbering,
            game: Game::Season,
            auto_advance: false,
        };
        team_pointer(&mut state, &reader, OTHER).expect("read");
        let record = state.held_record(HeldTeam::File(0)).expect("the team");
        let third = FIRST_PLAYER + 3 * PLAYER_LEN;
        assert_eq!(record[third], 1);
    }
}
