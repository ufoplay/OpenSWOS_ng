//! Where a record keeps each field, for the game logic that works on a record in place.
//!
//! [`Team`](crate::Team) and [`Player`](crate::Player) read and write a whole record; upstream's
//! C reads and writes single fields of one in memory, and so does the port of that C, at these
//! offsets.

use core::ops::Range;

/// The offsets of a team record's fields (upstream `struct TeamFile`, include/game_types.h).
pub mod team_at {
    use crate::team::TEAM_HEADER_LEN;

    /// Its file (`countryNumber`).
    pub const COUNTRY: usize = 0;

    /// Its place in its file (`teamOrdinal`).
    pub const ORDINAL: usize = 1;

    /// Its number across every file, a word (`globalTeamNumber`).
    pub const GLOBAL_NUMBER: usize = 2;

    /// Who controls it, a [`TeamControls`](crate::TeamControls)'s code (`teamControls`).
    pub const CONTROLS: usize = 4;

    /// Its name, of [`TEAM_NAME_LEN`](crate::TEAM_NAME_LEN) bytes (`teamName`).
    pub const NAME: usize = 5;

    /// Its [`MatchFlags`](crate::MatchFlags) (`andWith0xFE`).
    pub const MATCH_FLAGS: usize = 23;

    /// Its tactics (`tactics`).
    pub const TACTICS: usize = 24;

    /// Its division (`league`).
    pub const LEAGUE: usize = 25;

    /// Its coach's name, of [`COACH_NAME_LEN`](crate::COACH_NAME_LEN) bytes (`coachName`).
    pub const COACH_NAME: usize = 36;

    /// Its line-up, a player's index a place (`playerNumbers`).
    pub const LINE_UP: usize = 60;

    /// Its first player's record.
    pub const PLAYERS: usize = TEAM_HEADER_LEN;
}

/// The offsets of a player record's fields (upstream `struct PlayerFile`,
/// include/game_types.h).
pub mod player_at {
    use super::Range;
    use crate::player::PLAYER_NAME_LEN;

    /// His shirt's number (`shirtNumber`).
    pub const SHIRT: usize = 2;

    /// His name, of [`PLAYER_NAME_LEN`] bytes (`playerName`).
    pub const NAME: usize = 3;

    /// His name's bytes.
    pub const NAME_BYTES: Range<usize> = NAME..NAME + PLAYER_NAME_LEN;

    /// His position (bits 5-7), face (bits 3-4) and [`PlayerFlags`](crate::PlayerFlags)
    /// (`positionAndFace`).
    pub const POSITION_AND_FACE: usize = 26;

    /// His cards (bits 0-1), injury (bits 2-4) and status' bucket (bits 5-7)
    /// (`cardsInjuries`).
    pub const CARDS_AND_INJURIES: usize = 27;

    /// His price's step (`price`).
    pub const PRICE: usize = 32;

    /// His goals' first column (`goalStats`).
    pub const GOALS: usize = 33;

    /// The columns of his goals, a competition's each ([`GoalCounts`](crate::GoalCounts)).
    pub const GOAL_COLUMNS: usize = 4;

    /// His goals' bytes.
    pub const GOALS_BYTES: Range<usize> = GOALS..GOALS + GOAL_COLUMNS;

    /// His form (`form`).
    pub const FORM: usize = 37;
}

/// The bits of a player's cards-and-injuries byte ([`player_at::CARDS_AND_INJURIES`]; upstream
/// `CI_*`, src/career_status.c).
pub mod status_bits {
    /// His cards.
    pub const CARDS: u8 = 0b0000_0011;

    /// His injury.
    pub const INJURY: u8 = 0b0001_1100;

    /// His status' bucket.
    pub const BUCKET: u8 = 0b1110_0000;
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // fixed offsets into fixed-size test records
mod tests {
    use openswos_common::ByteReader;

    use super::{player_at, status_bits, team_at};
    use crate::{
        COACH_NAME_LEN, Division, GlobalTeamNumber, MatchFlags, PLAYER_RECORD_LEN, PlayerFlags,
        PriceId, TEAM_NAME_LEN, TEAM_RECORD_LEN, Team, TeamControls,
    };

    #[test]
    fn a_team_s_fields_are_where_its_record_reads_them() {
        let mut record = vec![0; TEAM_RECORD_LEN];
        record[team_at::COUNTRY] = 8;
        record[team_at::ORDINAL] = 3;
        record[team_at::GLOBAL_NUMBER + 1] = 200;
        record[team_at::CONTROLS] = TeamControls::Coach.into();
        record[team_at::NAME..team_at::NAME + TEAM_NAME_LEN].fill(b'N');
        record[team_at::MATCH_FLAGS] = MatchFlags::TRAINED.bits();
        record[team_at::TACTICS] = 5;
        record[team_at::LEAGUE] = 2;
        record[team_at::COACH_NAME..team_at::COACH_NAME + COACH_NAME_LEN].fill(b'C');
        record[team_at::LINE_UP + 15] = 9;
        record[team_at::PLAYERS + player_at::SHIRT] = 11;
        let team = Team::read(&mut ByteReader::new(&record)).expect("a record");
        assert_eq!(team.id.to_bytes(), [8, 3]);
        assert_eq!(team.global_number, GlobalTeamNumber(200));
        assert_eq!(team.runtime.controls, TeamControls::Coach);
        assert_eq!(team.name.text(), "N".repeat(TEAM_NAME_LEN));
        assert_eq!(team.runtime.match_flags, MatchFlags::TRAINED);
        assert_eq!(u8::from(team.tactics), 5);
        assert_eq!(team.division, Division(2));
        assert_eq!(team.coach.text(), "C".repeat(COACH_NAME_LEN));
        assert_eq!(team.player_order[15], 9);
        assert_eq!(team.players[0].shirt_number, 11);
    }

    #[test]
    fn a_status_byte_is_cards_an_injury_and_a_bucket() {
        let fields = [status_bits::CARDS, status_bits::INJURY, status_bits::BUCKET];
        assert_eq!(fields.iter().fold(0, |bits, field| bits ^ field), u8::MAX);
    }

    #[test]
    fn a_player_s_fields_are_where_his_record_reads_them() {
        let mut record = vec![0; TEAM_RECORD_LEN];
        let second = &mut record[team_at::PLAYERS + PLAYER_RECORD_LEN..];
        second[player_at::SHIRT] = 7;
        second[player_at::NAME_BYTES].fill(b'P');
        second[player_at::POSITION_AND_FACE] = PlayerFlags::ON_LOAN.bits();
        second[player_at::CARDS_AND_INJURIES] = 0x21;
        second[player_at::PRICE] = 40;
        second[player_at::GOALS_BYTES].copy_from_slice(&[1, 2, 3, 4]);
        second[player_at::FORM] = 12;
        let team = Team::read(&mut ByteReader::new(&record)).expect("a record");
        let player = team.players[1];
        assert_eq!(player.shirt_number, 7);
        assert_eq!(
            player.name.as_bytes(),
            &[b'P'; player_at::NAME_BYTES.end - player_at::NAME]
        );
        assert_eq!(player.runtime.flags, PlayerFlags::ON_LOAN);
        assert_eq!(player.runtime.cards_injuries, 0x21);
        assert_eq!(player.price, PriceId(40));
        assert_eq!(player.runtime.goals.league, 1);
        assert_eq!(player.runtime.goals.continental_cup, 4);
        assert_eq!(i8::from(player.runtime.form), 12);
    }
}
