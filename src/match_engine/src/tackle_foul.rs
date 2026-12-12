//! Tackles, fouls and cards (upstream src/tackle_foul.c). Today its leaves: a booking, a
//! sending-off, a player sent away.

use thiserror::Error;

mod tackles;

pub use tackles::*;

use super::portable::{Pointer, TeamSide};
use super::rules::MatchRules;
use super::sprites::SpriteId;
use super::state::MatchState;

/// A card's state after a booking, by the cards before it plus one, a player of no cards
/// before the match (`_cardAnimStatesNoFlag`).
const CARD_STATES_NO_FLAG: [i8; CARD_STATES] = [0, 1, 3, 3, 3];

/// See [`CARD_STATES_NO_FLAG`]: a player of cards before it (`_cardAnimStatesWithFlag`).
const CARD_STATES_WITH_FLAG: [i8; CARD_STATES] = [1, 2, 4, 4, 4];

/// The card states' table's entries.
const CARD_STATES: usize = 5;

/// A competition's card state: a yellow card.
const TRACK_YELLOW: i8 = 1;

/// A competition's card state: sent off.
const TRACK_SENT_OFF: i8 = 3;

/// The card shown: a yellow card (`CARD_YELLOW`).
const CARD_YELLOW: u16 = 1;

/// The card shown: a red card (`CARD_RED`).
const CARD_RED: u16 = 2;

/// The card shown: a second yellow (`CARD_SECOND_YELLOW`).
const CARD_SECOND_YELLOW: u16 = 3;

/// A team's statistics' word of its bookings (`TeamStatisticsData.bookings`).
pub(crate) const STATS_BOOKINGS: usize = 3;

/// A team's statistics' word of its sendings-off (`TeamStatisticsData.sendingsOff`).
pub(crate) const STATS_SENDINGS_OFF: usize = 4;

/// A team's statistics' word of its goal attempts (`TeamStatisticsData.goalAttempts`).
pub(crate) const STATS_GOAL_ATTEMPTS: usize = 5;

/// A team's players in its game record.
const TEAM_GAME_PLAYERS: usize = 16;

/// The cards a player sent off holds (`-1`).
const SENT_OFF_CARDS: i16 = -1;

/// Where a player sent away walks to: past the touchline (x).
const SENT_AWAY_X: i16 = -20;

/// See [`SENT_AWAY_X`]: the tunnel (y).
const SENT_AWAY_Y: i16 = 449;

/// No player marked (`markedPlayer`).
const NO_MARKED_PLAYER: i16 = -1;

/// The team number of the top team's statistics and quota (`teamNumber` 1).
const TEAM_ONE: i16 = 1;

/// A card decided: given, or the player not eligible (upstream's 0 and 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Card {
    /// Given.
    Given,
    /// Not eligible.
    NotEligible,
}

/// Why a card cannot be given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CardError {
    /// The player's ordinal is no place of his team's 16 (upstream reads past its game record).
    #[error("player ordinal {0} is no place of a team's 16")]
    NoPlace(i16),
    /// The team's game record or statistics pointer is not a team's (upstream reads through it).
    #[error("the team's records are not a team's")]
    NoTeam,
    /// The player's cards are past the card states' table (upstream reads past it).
    #[error("{0} cards are past the card states' table")]
    CardsPastTable(u16),
}

/// The team of `team`'s side's pointer.
fn side(pointer: Pointer<TeamSide>) -> Result<TeamSide, CardError> {
    match pointer {
        Pointer::To(side) => Ok(side),
        Pointer::Null | Pointer::Sentinel => Err(CardError::NoTeam),
    }
}

/// The place of the player of ordinal `ordinal` in his team's game record.
fn place(ordinal: i16) -> Result<usize, CardError> {
    let index = ordinal.cast_unsigned().wrapping_sub(1).cast_signed();
    usize::try_from(index)
        .ok()
        .filter(|&index| index < TEAM_GAME_PLAYERS)
        .ok_or(CardError::NoPlace(ordinal))
}

/// What a booking or sending-off reads of the state: the team's info's records.
struct Booked {
    /// The team's game record's side.
    game: TeamSide,
    /// The team's statistics' side.
    stats: TeamSide,
    /// The player's place in its game record.
    place: usize,
}

/// The records of `team` and `player`.
fn booked(state: &MatchState, player: SpriteId, team: TeamSide) -> Result<Booked, CardError> {
    let info = team_info(state, team);
    Ok(Booked {
        game: side(info.in_game_team)?,
        stats: side(info.team_stats)?,
        place: place(state.sprites[player].player_ordinal)?,
    })
}

/// The match info of team `team`.
fn team_info(state: &MatchState, team: TeamSide) -> &super::records::TeamInfo {
    match team {
        TeamSide::Top => &state.teams.top_team_data,
        TeamSide::Bottom => &state.teams.bottom_team_data,
    }
}

/// The injuries a team may still have, the top's or the bottom's.
fn allowed_injuries(state: &mut MatchState, team_one: bool) -> &mut u16 {
    if team_one {
        &mut state.bench.team1_num_allowed_injuries
    } else {
        &mut state.bench.team2_num_allowed_injuries
    }
}

/// A team's statistics.
fn stats(state: &mut MatchState, side: TeamSide) -> &mut [u16] {
    match side {
        TeamSide::Top => &mut state.teams.team1_stats_data,
        TeamSide::Bottom => &mut state.teams.team2_stats_data,
    }
}

/// Whether a human controls `team` (a player or a coach).
fn human(state: &MatchState, team: TeamSide) -> bool {
    let info = team_info(state, team);
    info.player_number != 0 || info.player_coach_number != 0
}

/// A player of `team` booked (upstream `TryBookingThePlayer`): nobody under the testers' rule;
/// the computer's sides only when it books them (or a competition's track, a player not booked
/// yet); a booked player only while his team may still lose a player. His card's state moves
/// by the table of his cards before the match (or a competition's track: yellow, then sent
/// off), the referee books him: a first yellow counted, a second yellow a sending-off.
///
/// # Errors
///
/// [`CardError`] when the player's ordinal, his team's records or his cards are past what
/// upstream reads (nothing changed).
pub fn try_booking_the_player(
    state: &mut MatchState,
    rules: &MatchRules,
    (player, team): (SpriteId, TeamSide),
) -> Result<Card, CardError> {
    if rules.no_injuries_cards {
        return Ok(Card::NotEligible);
    }
    let cards = state.sprites[player].cards.cast_unsigned();
    if !rules.cpu_cards && !human(state, team) && (rules.cards_track == 0 || cards != 0) {
        return Ok(Card::NotEligible);
    }
    let team_one = team_info(state, team).team_number == TEAM_ONE;
    if cards != 0 && *allowed_injuries(state, team_one) == 0 {
        return Ok(Card::NotEligible);
    }
    let record = booked(state, player, team)?;
    let next = usize::from(cards) + 1;
    let game = match record.game {
        TeamSide::Top => &mut state.teams.top_team_in_game,
        TeamSide::Bottom => &mut state.teams.bottom_team_in_game,
    };
    let info = &mut game.players[record.place];
    info.num_yellow_cards = if rules.cards_track == 0 {
        let table = if info.previous_cards == 0 {
            &CARD_STATES_NO_FLAG
        } else {
            &CARD_STATES_WITH_FLAG
        };
        *table.get(next).ok_or(CardError::CardsPastTable(cards))?
    } else if info.num_yellow_cards == 0 {
        TRACK_YELLOW
    } else {
        TRACK_SENT_OFF
    };
    let booked_cards = cards.wrapping_add(1);
    state.sprites[player].cards = booked_cards.cast_signed();
    state.unregistered.last_team_booked = Pointer::To(team);
    state.referee.booked_player = Pointer::To(player);
    state.referee.ref_timer = 0;
    if booked_cards == 2 {
        state.referee.which_card = CARD_SECOND_YELLOW;
        let stats = stats(state, record.stats);
        stats[STATS_BOOKINGS] = stats[STATS_BOOKINGS].wrapping_sub(1);
        stats[STATS_SENDINGS_OFF] = stats[STATS_SENDINGS_OFF].wrapping_add(1);
        let quota = allowed_injuries(state, team_one);
        *quota = quota.wrapping_sub(1);
    } else {
        state.referee.which_card = CARD_YELLOW;
        let stats = stats(state, record.stats);
        stats[STATS_BOOKINGS] = stats[STATS_BOOKINGS].wrapping_add(1);
    }
    Ok(Card::Given)
}

/// A player of `team` sent off (upstream `TrySendingOffThePlayer`): nobody under the testers'
/// rule; the computer's sides only when it books them; only while his team may still lose a
/// player. His card's state moves by the table (or a competition's track: sent off), the
/// referee shows him the red: a yellow before it no longer counted, the sending-off counted.
///
/// # Errors
///
/// As [`try_booking_the_player`].
pub fn try_sending_off_the_player(
    state: &mut MatchState,
    rules: &MatchRules,
    (player, team): (SpriteId, TeamSide),
) -> Result<Card, CardError> {
    if rules.no_injuries_cards || (!human(state, team) && !rules.cpu_cards) {
        return Ok(Card::NotEligible);
    }
    let team_one = team_info(state, team).team_number == TEAM_ONE;
    if *allowed_injuries(state, team_one) == 0 {
        return Ok(Card::NotEligible);
    }
    let record = booked(state, player, team)?;
    let cards = state.sprites[player].cards.cast_unsigned();
    let game = match record.game {
        TeamSide::Top => &mut state.teams.top_team_in_game,
        TeamSide::Bottom => &mut state.teams.bottom_team_in_game,
    };
    let info = &mut game.players[record.place];
    info.num_yellow_cards = if rules.cards_track == 0 {
        let table = if info.previous_cards == 0 {
            &CARD_STATES_NO_FLAG
        } else {
            &CARD_STATES_WITH_FLAG
        };
        // Faithful to the original: the card's state is read at the cards XOR 1, plus 3.
        let at = usize::from(cards ^ 1) + 3;
        *table.get(at).ok_or(CardError::CardsPastTable(cards))?
    } else {
        TRACK_SENT_OFF
    };
    state.unregistered.last_team_booked = Pointer::To(team);
    state.referee.booked_player = Pointer::To(player);
    state.referee.ref_timer = 0;
    state.referee.which_card = CARD_RED;
    let stats = stats(state, record.stats);
    if cards == 1 {
        stats[STATS_BOOKINGS] = stats[STATS_BOOKINGS].wrapping_sub(1);
    }
    stats[STATS_SENDINGS_OFF] = stats[STATS_SENDINGS_OFF].wrapping_add(1);
    let quota = allowed_injuries(state, team_one);
    *quota = quota.wrapping_sub(1);
    Ok(Card::Given)
}

/// A player of `team` sent away (upstream `SendPlayerAway`): his team's mark taken off him, his
/// cards a sending-off's, walking off to the tunnel.
///
/// # Errors
///
/// [`CardError::NoTeam`] when his team's game record is not a team's (nothing changed).
pub fn send_player_away(
    state: &mut MatchState,
    (player, team): (SpriteId, TeamSide),
) -> Result<(), CardError> {
    let game = side(team_info(state, team).in_game_team)?;
    let ordinal = state.sprites[player]
        .player_ordinal
        .cast_unsigned()
        .wrapping_sub(1)
        .cast_signed();
    let game = match game {
        TeamSide::Top => &mut state.teams.top_team_in_game,
        TeamSide::Bottom => &mut state.teams.bottom_team_in_game,
    };
    if ordinal == game.marked_player {
        game.marked_player = NO_MARKED_PLAYER;
    }
    let sprite = &mut state.sprites[player];
    sprite.cards = SENT_OFF_CARDS;
    sprite.sent_away = 1;
    sprite.dest_x = SENT_AWAY_X;
    sprite.dest_y = SENT_AWAY_Y;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state whose top team is human, its records the top's, the goalkeeper of ordinal 1
    /// booked `cards` times, `quota` injuries allowed.
    fn state(cards: i16, quota: u16) -> MatchState {
        let mut state = MatchState::default();
        let info = &mut state.teams.top_team_data;
        info.player_number = 1;
        info.team_number = TEAM_ONE;
        info.in_game_team = Pointer::To(TeamSide::Top);
        info.team_stats = Pointer::To(TeamSide::Top);
        state.sprites[SpriteId::Goalie1].player_ordinal = 1;
        state.sprites[SpriteId::Goalie1].cards = cards;
        state.bench.team1_num_allowed_injuries = quota;
        state
    }

    const GOALIE: (SpriteId, TeamSide) = (SpriteId::Goalie1, TeamSide::Top);

    #[test]
    fn a_first_yellow_then_a_second_send_a_player_off() {
        let rules = MatchRules::default();
        let mut state = state(0, 2);
        assert_eq!(
            try_booking_the_player(&mut state, &rules, GOALIE),
            Ok(Card::Given)
        );
        assert_eq!(state.teams.top_team_in_game.players[0].num_yellow_cards, 1);
        assert_eq!(state.referee.which_card, CARD_YELLOW);
        assert_eq!(state.teams.team1_stats_data[STATS_BOOKINGS], 1);
        assert_eq!(
            state.unregistered.last_team_booked,
            Pointer::To(TeamSide::Top)
        );
        assert_eq!(state.referee.booked_player, Pointer::To(SpriteId::Goalie1));
        assert_eq!(
            try_booking_the_player(&mut state, &rules, GOALIE),
            Ok(Card::Given)
        );
        assert_eq!(state.teams.top_team_in_game.players[0].num_yellow_cards, 3);
        assert_eq!(state.referee.which_card, CARD_SECOND_YELLOW);
        assert_eq!(
            [STATS_BOOKINGS, STATS_SENDINGS_OFF].map(|word| state.teams.team1_stats_data[word]),
            [0, 1]
        );
        assert_eq!(state.bench.team1_num_allowed_injuries, 1);
    }

    #[test]
    fn a_booking_needs_a_human_side_or_the_computer_s_cards_and_a_quota() {
        let mut state = state(1, 0);
        let computer = &mut state.teams.top_team_data;
        computer.player_number = 0;
        let rules = MatchRules::default();
        assert_eq!(
            try_booking_the_player(&mut state, &rules, GOALIE),
            Ok(Card::NotEligible)
        );
        let tracked = MatchRules {
            cards_track: 1,
            ..rules
        };
        assert_eq!(
            try_booking_the_player(&mut state, &tracked, GOALIE),
            Ok(Card::NotEligible),
            "a competition's track books the computer's unbooked only"
        );
        let cpu = MatchRules {
            cpu_cards: true,
            ..rules
        };
        assert_eq!(
            try_booking_the_player(&mut state, &cpu, GOALIE),
            Ok(Card::NotEligible),
            "booked, no quota"
        );
        let testers = MatchRules {
            no_injuries_cards: true,
            ..cpu
        };
        assert_eq!(
            try_booking_the_player(&mut state, &testers, GOALIE),
            Ok(Card::NotEligible)
        );
        state.sprites[SpriteId::Goalie1].cards = 0;
        assert_eq!(
            try_booking_the_player(&mut state, &tracked, GOALIE),
            Ok(Card::Given)
        );
        assert_eq!(
            state.teams.top_team_in_game.players[0].num_yellow_cards,
            TRACK_YELLOW
        );
    }

    #[test]
    fn a_booking_past_upstream_s_tables_is_refused() {
        let rules = MatchRules::default();
        let mut state = state(4, 1);
        assert_eq!(
            try_booking_the_player(&mut state, &rules, GOALIE),
            Err(CardError::CardsPastTable(4))
        );
        state.sprites[SpriteId::Goalie1].cards = 0;
        state.sprites[SpriteId::Goalie1].player_ordinal = 17;
        assert_eq!(
            try_booking_the_player(&mut state, &rules, GOALIE),
            Err(CardError::NoPlace(17))
        );
        state.sprites[SpriteId::Goalie1].player_ordinal = 0;
        assert_eq!(
            try_booking_the_player(&mut state, &rules, GOALIE),
            Err(CardError::NoPlace(0))
        );
        state.teams.top_team_data.team_stats = Pointer::Null;
        state.sprites[SpriteId::Goalie1].player_ordinal = 1;
        assert_eq!(
            try_booking_the_player(&mut state, &rules, GOALIE),
            Err(CardError::NoTeam)
        );
    }

    #[test]
    fn a_straight_red_after_a_yellow_counts_one_sending_off() {
        let rules = MatchRules::default();
        let mut state = state(1, 1);
        state.teams.team1_stats_data[STATS_BOOKINGS] = 1;
        state.teams.top_team_in_game.players[0].previous_cards = 1;
        assert_eq!(
            try_sending_off_the_player(&mut state, &rules, GOALIE),
            Ok(Card::Given)
        );
        assert_eq!(
            state.teams.top_team_in_game.players[0].num_yellow_cards, 4,
            "the table's 0 ^ 1 + 3"
        );
        assert_eq!(state.referee.which_card, CARD_RED);
        assert_eq!(
            [STATS_BOOKINGS, STATS_SENDINGS_OFF].map(|word| state.teams.team1_stats_data[word]),
            [0, 1]
        );
        assert_eq!(state.bench.team1_num_allowed_injuries, 0);
        assert_eq!(
            try_sending_off_the_player(&mut state, &rules, GOALIE),
            Ok(Card::NotEligible)
        );
        let mut past = self::state(2, 1);
        assert_eq!(
            try_sending_off_the_player(&mut past, &rules, GOALIE),
            Err(CardError::CardsPastTable(2))
        );
    }

    #[test]
    fn a_player_sent_away_walks_to_the_tunnel_his_mark_off() {
        let mut state = state(0, 1);
        state.teams.top_team_in_game.marked_player = 0;
        assert_eq!(send_player_away(&mut state, GOALIE), Ok(()));
        let goalie = &state.sprites[SpriteId::Goalie1];
        assert_eq!(
            (goalie.cards, goalie.sent_away, goalie.dest_x, goalie.dest_y),
            (-1, 1, -20, 449)
        );
        assert_eq!(state.teams.top_team_in_game.marked_player, NO_MARKED_PLAYER);
        state.teams.top_team_data.in_game_team = Pointer::Sentinel;
        assert_eq!(send_player_away(&mut state, GOALIE), Err(CardError::NoTeam));
    }
}
