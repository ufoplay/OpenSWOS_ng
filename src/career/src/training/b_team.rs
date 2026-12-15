//! The training game's B team (upstream src/training_match.c
//! `TrainingMatch_BuildCurrentTeamFromCareerTeam`, docs/PLAN.md M8 #3d2b): the club's fit
//! reserves as the menus' current team, placed by its tactics' position map and the training's
//! position orders, numbered, the training game's sides named.

use openswos_tac_resource::TeamTactics;
use openswos_team_resource::layout::{player_at, team_at};
use openswos_team_resource::{Form, POSITION_SHIFT, TEAM_NAME_LEN, TeamControls};

use super::{TrainingError, places};
use crate::state::CareerState;
use crate::team_file::{TeamFiles, TeamReader, player_at, player_record};
use openswos_sim::{PLAYER_LEN, StatusMode, StatusRules, unavailable};

/// The B team's ordinal (`0x99`), its controls (the computer's).
const B_ORDINAL: u8 = 0x99;

/// The menus' selected player's place none (`0xFFFF`).
const NO_PLACE: u16 = u16::MAX;

/// The club's first reserve's place (13): the B team the places from the last down to it.
const FIRST_RESERVE: u16 = 13;

/// The places a team's tactics fill (11), their mask's all (`0x7FF`).
const PLACES: usize = 11;

/// See [`PLACES`].
const ALL_PLACED: u32 = 0x7FF;

/// The shirts numbered (places 0 to 12: 1 to 13).
const NUMBERED: u8 = 13;

/// The halt of a position order run out (`0x2323`).
const ORDER_RUN_OUT: u16 = 0x2323;

/// A name past which its end is cut before its side's letter (14), its longest (16).
const CUT_PAST: usize = 14;

/// See [`CUT_PAST`].
const LONGEST: usize = 16;

/// The sides' letters (`' A'`, `'B'`), the cut name's mark (`'.'`).
const SIDE_A: [u8; 2] = *b" A";

/// See [`SIDE_A`].
const SIDE_B: u8 = b'B';

/// See [`SIDE_A`].
const CUT: u8 = b'.';

/// Each tactics' position map (`_tacticPosMapPtrs`: `_tacticPosMap0` to `11`, then `0` for the
/// users' six), each of its places' position group.
const POSITION_MAPS: [[u8; PLACES]; 18] = {
    const MAPS: [[u8; PLACES]; 12] = [
        [0, 1, 3, 3, 2, 4, 6, 6, 5, 7, 7],
        [0, 1, 3, 3, 2, 4, 3, 6, 5, 6, 7],
        [0, 1, 3, 3, 2, 4, 6, 6, 5, 6, 7],
        [0, 1, 3, 3, 2, 4, 3, 6, 5, 7, 7],
        [0, 1, 3, 6, 2, 4, 6, 6, 5, 7, 7],
        [0, 1, 3, 3, 2, 4, 6, 7, 5, 7, 7],
        [0, 1, 3, 3, 2, 4, 6, 6, 5, 7, 7],
        [0, 1, 3, 6, 2, 4, 6, 7, 5, 7, 7],
        [0, 1, 3, 3, 2, 4, 6, 6, 5, 7, 7],
        [0, 1, 3, 3, 2, 4, 3, 6, 5, 6, 7],
        [0, 1, 3, 6, 2, 4, 6, 7, 5, 7, 7],
        [0, 1, 3, 3, 2, 4, 6, 6, 5, 6, 7],
    ];
    [
        MAPS[0], MAPS[1], MAPS[2], MAPS[3], MAPS[4], MAPS[5], MAPS[6], MAPS[7], MAPS[8], MAPS[9],
        MAPS[10], MAPS[11], MAPS[0], MAPS[0], MAPS[0], MAPS[0], MAPS[0], MAPS[0],
    ]
};

/// Each position group's training order (`_trainingPosOrderTables`: `_trainingPosOrder0` to
/// `7`): the positions it takes a player of, in turn, up to its end (`0xFF`).
const POSITION_ORDERS: [[u8; 9]; 8] = [
    [0x0, 0x3, 0x6, 0x7, 0x1, 0x2, 0x4, 0x5, 0xFF],
    [0x1, 0x3, 0x4, 0x6, 0x7, 0x2, 0x5, 0x0, 0xFF],
    [0x2, 0x3, 0x5, 0x6, 0x7, 0x1, 0x4, 0x0, 0xFF],
    [0x3, 0x1, 0x2, 0x6, 0x7, 0x4, 0x5, 0x0, 0xFF],
    [0x4, 0x6, 0x7, 0x1, 0x3, 0x5, 0x2, 0x0, 0xFF],
    [0x5, 0x6, 0x7, 0x2, 0x3, 0x4, 0x1, 0x0, 0xFF],
    [0x6, 0x4, 0x5, 0x3, 0x7, 0x1, 0x2, 0x0, 0xFF],
    [0x7, 0x6, 0x4, 0x5, 0x3, 0x1, 0x2, 0x0, 0xFF],
];

/// The training game's sides' names (`_teamAName`, `_teamBName`).
pub type SideNames = [[u8; TEAM_NAME_LEN]; 2];

/// The training game's B team built (`TrainingMatch_BuildCurrentTeamFromCareerTeam`) from the
/// club, its players' availability by `rules` (a training game's: by their status buckets): the
/// menus' current team the club's header, its own tactics kept, no selected player; its players
/// the club's fit reserves (by `GetPlayerAtIndex` of the club, from its last place down to its
/// thirteenth), each in turn its place; its ordinal `0x99`, the computer's, the menus' current
/// team; then by its tactics' position map (the session's `tactics`) each of its eleven places,
/// in turn of the training's position orders, the best player of the order's position not yet
/// placed (a regular before a trialist or a reserve, else the dearer; faithful to the original:
/// the places and the players one mask), swapped into it; its first thirteen numbered 1 to 13;
/// the sides named the club's, `A` and `B`. Answers the sides' names.
///
/// # Errors
///
/// [`TrainingError::Halt`] for a position order run out (fewer players than the places, as
/// upstream halts); [`TrainingError::Tactics`] for tactics past the session's table, or a
/// position map past the maps; [`TrainingError::Player`] for a player past the records;
/// [`TrainingError::Entries`] for the players' places (a save's) not the club's. The state is
/// left then.
pub fn build_b_team<F: TeamFiles>(
    state: &mut CareerState,
    (reader, tactics): (&TeamReader<'_, F>, &[TeamTactics]),
    rules: &StatusRules,
) -> Result<SideNames, TrainingError> {
    places(state.scalars.player_positions.len())?;
    let mut next = state.clone();
    reserves(&mut next, reader, rules)?;
    let scalars = &mut next.scalars;
    let current = &mut next.teams.current;
    current[team_at::ORDINAL] = B_ORDINAL;
    current[team_at::CONTROLS] = TeamControls::Computer.into();
    scalars.current_team_number = u16::from_be_bytes([current[team_at::COUNTRY], B_ORDINAL]);
    let index = usize::from(u16::from(
        current[team_at::TACTICS].cast_signed().cast_unsigned(),
    ));
    let kept = tactics.get(index).ok_or(TrainingError::Tactics(index))?;
    let map_index = usize::from(kept.ball_out_of_play as u8);
    let map = POSITION_MAPS
        .get(map_index)
        .ok_or(TrainingError::Tactics(map_index))?;
    place(&mut next, reader, map)?;
    let team = next.scalars.current_team_number;
    for place in (0..NUMBERED).rev() {
        let player = player_at(&mut next, reader, team, u16::from(place))
            .map_err(|_| TrainingError::Player(place))?;
        let record = crate::team_file::player_record_mut(&mut next, player)
            .ok_or(TrainingError::Player(place))?;
        record[player_at::SHIRT] = place + 1;
    }
    let names = side_names(&next.club[team_at::NAME..])?;
    *state = next;
    Ok(names)
}

/// The club's fit reserves copied as the menus' current team's players (each its place), the
/// club's header its own but for its tactics.
fn reserves<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    rules: &StatusRules,
) -> Result<(), TrainingError> {
    state.scalars.current_team_selected_player_position = NO_PLACE;
    let tactics = state.teams.current[team_at::TACTICS];
    let header: [u8; team_at::PLAYERS] = state.club[..team_at::PLAYERS]
        .try_into()
        .expect("a record's header");
    state.teams.current[..team_at::PLAYERS].copy_from_slice(&header);
    state.teams.current[team_at::TACTICS] = tactics;
    state.scalars.num_players = 0;
    let club = state.scalars.sel_team_number;
    // `IsPlayerInjured`'s mode 0.
    let rules = StatusRules {
        mode: StatusMode::Injuries,
        ..*rules
    };
    // Faithful to the original: a club of no players walks from place 0xFFFF.
    let mut place = state.scalars.career_num_players.wrapping_sub(1);
    let mut copied: u8 = 0;
    while place >= FIRST_RESERVE {
        let player = player_at(state, reader, club, place)
            .map_err(|_| TrainingError::Player(place.to_le_bytes()[0]))?;
        let record = *player_record(state, player).ok_or(TrainingError::Player(copied))?;
        if !unavailable(record[player_at::CARDS_AND_INJURIES], &rules) {
            let at = team_at::PLAYERS + usize::from(copied) * PLAYER_LEN;
            let slot = state
                .teams
                .current
                .get_mut(at..at + PLAYER_LEN)
                .ok_or(TrainingError::Player(copied))?;
            slot.copy_from_slice(&record);
            let position = state
                .scalars
                .player_positions
                .get_mut(usize::from(copied))
                .ok_or(TrainingError::Player(copied))?;
            *position = copied;
            state.scalars.num_players += 1;
            copied += 1;
        }
        place -= 1;
    }
    Ok(())
}

/// The B team's eleven places filled by the position map `map` (see [`build_b_team`]).
fn place<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    map: &[u8; PLACES],
) -> Result<(), TrainingError> {
    let team = state.scalars.current_team_number;
    let mut mask: u32 = 0;
    for order in 0.. {
        for (spot, &group) in map.iter().enumerate() {
            if mask & (1 << spot) != 0 {
                continue;
            }
            let wanted = POSITION_ORDERS
                .get(usize::from(group))
                .and_then(|positions| positions.get(order))
                .copied()
                .ok_or(TrainingError::Halt(ORDER_RUN_OUT))?;
            if wanted.cast_signed() < 0 {
                return Err(TrainingError::Halt(ORDER_RUN_OUT));
            }
            let mut best: Option<(usize, (bool, i8))> = None;
            for candidate in (0..usize::from(state.scalars.num_players)).rev() {
                if candidate < u32::BITS as usize && mask & (1 << candidate) != 0 {
                    continue;
                }
                let place =
                    u16::try_from(candidate).map_err(|_| TrainingError::Halt(ORDER_RUN_OUT))?;
                let player = player_at(state, reader, team, place)
                    .map_err(|_| TrainingError::Player(place.to_le_bytes()[0]))?;
                let record = player_record(state, player).ok_or(TrainingError::Player(0))?;
                if record[player_at::POSITION_AND_FACE] >> POSITION_SHIFT != wanted {
                    continue;
                }
                let trial = Form::from(record[player_at::FORM].cast_signed()).on_trial();
                let price = record[player_at::PRICE].cast_signed();
                let better = match best {
                    None => price >= -1,
                    Some((_, (best_trial, best_price))) => {
                        if trial && !best_trial {
                            false
                        } else if !trial && best_trial {
                            true
                        } else {
                            best_price <= price
                        }
                    }
                };
                if better {
                    best = Some((candidate, (trial, price)));
                }
            }
            let Some((found, (_, price))) = best else {
                continue;
            };
            if price < 0 {
                continue;
            }
            state.scalars.player_positions.swap(found, spot);
            mask |= 1 << spot;
            if mask == ALL_PLACED {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// The training game's sides' names from the club's name `name` (`_teamAName`, `_teamBName`):
/// past 14 letters its end cut by two (its longest's by three) and marked, then ` A`; `B`'s
/// the same.
///
/// # Errors
///
/// [`TrainingError::Name`] for a name of no end within a side's 17 bytes (upstream writes past
/// them).
fn side_names(name: &[u8]) -> Result<SideNames, TrainingError> {
    let mut side = [0; TEAM_NAME_LEN];
    // Upstream copies the name to its end into a side's 17 bytes: past them, it writes past.
    let len = name
        .iter()
        .take(TEAM_NAME_LEN)
        .position(|&byte| byte == 0)
        .ok_or(TrainingError::Name)?;
    side[..len].copy_from_slice(&name[..len]);
    let mut end = len;
    if len > CUT_PAST {
        end -= if len == LONGEST { 3 } else { 2 };
        side[end] = CUT;
        end += 1;
    }
    side[end..end + SIDE_A.len()].copy_from_slice(&SIDE_A);
    side[end + SIDE_A.len()..].fill(0);
    let mut b = side;
    b[end + 1] = SIDE_B;
    Ok([side, b])
}

#[cfg(test)]
mod tests {
    use openswos_common::{ByteReader, Tactics};
    use openswos_tac_resource::TACTICS_RECORD_LEN;

    use super::*;
    use crate::match_stats::Game;
    use crate::roster::tests::{COUNTRY, career, numbering};
    use openswos_competition::team_pool::TeamPools;
    use openswos_sim::{CAREER_LINE_UP, RECORD_LEN};

    /// No team files: the B team reads the club and the menus' current team alone.
    struct NoFiles;

    impl TeamFiles for NoFiles {
        fn records(&self, _number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            None
        }

        fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
    }

    /// The session's table, each slot's ball out of play `preset` (its position map).
    fn table(preset: Tactics) -> Vec<TeamTactics> {
        let blank = [0; TACTICS_RECORD_LEN];
        (0..POSITION_MAPS.len())
            .map(|_| {
                let mut tactics =
                    TeamTactics::read(&mut ByteReader::new(&blank)).expect("a tactics record");
                tactics.ball_out_of_play = preset;
                tactics
            })
            .collect()
    }

    /// The B team of a club of all its places, placed by `preset`'s map: the state after and
    /// the sides' names.
    fn built(preset: Tactics) -> (CareerState, SideNames) {
        let mut state = career();
        let names = build(&mut state, preset).expect("built");
        (state, names)
    }

    /// The B team of `state`'s club, of all its places, placed by `preset`'s map.
    fn build(state: &mut CareerState, preset: Tactics) -> Result<SideNames, TrainingError> {
        state.scalars.career_num_players = u16::try_from(CAREER_LINE_UP).expect("32");
        let numbering = numbering(false);
        let reader = TeamReader {
            files: &NoFiles,
            numbering: &numbering,
            game: Game::Career,
            auto_advance: false,
        };
        let rules = StatusRules {
            mode: StatusMode::Injuries,
            training: true,
            no_injuries_cards: false,
        };
        build_b_team(state, (&reader, &table(preset)), &rules)
    }

    #[test]
    fn a_save_s_places_not_the_club_s_build_no_b_team() {
        let mut state = career();
        state
            .scalars
            .player_positions
            .truncate(usize::from(FIRST_RESERVE));
        let before = state.clone();
        assert_eq!(
            build(&mut state, Tactics::FourFourTwo),
            Err(TrainingError::Entries(usize::from(FIRST_RESERVE)))
        );
        state.scalars.career_num_players = before.scalars.career_num_players;
        assert_eq!(state, before, "left");
    }

    #[test]
    fn a_b_team_is_the_club_s_reserves_placed_by_its_tactics_map() {
        let (state, names) = built(Tactics::FourFourTwo);
        let scalars = &state.scalars;
        assert_eq!(
            usize::from(scalars.num_players),
            CAREER_LINE_UP - usize::from(FIRST_RESERVE),
            "the reserves"
        );
        assert_eq!(
            scalars.current_team_number,
            u16::from_be_bytes([COUNTRY, B_ORDINAL])
        );
        assert_eq!(
            state.teams.current[team_at::CONTROLS],
            TeamControls::Computer
        );
        assert_eq!(scalars.current_team_selected_player_position, NO_PLACE);
        let numbered: Vec<u8> = scalars.player_positions[..usize::from(NUMBERED)]
            .iter()
            .map(|&record| {
                state.teams.current
                    [team_at::PLAYERS + usize::from(record) * PLAYER_LEN + player_at::SHIRT]
            })
            .collect();
        assert_eq!(numbered, (1..=NUMBERED).collect::<Vec<_>>(), "1 to 13");
        assert_eq!(&names[0][..3], b" A\0", "an empty name's side A");
        assert_eq!(&names[1][..3], b" B\0");
        let (other, _) = built(Tactics::FiveFourOne);
        assert_ne!(
            other.scalars.player_positions, state.scalars.player_positions,
            "the map the ball out of play's"
        );
    }

    #[test]
    fn a_side_s_name_past_fourteen_letters_is_cut() {
        let name = |text: &[u8]| {
            let mut bytes = [0; TEAM_NAME_LEN];
            bytes[..text.len()].copy_from_slice(text);
            side_names(&bytes).expect("named")
        };
        assert_eq!(&name(b"FULHAM")[0][..9], b"FULHAM A\0");
        assert_eq!(&name(b"ABCDEFGHIJKLMNO")[1][..17], b"ABCDEFGHIJKLM. B\0");
        assert_eq!(&name(b"ABCDEFGHIJKLMNOP")[0][..17], b"ABCDEFGHIJKLM. A\0");
        assert_eq!(side_names(&[b'A'; TEAM_NAME_LEN]), Err(TrainingError::Name));
    }
}
