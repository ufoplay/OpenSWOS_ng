//! `openswos_core::career::pool` against upstream's src/transfer_market.c `AddCareerPoolPlayer`,
//! `Career_PatchTeamWithForeignMarketPlayers`, `Career_ApplyForeignMarketPlayersToSelectedTeams`,
//! `Career_ApplyPendingForeignMarketPlayersToSelectedTeams`, `DIY_AdvanceFixtureIndex` and
//! src/career_teams.c `lacksCareerChanges` (`Career_AppendTeamToTmdTeamPool`'s patch): a
//! random career pool (its players mostly of a few teams', mostly placed within a team's, their
//! phases mostly few; its records a few more, its count mostly its players', now and then any;
//! those pending mostly within them), random selected teams of those few (now and then twice
//! one), the view's phase random, a season's game now and then; a random call (a player added,
//! a team's record patched, the selected teams given the pool's players, the settled or those
//! pending of random phases, now and then past a byte; a record entering the transfer market's
//! pool, now and then its pool players' names on it, all but one, one with a space before), a
//! team file loaded now and then (a
//! player added marks it stale): the career after alike, a record patched alike. Cases ours refuses (a full pool, players read past its records, more pending than in
//! it, a place past a team's players: upstream writes or reads past them) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::match_stats::Game;
use openswos_core::career::pool::{
    PoolError, add_pool_player, apply_all, apply_pending, apply_settled, patch_pooled, patch_team,
};
use openswos_core::career::state::{
    CareerState, Contests, MARKET_PLAYER_LEN, Markets, SeasonTotals, TeamFile, Teams,
};
use openswos_core::sim::{CAREER_RECORD_LEN, PLAYER_LEN, PLAYERS, RECORD_LEN};
use openswos_oracle::Oracle;
use openswos_oracle::career::PoolCall;
use proptest::prelude::*;

/// The teams the pool's players and the selected teams are mostly of.
const TEAMS: [u16; 3] = [0x0A02, 0x0A03, 0x0B04];

/// The phases a pool player's and a call's are mostly within.
const PHASES: u8 = 8;

/// The pool's records past its players at most (room for one added).
const ROOM: usize = 3;

/// A team file's number that marks none loaded (`_lastLoadedExtNumber`'s 255).
const NO_FILE: u8 = 0xFF;

/// The games: a season's, a career's (`_gameType`'s `GAME_TYPE_SEASON`, `GAME_TYPE_CAREER`).
const GAMES: (u16, u16) = (3, 4);

/// A player record's name's offset and bytes (`playerName[23]`).
const NAME: (usize, usize) = (3, 23);

/// A pool record's player record's offset (past its team's number, place and phase).
const ENTRY_PLAYER: usize = 4;

/// A team's number: mostly one of [`TEAMS`].
fn number() -> impl Strategy<Value = u16> {
    prop_oneof![8 => prop::sample::select(TEAMS.to_vec()), 1 => any::<u16>()]
}

/// A player's place in his team: mostly within a team's.
fn ordinal() -> impl Strategy<Value = u8> {
    let players = u8::try_from(PLAYERS).expect("a byte");
    prop_oneof![12 => 0..players, 1 => any::<u8>()]
}

/// A view's phase: mostly few.
fn phase() -> impl Strategy<Value = u8> {
    prop_oneof![3 => 0..PHASES, 1 => any::<u8>()]
}

/// A call's phase: mostly few, now and then any word.
fn call_phase() -> impl Strategy<Value = u16> {
    prop_oneof![3 => (0..PHASES).prop_map(u16::from), 1 => any::<u16>()]
}

/// A pool record: its team's number, his place, his phase, his player record.
fn entry() -> impl Strategy<Value = [u8; MARKET_PLAYER_LEN]> {
    (
        number(),
        ordinal(),
        phase(),
        prop::collection::vec(any::<u8>(), PLAYER_LEN),
    )
        .prop_map(|(team, ordinal, phase, player)| {
            let mut entry = [0; MARKET_PLAYER_LEN];
            entry[..2].copy_from_slice(&team.to_be_bytes());
            entry[2] = ordinal;
            entry[3] = phase;
            entry[4..].copy_from_slice(&player);
            entry
        })
}

/// A team's record of a number mostly of [`TEAMS`], its bytes random.
fn team() -> impl Strategy<Value = [u8; RECORD_LEN]> {
    (number(), prop::collection::vec(any::<u8>(), RECORD_LEN)).prop_map(|(team, bytes)| {
        let mut record: [u8; RECORD_LEN] = bytes.try_into().expect("a record");
        record[..2].copy_from_slice(&team.to_be_bytes());
        record
    })
}

/// A call of the pool's.
fn call() -> impl Strategy<Value = PoolCall> {
    let player = prop::collection::vec(any::<u8>(), PLAYER_LEN)
        .prop_map(|bytes| <[u8; PLAYER_LEN]>::try_from(bytes).expect("a player"));
    prop_oneof![
        (number(), ordinal(), player)
            .prop_map(|(team, ordinal, player)| PoolCall::Add(team, ordinal, player)),
        team().prop_map(|record| PoolCall::Patch(Box::new(record))),
        team().prop_map(|record| PoolCall::Pooled(Box::new(record))),
        Just(PoolCall::ApplyAll),
        Just(PoolCall::ApplySettled),
        (call_phase(), call_phase()).prop_map(|(lo, hi)| PoolCall::ApplyPending(lo, hi)),
    ]
}

/// `call`'s record, if it enters the pool, given the names of `pool`'s first `count` players
/// of its team (`named`: in their places, the one at its index left out, a space put before
/// each when `spaced`; the name's last byte dropped then).
fn name_pooled(
    call: PoolCall,
    pool: &[[u8; MARKET_PLAYER_LEN]],
    count: u16,
    (named, spaced): (Option<prop::sample::Index>, bool),
) -> PoolCall {
    let (PoolCall::Pooled(mut record), Some(skipped)) = (call.clone(), named) else {
        return call;
    };
    let (name_at, name_len) = NAME;
    let theirs: Vec<_> = pool
        .iter()
        .take(usize::from(count))
        .filter(|entry| entry[..2] == record[..2])
        .collect();
    let skipped = skipped.index(theirs.len() + 1);
    let kept = theirs
        .into_iter()
        .enumerate()
        .filter(|(at, _)| *at != skipped);
    for (_, entry) in kept {
        let name = &entry[ENTRY_PLAYER + name_at..ENTRY_PLAYER + name_at + name_len];
        let place = usize::from(entry[2]) % PLAYERS;
        let start = RECORD_LEN - PLAYER_LEN * (PLAYERS - place) + name_at;
        let field = &mut record[start..start + name_len];
        if spaced {
            field[0] = b' ';
            field[1..].copy_from_slice(&name[..name_len - 1]);
        } else {
            field.copy_from_slice(name);
        }
    }
    PoolCall::Pooled(record)
}

/// Whether ours refuses for a reason upstream writes or reads past for.
fn legitimate(error: PoolError, state: &CareerState) -> bool {
    let records = state.markets.foreign_pool.len();
    match error {
        PoolError::Full(count) => usize::from(count) >= records,
        PoolError::Count(count) => usize::from(count) > records,
        PoolError::Pending { pending, count } => pending > count,
        PoolError::Ordinal(ordinal) => usize::from(ordinal) >= PLAYERS,
        PoolError::Selected(_) | PoolError::Tmd(_) => false,
    }
}

/// Ours: `call` on `state`, a season's game or a career's; the record patched, if patched.
fn ours(
    state: &mut CareerState,
    call: &PoolCall,
    game: Game,
) -> Result<Option<Box<[u8; RECORD_LEN]>>, PoolError> {
    match call {
        PoolCall::Add(team, ordinal, player) => add_pool_player(state, (*team, *ordinal), player)?,
        PoolCall::Patch(record) => {
            let mut record = record.clone();
            patch_team(state, &mut record, game)?;
            return Ok(Some(record));
        }
        PoolCall::Pooled(record) => {
            let mut record = record.clone();
            patch_pooled(state, &mut record)?;
            return Ok(Some(record));
        }
        PoolCall::ApplyAll => apply_all(state, game)?,
        PoolCall::ApplySettled => apply_settled(state, game)?,
        PoolCall::ApplyPending(lo, hi) => apply_pending(state, game, (*lo, *hi))?,
    }
    Ok(None)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn the_career_pool_is_upstream_s(
        (pool, room, count, pending) in (
            prop::collection::vec(entry(), 0..10),
            0..=ROOM,
            prop_oneof![6 => Just(None), 1 => any::<u16>().prop_map(Some)],
            prop_oneof![4 => any::<prop::sample::Index>().prop_map(Ok), 1 => any::<u16>().prop_map(Err)],
        ),
        (selected, phase, season, loaded) in (
            prop::collection::vec(team(), 0..5),
            any::<u8>(),
            prop::bool::weighted(0.2),
            prop::option::weighted(0.3, (any::<u8>(), prop::collection::vec(team(), 1..3))),
        ),
        (call, named) in (
            call(),
            (prop::option::weighted(0.6, any::<prop::sample::Index>()), prop::bool::weighted(0.2)),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let players = u16::try_from(pool.len()).expect("few");
        let count = count.unwrap_or(players);
        let pending = match pending {
            Ok(within) => u16::try_from(within.index(usize::from(count) + 1)).expect("a word"),
            Err(any) => any,
        };
        let call = name_pooled(call, &pool, count, named);
        let mut foreign_pool = pool;
        foreign_pool.resize(foreign_pool.len() + room, [0; MARKET_PLAYER_LEN]);
        let (season_game, career_game) = GAMES;
        let scalars = CareerScalars {
            game_type: if season { season_game } else { career_game },
            num_foreign_market_players_2: count,
            pending_foreign_player_count: pending,
            view_random_phase: phase,
            num_selected_teams_inner: u16::try_from(selected.len()).expect("few"),
            ..CareerScalars::default()
        };
        let markets = Markets { foreign_pool, ..Markets::default() };
        let file = loaded.map(|(number, records)| TeamFile { number: number.min(NO_FILE - 1), records: records.into() });
        let teams = Teams { selected: selected.into(), tmd: Vec::new().into(), current: Box::new([0; CAREER_RECORD_LEN]), file, ..Teams::default() };
        let drawn = CareerState { scalars, club: Box::new([0; CAREER_RECORD_LEN]), season: SeasonTotals::default(), markets, teams, contests: Contests::default(), seasons: Vec::new().into(), world: Default::default() };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let game = if season { Game::Season } else { Game::Career };
        let mut ours_state = state.clone();
        let patched = match ours(&mut ours_state, &call, game) {
            Ok(patched) => patched,
            Err(error) => {
                prop_assert!(legitimate(error, &state), "refused: {}", error);
                prop_assert_eq!(ours_state, state, "left");
                return Ok(());
            }
        };
        let theirs = oracle.career_pool(call, season);
        prop_assert_eq!(theirs, Ok(patched), "the record patched");
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours_state);
    }
}
