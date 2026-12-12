//! A team's record for the match built from its team file (upstream src/game_init.c
//! `InitInGameTeamStructure`, `InitInGamePlayer`, `SetPlayerNameAndFace`; src/player_sprites.c
//! `ExtractSurname`; src/edit_tactics.c `GetPlayerInfoBreakPosition`): each of its 16 places
//! the player its line-up puts there (his file index, his short name, his face, his position,
//! whether he may play, his cards, his injuries, his shirt), the full name and second face of the
//! player its formation puts at the place, his skills cleared; the player marked when picked;
//! the team's name. A long bench's places past the game's 16 (src/long_bench.c
//! `LongBench_InitPlace`, M8 #6d4b): each the player its seat holds as one of the 16, his skills
//! cleared, else an empty seat.

use thiserror::Error;

use openswos_common::FixedName;
use openswos_hil_resource::{DosPlayerGame, TeamGame};
use openswos_tac_resource::TeamTactics;
use openswos_team_resource::TeamControls;

use super::bench::{place_player, set_place_player};
use super::portable::TeamSide;
use super::rules::BenchPlaces;
use super::state::MatchState;
use openswos_competition::value::{Prices, average_price};
use openswos_sim::tables::LINE_UP_ORDERS;
use openswos_sim::{MatchTeam, StatusRules, unavailable};

/// The places a team's record holds (`LB_GAME_PLACES`).
const PLACES: usize = 16;

/// A long bench's places past the game's 16, each team's (`LB_EXTRA_PLACES`).
pub const LONG_BENCH_PLACES: usize = 10;

/// The places the formation orders (the eleven).
const ELEVEN: usize = 11;

/// A training game's own team: its places from this one are its first's.
const TRAINING_PLACES: usize = 13;

/// A player record's shirt number's byte (`shirtNumber`).
const SHIRT_AT: usize = 2;

/// A player record's name's first byte and its bytes (`playerName[23]`).
const NAME_AT: usize = 3;

/// See [`NAME_AT`].
const NAME_LEN: usize = 23;

/// A player record's bytes from the team's first (`sizeof(TeamFile)`), each record's
/// (`sizeof(PlayerFile)`).
const PLAYERS_AT: usize = 76;

/// See [`PLAYERS_AT`].
const PLAYER_LEN: usize = 38;

/// The face's shift in `positionAndFace` and its bits shifted down (`PF_FACE_MASK`'s `0x18`).
const FACE_SHIFT: u32 = 3;

/// See [`FACE_SHIFT`].
const FACE_BITS: u8 = 0x03;

/// The position's shift in `positionAndFace`: its top bits (`PF_POSITION_MASK`'s `0xE0`).
const POSITION_SHIFT: u32 = 5;

/// Face 3: a black player with blond hair, drawn in face 2's skin.
const BLOND_FACE: u8 = 3;

/// See [`BLOND_FACE`].
const BLOND_SKIN: i8 = 2;

/// No position: the player may not play (`0xFF`).
const NO_POSITION: i8 = -1;

/// The cards' bits in `cardsInjuries`: a league's or friendly's (bits 4-2: their shift and their
/// bits shifted down, upstream's `0x1C`), a cup's or career's (bits 1-0); the injuries' (bits
/// 7-5).
const LEAGUE_CARDS_SHIFT: u32 = 2;

/// See [`LEAGUE_CARDS_SHIFT`].
const LEAGUE_CARDS: u8 = 0x07;

/// See [`LEAGUE_CARDS_SHIFT`].
const CUP_CARDS: u8 = 0x03;

/// See [`LEAGUE_CARDS_SHIFT`].
const INJURIES: u8 = 0xE0;

/// A cup's or career's suspension counted as two yellow cards.
const SUSPENDED_CARDS: i8 = 2;

/// The short name's longest (`ExtractSurname`'s `0x800E`: 14, its first name an initial).
const SHORT_NAME_MAX: usize = 14;

/// No player picked (`0xFFFF`).
pub const NONE_PICKED: u16 = 0xFFFF;

/// A team's players' appearance when no game of equal teams evens it, percent.
const FULL_APPEARANCE: u16 = 100;

/// See [`FULL_APPEARANCE`]: the percent's scale.
const PERCENT: u32 = 100;

/// What a game of equal teams adds to a player-coached team's appearance, percent.
const EQUAL_TEAMS_BONUS: u32 = 6;

/// What a team's record is built from.
#[derive(Debug, Clone, Copy)]
pub struct TeamSource<'a> {
    /// The team's file record and its players' (its image).
    pub team: &'a MatchTeam,
    /// The file index of the player each line-up place takes (upstream `GetPlayerAtIndex`: the
    /// file's own `playerNumbers`, or the menus' current team's order `_playerPositions`, the
    /// career club's `_currentMatchPlayers`).
    pub order: [u8; PLACES],
    /// The players marked when picked: the team's (`_team1SelectedPlayerIndex`,
    /// `_team2SelectedPlayerIndex`) and its club's in the menus (`_selTeamSelectedPlayerPosition`,
    /// `_currentTeamSelectedPlayerPosition`); [`NONE_PICKED`] for none.
    pub picked: [u16; 2],
    /// The name the team plays under: its file's, a training game's own.
    pub name: [u8; 17],
    /// A training game's own team: its places from the 14th its first's.
    pub training_own: bool,
    /// A long bench's places past the 16: the file index of the player each seats, none for an
    /// empty seat (upstream `LongBench_InitPlace`: the career club's order up to its players,
    /// `GetPlayerAtIndex`; a friendly club's own order, `LongBench_FrOrder`; another club's
    /// players past its 16 still there, `SquadExtras_BenchPlayer`). Their records are the
    /// team's image's (the career club's, a world club's squad's).
    pub bench: [Option<u8>; LONG_BENCH_PLACES],
}

/// How the records are built: the match's.
#[derive(Debug, Clone, Copy)]
pub struct TeamSetUp<'a> {
    /// The competition's suspensions' track (`_plgD3Param`): the cards' bits read (0 a league's
    /// or friendly's, a cup's or career's otherwise) and who may play (`IsPlayerInjured`'s mode).
    pub cards_track: u16,
    /// The substitutes the bench names (`_gameMaxSubstitutes`): the places past them may not
    /// play.
    pub bench_size: u16,
    /// A training match (`_trainingGame`): who may play by the status bucket only.
    pub training: bool,
    /// The testers' rule (no injuries, no cards): everybody may play.
    pub no_injuries_cards: bool,
    /// A game of equal player teams, not a career's (`_allPlayerTeamsEqual`, `_gameType`): the
    /// selected teams' average value (`_avgSelectedTeamsPlayerPrice`,
    /// [`openswos_competition::value::selected_teams_average`]); none otherwise.
    pub equal_teams: Option<u16>,
    /// The session's tactics (`_teamTacticsTable`).
    pub tactics: &'a [TeamTactics],
}

/// Why a team's record cannot be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TeamSetUpError {
    /// A line-up place past the 16 (upstream halts).
    #[error("line-up place {0} is past the 16")]
    PastPlaces(u8),
    /// A player's record past the team's (upstream reads past them).
    #[error("player record {0} is past the team's")]
    PastRecords(u8),
    /// The team's tactics past the session's (upstream reads past them).
    #[error("tactics {0} are past the session's")]
    PastTactics(u8),
    /// A name with no end within its bytes (upstream copies past them).
    #[error("a name has no end within its bytes")]
    UnendedName,
    /// A player-coached team of no value in a game of equal teams (upstream divides by zero).
    #[error("a player-coached team of no value in a game of equal teams")]
    ValuelessTeam,
    /// A team's places past the long bench's (upstream writes past them).
    #[error("{0} places are past a long bench's")]
    PastLongBench(u16),
    /// A long bench's places in a match without one.
    #[error("place {0} is a long bench's, the match has none")]
    NoLongBench(u16),
}

/// `team`'s record for the match built from its file (upstream `InitInGameTeamStructure`):
/// none marked, no own goals; each place's player; the team's name. The bytes of the names
/// past their ends kept as they were. Answers its players' appearance, percent
/// (`_team1AppPercent`, `_team2AppPercent`: [`appearance`]).
///
/// # Errors
///
/// [`TeamSetUpError`] when a place, a record, the tactics or the formation is past its table, a
/// name has no end, or the appearance cannot be reckoned.
pub fn init_in_game_team(
    team: &mut TeamGame,
    source: &TeamSource<'_>,
    set_up: &TeamSetUp<'_>,
) -> Result<u16, TeamSetUpError> {
    let appearance = appearance(source.team, set_up.equal_teams)?;
    team.marked_player = -1;
    team.num_own_goals = 0;
    for place in 0..PLACES {
        let own = |place: usize| {
            if source.training_own && place >= TRAINING_PLACES {
                0
            } else {
                place
            }
        };
        let at = own(place);
        let index = file_index(source, at)?;
        let record = player_record(source, index)?;
        let slot = u16::try_from(place).expect("16 places");
        in_game_player(&mut team.players[place], record, (slot, index), set_up)?;
        let slot = break_position(source, set_up, at)?;
        let other = file_index(source, usize::from(slot))?;
        if source.picked.contains(&u16::from(other)) {
            team.marked_player = i16::from(slot);
        }
        let player = &mut team.players[place];
        name_and_face(player, player_record(source, other)?)?;
        player.passing = 0;
        player.shooting = 0;
        player.heading = 0;
        player.tackling = 0;
        player.ball_control = 0;
        player.speed = 0;
        player.finishing = 0;
        player.goalie_skill = 0;
    }
    team.name = FixedName::from_bytes(team_name(source.name));
    Ok(appearance)
}

/// `side`'s long bench's places past the 16 up to `places` (upstream `InitInGameTeamStructure`'s
/// `LongBench_InitPlace` loop): each its seat's player ([`long_bench_place`]).
///
/// # Errors
///
/// [`TeamSetUpError`] when the places are past a long bench's or the match has none, a seat's
/// record is past the team's or his name has no end.
pub fn init_long_bench(
    state: &mut MatchState,
    side: TeamSide,
    (source, set_up): (&TeamSource<'_>, &TeamSetUp<'_>),
    places: BenchPlaces,
) -> Result<(), TeamSetUpError> {
    let first = u16::try_from(PLACES).expect("16 places");
    if places.0 <= first {
        return Ok(());
    }
    if state.long_bench.is_none() {
        return Err(TeamSetUpError::NoLongBench(first));
    }
    for (place, seat) in (first..places.0).zip(0_usize..) {
        let index = *source
            .bench
            .get(seat)
            .ok_or(TeamSetUpError::PastLongBench(places.0))?;
        let record = index
            .map(|index| player_record(source, index).map(|record| (index, record)))
            .transpose()?;
        let mut player = place_player(state, side, place).expect("a long bench's place");
        long_bench_place(&mut player, place, record, set_up)?;
        set_place_player(state, side, place, player).expect("a long bench's place");
    }
    Ok(())
}

/// `player` at a long bench's place `place` past the 16 (upstream `LongBench_InitPlace`): the
/// player `seat` seats (his file index and his file record) as one of the 16
/// ([`in_game_player`]), his own full name and face ([`name_and_face`]), his skills cleared; an
/// empty seat for none or for one who may not play (the Mod 4.0.6: an injured or suspended
/// substitute left out).
///
/// # Errors
///
/// [`TeamSetUpError::UnendedName`] when his name has no end within its bytes.
pub fn long_bench_place(
    player: &mut DosPlayerGame,
    place: u16,
    seat: Option<(u8, &[u8])>,
    set_up: &TeamSetUp<'_>,
) -> Result<(), TeamSetUpError> {
    let Some((index, record)) = seat else {
        empty_place(player, place);
        return Ok(());
    };
    in_game_player(player, record, (place, index), set_up)?;
    name_and_face(player, record)?;
    player.passing = 0;
    player.shooting = 0;
    player.heading = 0;
    player.tackling = 0;
    player.ball_control = 0;
    player.speed = 0;
    player.finishing = 0;
    player.goalie_skill = 0;
    if player.skip != 0 {
        empty_place(player, place);
    }
    Ok(())
}

/// An empty seat at `place` (upstream `empty_place`): everything cleared, its index the place,
/// no position and skipped, as a substituted player every bench routine passes over.
fn empty_place(player: &mut DosPlayerGame, place: u16) {
    *player = DosPlayerGame::default();
    player.player_index = place.to_le_bytes()[0].cast_signed();
    player.position = NO_POSITION;
    player.skip = 1;
}

/// A team's players' appearance, percent (upstream `InitInGameTeamStructure`'s `avgPricePct`):
/// in a game of equal teams of `equal_teams`' average value, a player-coached team's is that
/// value over its own, percent, and 6 more; 100 otherwise.
///
/// # Errors
///
/// [`TeamSetUpError::ValuelessTeam`] when that team's value is 0.
pub fn appearance(team: &MatchTeam, equal_teams: Option<u16>) -> Result<u16, TeamSetUpError> {
    let Some(average) = equal_teams else {
        return Ok(FULL_APPEARANCE);
    };
    if team.controls() != u8::from(TeamControls::PlayerCoach) {
        return Ok(FULL_APPEARANCE);
    }
    let prices: Prices = std::array::from_fn(|slot| team.price(slot).cast_unsigned());
    let own = average_price(&prices);
    if own == 0 {
        return Err(TeamSetUpError::ValuelessTeam);
    }
    let percent = u32::from(average) * PERCENT / u32::from(own) + EQUAL_TEAMS_BONUS;
    // Faithful to the original: the percent kept as a word, its low one.
    let [_, _, high, low] = percent.to_be_bytes();
    Ok(u16::from_be_bytes([high, low]))
}

/// `player` at line-up `place` from his file `record` of file index `index` (upstream
/// `InitInGamePlayer`): his file index, no goals, no half; his short name, his face (face 3 blond
/// in face 2's skin), his position; past the eleven, unavailable or past the bench, no position
/// and skipped; his cards (a league's or a cup's), his injuries, his shirt. The short name's
/// bytes past its end kept.
///
/// # Errors
///
/// [`TeamSetUpError::UnendedName`] when his name has no end within its bytes, or the record is
/// short.
pub fn in_game_player(
    player: &mut DosPlayerGame,
    record: &[u8],
    (place, index): (u16, u8),
    set_up: &TeamSetUp<'_>,
) -> Result<(), TeamSetUpError> {
    let record = record
        .get(..PLAYER_LEN)
        .ok_or(TeamSetUpError::UnendedName)?;
    player.player_index = index.cast_signed();
    player.goals_scored = 0;
    player.half_played = 0;
    player.short_name = copied(&player.short_name, &short_name(name(record)?))?;
    let looks = record[NAME_AT + NAME_LEN];
    let face = looks >> FACE_SHIFT & FACE_BITS;
    player.field_7 = i8::from(face == BLOND_FACE);
    player.face = if face == BLOND_FACE {
        BLOND_SKIN
    } else {
        face.cast_signed()
    };
    player.position = (looks >> POSITION_SHIFT).cast_signed();
    player.skip = 0;
    let cards_injuries = record[NAME_AT + NAME_LEN + 1];
    let eleven = u16::try_from(ELEVEN).expect("11 places");
    if place >= eleven {
        let status = StatusRules {
            mode: set_up.cards_track.cast_signed(),
            training: set_up.training,
            no_injuries_cards: set_up.no_injuries_cards,
        };
        // Faithful to the original: the bench's end a `uint16_t`, wrapping.
        let bench = set_up.bench_size.wrapping_add(eleven);
        if unavailable(cards_injuries, &status) || place >= bench {
            player.position = NO_POSITION;
            player.skip = 1;
        }
    }
    player.num_yellow_cards = if set_up.cards_track == 0 {
        (cards_injuries >> LEAGUE_CARDS_SHIFT & LEAGUE_CARDS).cast_signed()
    } else if cards_injuries & CUP_CARDS >= 1 {
        SUSPENDED_CARDS
    } else {
        0
    };
    player.previous_cards = player.num_yellow_cards;
    player.is_injured = 0;
    player.field_b = 0;
    player.injuries_bitfield = (cards_injuries & INJURIES).cast_signed();
    player.field_8 = 0;
    player.shirt_number = record[SHIRT_AT].cast_signed();
    Ok(())
}

/// `player`'s full name and second face from file `record` (upstream `SetPlayerNameAndFace`):
/// the name's bytes past its end kept.
///
/// # Errors
///
/// [`TeamSetUpError::UnendedName`] when the name has no end within its bytes, or the record is
/// short.
pub fn name_and_face(player: &mut DosPlayerGame, record: &[u8]) -> Result<(), TeamSetUpError> {
    let record = record
        .get(..PLAYER_LEN)
        .ok_or(TeamSetUpError::UnendedName)?;
    player.full_name = copied(&player.full_name, name(record)?)?;
    player.face2 = (record[NAME_AT + NAME_LEN] >> FACE_SHIFT & FACE_BITS).cast_signed();
    Ok(())
}

/// The file index of the player line-up place `place` takes (upstream `GetPlayerAtIndex`).
fn file_index(source: &TeamSource<'_>, place: usize) -> Result<u8, TeamSetUpError> {
    source
        .order
        .get(place)
        .copied()
        .ok_or(TeamSetUpError::PastPlaces(
            u8::try_from(place).unwrap_or(u8::MAX),
        ))
}

/// The line-up place the formation puts at `place` (upstream `GetPlayerInfoBreakPosition`): of
/// the eleven, the line-up's order by the team's tactics' ball-out-of-play tactics
/// (`_positionsTable`, from 1); past them, the place itself.
fn break_position(
    source: &TeamSource<'_>,
    set_up: &TeamSetUp<'_>,
    place: usize,
) -> Result<u8, TeamSetUpError> {
    let place_byte = u8::try_from(place).expect("16 places");
    if place >= ELEVEN {
        return Ok(place_byte);
    }
    let chosen = source.team.tactics();
    let tactics = usize::try_from(chosen.cast_signed())
        .ok()
        .and_then(|at| set_up.tactics.get(at))
        .ok_or(TeamSetUpError::PastTactics(chosen))?;
    let order = &LINE_UP_ORDERS[usize::from(u8::from(tactics.ball_out_of_play))];
    Ok(order[place].wrapping_sub(1))
}

/// Player record `index`'s bytes.
fn player_record<'a>(source: &TeamSource<'a>, index: u8) -> Result<&'a [u8], TeamSetUpError> {
    let from = PLAYERS_AT + usize::from(index) * PLAYER_LEN;
    source
        .team
        .image()
        .get(from..from + PLAYER_LEN)
        .ok_or(TeamSetUpError::PastRecords(index))
}

/// A player record's name, to its end.
fn name(record: &[u8]) -> Result<&[u8], TeamSetUpError> {
    let bytes = &record[NAME_AT..NAME_AT + NAME_LEN];
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .ok_or(TeamSetUpError::UnendedName)?;
    Ok(&bytes[..end])
}

/// `text` and its end copied over `into`'s first bytes, the rest kept (upstream `StringCopy`).
fn copied<const N: usize>(
    into: &FixedName<N>,
    text: &[u8],
) -> Result<FixedName<N>, TeamSetUpError> {
    let mut bytes = *into.as_bytes();
    let room = bytes
        .get_mut(..=text.len())
        .ok_or(TeamSetUpError::UnendedName)?;
    room[..text.len()].copy_from_slice(text);
    room[text.len()] = 0;
    Ok(FixedName::from_bytes(bytes))
}

/// A team's name in its record's 17 bytes, none past its end (upstream `SWOS_CopyTeamName17`).
fn team_name(name: [u8; 17]) -> [u8; 17] {
    let end = name
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(name.len());
    let mut bytes = [0; 17];
    bytes[..end].copy_from_slice(&name[..end]);
    bytes
}

/// A player's short name (upstream `ExtractSurname(name, 0x800E)`): his first name an initial,
/// his surname after it, cut at 14 letters with a stop; a single name as it is, cut alike.
fn short_name(name: &[u8]) -> Vec<u8> {
    let Some(start) = name.iter().position(|&byte| byte != b' ') else {
        return Vec::new();
    };
    let first_end = name[start..]
        .iter()
        .position(|&byte| byte == b' ')
        .map_or(name.len(), |at| start + at);
    let last = name.iter().rposition(|&byte| byte != b' ').unwrap_or(start);
    // The surname: from the first space before the last letter, when there is one (the first
    // word's end, a space or the name's end, is never the last letter).
    let multiword = first_end < last;
    let (mut out, from, mut count) = if multiword {
        (vec![name[start], b'.', b' '], first_end + 1, 3)
    } else {
        (Vec::new(), start, 0)
    };
    let mut at = from;
    loop {
        out.push(name[at]);
        at += 1;
        if at >= name.len() {
            break;
        }
        count += 1;
        if count == SHORT_NAME_MAX {
            *out.last_mut().expect("a letter") = b'.';
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_common::{ByteReader, Tactics};
    use openswos_sim::RECORD_LEN;
    use openswos_tac_resource::TACTICS_RECORD_LEN;

    #[test]
    fn a_short_name_is_the_initial_and_the_surname_cut_at_14() {
        assert_eq!(short_name(b"JOHN SMITH"), b"J. SMITH");
        assert_eq!(short_name(b"  PELE  "), b"PELE  ", "a single name as it is");
        assert_eq!(short_name(b"A VERYLONGSURNAMEINDEED"), b"A. VERYLONGSU.");
        assert_eq!(short_name(b"ABCDEFGHIJKLMNOPQ"), b"ABCDEFGHIJKLM.");
        assert_eq!(short_name(b"   "), b"");
    }

    /// A team record: its line-up in file order, each player's name `P<n> NAME`, face `n % 4`,
    /// position `n % 8`, shirt `n + 1`.
    fn record() -> MatchTeam {
        let mut image = [0; RECORD_LEN];
        for (number, place) in (0..16u8).zip(60..76) {
            image[place] = number;
            let record = PLAYERS_AT + usize::from(number) * PLAYER_LEN;
            image[record + SHIRT_AT] = number + 1;
            let name = format!("P{number} NAME");
            image[record + NAME_AT..record + NAME_AT + name.len()].copy_from_slice(name.as_bytes());
            image[record + NAME_AT + NAME_LEN] =
                (number % 8) << POSITION_SHIFT | (number % 4) << FACE_SHIFT;
        }
        MatchTeam::selected(&image)
    }

    #[test]
    fn a_player_coached_team_s_appearance_is_evened_in_a_game_of_equal_teams() {
        let team = |controls: TeamControls, price: u8| {
            let mut image = [0; RECORD_LEN];
            image[4] = u8::from(controls);
            for number in 0..16 {
                image[PLAYERS_AT + number * PLAYER_LEN + 32] = price;
            }
            MatchTeam::selected(&image)
        };
        let coached = team(TeamControls::PlayerCoach, 10);
        assert_eq!(
            appearance(&coached, None),
            Ok(100),
            "no game of equal teams"
        );
        assert_eq!(appearance(&coached, Some(20)), Ok(206), "20 over 10, and 6");
        assert_eq!(
            appearance(&team(TeamControls::Computer, 10), Some(20)),
            Ok(100),
            "the computer's"
        );
        assert_eq!(
            appearance(&team(TeamControls::PlayerCoach, 0), Some(20)),
            Err(TeamSetUpError::ValuelessTeam)
        );
    }

    #[test]
    fn each_place_takes_its_line_up_s_player_the_formation_s_name() {
        let team = record();
        let blank = [0; TACTICS_RECORD_LEN];
        let mut tactics =
            [TeamTactics::read(&mut ByteReader::new(&blank)).expect("a tactics record")];
        // Defend's line-up order: place 1 the line-up's sixth (5).
        tactics[0].ball_out_of_play = Tactics::Defend;
        let source = TeamSource {
            team: &team,
            order: std::array::from_fn(|at| u8::try_from(at).expect("16")),
            picked: [1, NONE_PICKED],
            name: *b"THE TEAM\0\0\0\0\0\0\0\0\0",
            training_own: false,
            bench: [None; LONG_BENCH_PLACES],
        };
        let set_up = TeamSetUp {
            cards_track: 0,
            bench_size: 3,
            training: false,
            no_injuries_cards: false,
            equal_teams: None,
            tactics: &tactics,
        };
        let mut game = MatchState::default().teams.top_team_in_game;
        let appearance = init_in_game_team(&mut game, &source, &set_up).expect("built");
        assert_eq!(appearance, 100, "no game of equal teams");
        let first = &game.players[0];
        assert_eq!(first.short_name.text_bytes(), b"P. NAME");
        assert_eq!(first.full_name.text_bytes(), b"P0 NAME");
        assert_eq!(
            game.players[1].full_name.text_bytes(),
            b"P5 NAME",
            "Defend's place 1 is the line-up's sixth"
        );
        assert_eq!((first.shirt_number, first.position), (1, 0));
        assert_eq!(game.marked_player, 1, "player 1 picked: his line-up place");
        let source = TeamSource {
            picked: [5, NONE_PICKED],
            ..source
        };
        init_in_game_team(&mut game, &source, &set_up).expect("built");
        assert_eq!(game.marked_player, 5, "the formation's place of player 5");
        let blond = &game.players[3];
        assert_eq!(
            (blond.face, blond.field_7),
            (2, 1),
            "face 3: blond in face 2's skin"
        );
        assert_eq!(
            (game.players[14].skip, game.players[14].position),
            (1, -1),
            "past the bench"
        );
        assert_eq!(game.players[13].skip, 0);
        assert_eq!(game.name.text_bytes(), b"THE TEAM");
    }

    #[test]
    fn a_long_bench_s_seat_is_its_player_his_skills_cleared_else_empty() {
        let team = record();
        let set_up = TeamSetUp {
            cards_track: 0,
            bench_size: 12,
            training: false,
            no_injuries_cards: false,
            equal_teams: None,
            tactics: &[],
        };
        let mut player = DosPlayerGame {
            passing: 7,
            goalie_skill: 7,
            goals_scored: 2,
            ..DosPlayerGame::default()
        };
        let record_of = |index: u8| player_record_of(&team, index);
        long_bench_place(&mut player, 20, Some((5, record_of(5))), &set_up).expect("seated");
        assert_eq!((player.player_index, player.skip), (5, 0));
        assert_eq!(player.full_name.text_bytes(), b"P5 NAME", "his own name");
        assert_eq!((player.face2, player.shirt_number), (1, 6));
        assert_eq!(
            (player.passing, player.goalie_skill, player.goals_scored),
            (0, 0, 0)
        );
        // An injured substitute: an empty seat, his index the place.
        let mut injured = team.clone();
        injured.set_cards_injuries(5, 0x40);
        let mut player = DosPlayerGame {
            shirt_number: 9,
            ..DosPlayerGame::default()
        };
        let record = player_record_of(&injured, 5);
        long_bench_place(&mut player, 20, Some((5, record)), &set_up).expect("seated");
        let empty = DosPlayerGame {
            skip: 1,
            player_index: 20,
            position: -1,
            ..DosPlayerGame::default()
        };
        assert_eq!(player, empty, "an injured substitute left out");
        // Past the bench too; no player an empty seat.
        let short = TeamSetUp {
            bench_size: 5,
            ..set_up
        };
        let mut player = DosPlayerGame::default();
        long_bench_place(&mut player, 20, Some((5, record_of(5))), &short).expect("seated");
        assert_eq!(player, empty, "past the bench");
        let mut player = DosPlayerGame::default();
        long_bench_place(&mut player, 20, None, &set_up).expect("empty");
        assert_eq!(player, empty, "no player");
    }

    /// Player record `index` of `team`.
    fn player_record_of(team: &MatchTeam, index: u8) -> &[u8] {
        let from = PLAYERS_AT + usize::from(index) * PLAYER_LEN;
        &team.image()[from..from + PLAYER_LEN]
    }
}
