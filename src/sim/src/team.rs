//! A team in a match (docs/PLAN.md M5 #8a): upstream's team record as a match reads and writes
//! it (`TeamFileEx`, include/game_types.h: a 76-byte `TeamFile` header, then each player's
//! 38-byte `PlayerFile`), held as its image, each field a typed accessor at its offset, as
//! [`RunningCompetition`](openswos_competition::running::RunningCompetition) is: an index past an
//! array's end reaches the bytes after it, as the C does. A selected team's record is 684 bytes
//! (16 players); the career club's 1,292 (its 16 reserves after them), and its line-up is its
//! own (`_currentMatchPlayers`), not its record's; a world's club in a match with a long bench as
//! many, its players past its 16 after them ([`MatchTeam::squad`]).

use openswos_common::{ByteWriter, Position};
use openswos_team_resource::layout::{player_at, team_at};
use openswos_team_resource::{
    PLAYER_RECORD_LEN, PLAYERS_PER_TEAM, TEAM_HEADER_LEN, TEAM_RECORD_LEN, Team, position_of,
};

use openswos_common::image::Field;
use openswos_common::{image_arrays, image_fields};

/// The bytes of a selected team's record (`sizeof(TeamFileEx)`).
pub const RECORD_LEN: usize = TEAM_RECORD_LEN;

/// The bytes of the career club's record (`CAREER_TEAM_BUF_SIZE`: its 16 reserves after the
/// record's players).
pub const CAREER_RECORD_LEN: usize = RECORD_LEN + PLAYER_LEN * PLAYERS;

/// The players a selected team's record holds.
pub const PLAYERS: usize = PLAYERS_PER_TEAM;

/// The places of the career club's line-up (`_currentMatchPlayers[32]`).
pub const CAREER_LINE_UP: usize = 32;

/// The players a world's club holds at most, its 16 and those past them a long bench reaches
/// (src/squad_extras.c `16 + SQX_MAX`).
const SQUAD_PLAYERS: usize = 30;

/// The offset of the first player's record (`sizeof(TeamFile)`).
const PLAYERS_OFFSET: usize = TEAM_HEADER_LEN;

/// The bytes of a player's record (`PLAYERFILE_SIZE`).
pub const PLAYER_LEN: usize = PLAYER_RECORD_LEN;

/// The career club's line-up (upstream `_currentMatchPlayers`, `_careerNumPlayers`): each place
/// the player record it fields, how many it holds, and what its reserves' form comes back to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CareerLineUp {
    /// Each place's player record.
    pub order: [u8; CAREER_LINE_UP],
    /// The players the club holds.
    pub players: u16,
    /// Each record's form modifier (`_playerFormModifiers`): a trialist's or a reserve's form
    /// once he is in form ([`form_after_match`](super::form_after_match)).
    pub form_modifiers: [u8; CAREER_LINE_UP],
}

/// Generates an indexed getter and setter for each field of a player's record, by the record's
/// slot: a slot past the team's records reaches the bytes after them.
macro_rules! player_fields {
    ($($(#[$doc:meta])* $get:ident, $set:ident: $ty:ty = $offset:literal;)*) => {
        $(
            $(#[$doc])*
            ///
            /// # Panics
            ///
            /// When `slot` reaches past the image.
            #[must_use]
            pub fn $get(&self, slot: usize) -> $ty {
                self.get(PLAYERS_OFFSET + slot * PLAYER_LEN + $offset)
            }

            $(#[$doc])*
            ///
            /// # Panics
            ///
            /// When `slot` reaches past the image.
            pub fn $set(&mut self, slot: usize, value: $ty) {
                self.set(PLAYERS_OFFSET + slot * PLAYER_LEN + $offset, value);
            }
        )*
    };
}

/// A team in a match: upstream's image of its record, read and written field by field.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MatchTeam {
    /// The image: a selected team's record, or the career club's.
    image: Box<[u8]>,
    /// The career club's line-up: none for a selected team.
    career: Option<CareerLineUp>,
}

impl MatchTeam {
    /// The selected team `image` holds.
    #[must_use]
    pub fn selected(image: &[u8; RECORD_LEN]) -> Self {
        Self {
            image: Box::new(*image),
            career: None,
        }
    }

    /// The selected team `team`: its record as a team file holds it, its global number in the
    /// host's order, as upstream loads it (src/teams.c).
    #[must_use]
    pub fn from_team(team: &Team) -> Self {
        let mut writer = ByteWriter::with_capacity(RECORD_LEN);
        team.write(&mut writer);
        let image: [u8; RECORD_LEN] = writer
            .into_bytes()
            .try_into()
            .expect("a team record's bytes");
        let mut selected = Self::selected(&image);
        selected.set_global_number(team.global_number.0);
        selected
    }

    /// A world's club `image` holds with its players past its 16 after its record's (a long
    /// bench's: src/squad_extras.c `SquadExtras_BenchRecord`'s, the session's kept copy),
    /// fielding its record's line-up; a player it does not have of no name.
    #[must_use]
    pub fn squad(image: &[u8; CAREER_RECORD_LEN]) -> Self {
        Self {
            image: Box::new(*image),
            career: None,
        }
    }

    /// Whether record `slot` past the 16 is a world club's player a long bench reaches
    /// (`SquadExtras_BenchRecord`): a squad's ([`Self::squad`]) up to its 30, of a name.
    #[must_use]
    pub fn holds_extra(&self, slot: usize) -> bool {
        self.career.is_none()
            && (PLAYERS..SQUAD_PLAYERS).contains(&slot)
            && slot < self.records()
            && self.name_byte(slot, 0) != 0
    }

    /// The career club `image` holds, fielding `line_up`.
    #[must_use]
    pub fn career(image: &[u8; CAREER_RECORD_LEN], line_up: CareerLineUp) -> Self {
        Self {
            image: Box::new(*image),
            career: Some(line_up),
        }
    }

    /// Its image.
    #[must_use]
    pub fn image(&self) -> &[u8] {
        &self.image
    }

    /// The career club's line-up: none for a selected team.
    #[must_use]
    pub fn career_line_up(&self) -> Option<&CareerLineUp> {
        self.career.as_ref()
    }

    /// Whether it is the career club (upstream compares the team's address with `_careerTeam`).
    #[must_use]
    pub fn is_career(&self) -> bool {
        self.career.is_some()
    }

    /// Its team's number, its file first (`countryNumber`, `teamOrdinal`: `PACK_BE_U16`).
    #[must_use]
    pub fn number(&self) -> u16 {
        u16::from_be_bytes([self.country(), self.ordinal()])
    }

    /// Whether it is the copy of the career team a competition plays with, the career team's
    /// number `copy` (upstream src/teams.c `CareerTeam_Is` past its pointer test: a national
    /// team is its file's record in its competitions, its players and their order the career
    /// team's): a selected team of that number.
    #[must_use]
    pub(crate) fn plays_as_career(&self, copy: Option<u16>) -> bool {
        !self.is_career() && copy == Some(self.number())
    }

    /// The player records its image holds.
    #[must_use]
    pub fn records(&self) -> usize {
        (self.image.len() - PLAYERS_OFFSET) / PLAYER_LEN
    }

    /// The record line-up place `place` fields (`playerNumbers`, the career club's
    /// `_currentMatchPlayers`), as the signed byte upstream reads: `None` past the line-up (the
    /// career club's 32; a selected team's within its image).
    #[must_use]
    pub fn line_up(&self, place: usize) -> Option<i8> {
        match &self.career {
            Some(line_up) => line_up.order.get(place).map(|&slot| slot.cast_signed()),
            None => (team_at::LINE_UP + place < self.image.len())
                .then(|| self.player_number(place).cast_signed()),
        }
    }

    /// The value at `offset`.
    fn get<T: Field>(&self, offset: usize) -> T {
        T::decode(&self.image[offset..offset + T::LEN])
    }

    /// Writes `value` at `offset`.
    fn set<T: Field>(&mut self, offset: usize, value: T) {
        value.encode(&mut self.image[offset..offset + T::LEN]);
    }

    image_fields! {
        /// The team file's country (`countryNumber`).
        country, set_country: u8 = 0;
        /// Its place in the file (`teamOrdinal`).
        ordinal, set_ordinal: u8 = 1;
        /// Its number among all the teams (`globalTeamNumber`).
        global_number, set_global_number: i16 = 2;
        /// Who controls it (`teamControls`: 1 the computer).
        controls, set_controls: u8 = 4;
        /// The goals it scored against itself in a simulated match (`writesZeroHere`).
        own_goals, set_own_goals: u8 = 22;
        /// A match's flags (`andWith0xFE`: bit 0 cleared before a simulated result).
        match_flags, set_match_flags: u8 = 23;
        /// Its tactics, by their place in the session's table (`tactics`).
        tactics, set_tactics: u8 = 24;
        /// Its division (`league`).
        league, set_league: u8 = 25;
        /// 1 when its players' match values must be reckoned again, 0 when they are kept
        /// (`playerValuesDirty`).
        values_dirty, set_values_dirty: u8 = 59;
    }

    image_arrays! {
        /// The record each line-up place fields (`playerNumbers[16]`).
        player_number, set_player_number: u8 = team_at::LINE_UP;
    }

    player_fields! {
        /// A player's nationality (`nationality`).
        nationality, set_nationality: i8 = 0;
        /// A player's match value, as last reckoned (`cachedMatchValue`).
        match_value, set_match_value: i8 = 1;
        /// A player's shirt number (`shirtNumber`).
        shirt, set_shirt: i8 = 2;
        /// A player's position (bits 7-5: 0 the goalkeeper to 7 the striker), looks (bits 4-3)
        /// and flags (bit 1 on loan) (`positionAndFace`).
        position_and_face, set_position_and_face: u8 = 26;
        /// A player's cards (bits 1-0), injuries (bits 4-2) and status bucket (bits 7-5)
        /// (`cardsInjuries`).
        cards_injuries, set_cards_injuries: u8 = 27;
        /// A player's passing, in the low nibble (`passing`).
        passing, set_passing: u8 = 28;
        /// A player's shooting power and heading, a nibble each (`velocityHeading`).
        velocity_heading, set_velocity_heading: u8 = 29;
        /// A player's tackling and ball control, a nibble each (`tacklingControl`).
        tackling_control, set_tackling_control: u8 = 30;
        /// A player's speed and finishing, a nibble each (`speedFinishing`).
        speed_finishing, set_speed_finishing: u8 = 31;
        /// A player's price, by its step (`price`).
        price, set_price: i8 = 32;
        /// A player's form (`form`).
        form, set_form: i8 = 37;
    }

    /// The position of the player of record `slot`.
    ///
    /// # Panics
    ///
    /// When `slot` reaches past the image.
    #[must_use]
    pub fn position(&self, slot: usize) -> Position {
        position_of(self.position_and_face(slot))
    }

    /// Byte `at` of a player's name (`playerName[23]`: a byte past the name reaches the bytes
    /// after it).
    ///
    /// # Panics
    ///
    /// When the byte reaches past the image.
    #[must_use]
    pub fn name_byte(&self, slot: usize, at: usize) -> u8 {
        self.get(PLAYERS_OFFSET + slot * PLAYER_LEN + player_at::NAME + at)
    }

    /// Sets byte `at` of a player's name.
    ///
    /// # Panics
    ///
    /// When the byte reaches past the image.
    pub fn set_name_byte(&mut self, slot: usize, at: usize, byte: u8) {
        self.set(
            PLAYERS_OFFSET + slot * PLAYER_LEN + player_at::NAME + at,
            byte,
        );
    }

    /// A player's goals in competition column `column` (`goalStats[4]`: a column past the four
    /// reaches the bytes after them).
    ///
    /// # Panics
    ///
    /// When the goals reach past the image.
    #[must_use]
    pub fn goals(&self, slot: usize, column: usize) -> u8 {
        self.get(PLAYERS_OFFSET + slot * PLAYER_LEN + player_at::GOALS + column)
    }

    /// Whether a player's goals in competition column `column` lie within the image.
    #[must_use]
    pub fn has_goals(&self, slot: usize, column: usize) -> bool {
        PLAYERS_OFFSET + slot * PLAYER_LEN + player_at::GOALS + column < self.image.len()
    }

    /// Sets a player's goals in competition column `column`.
    ///
    /// # Panics
    ///
    /// When the goals reach past the image.
    pub fn set_goals(&mut self, slot: usize, column: usize, goals: u8) {
        self.set(
            PLAYERS_OFFSET + slot * PLAYER_LEN + player_at::GOALS + column,
            goals,
        );
    }

    /// A player's four skill bytes (passing, shooting power and heading, tackling and control,
    /// speed and finishing), in their order.
    #[must_use]
    pub fn skills(&self, slot: usize) -> [u8; 4] {
        [
            self.passing(slot),
            self.velocity_heading(slot),
            self.tackling_control(slot),
            self.speed_finishing(slot),
        ]
    }

    /// Sets a player's four skill bytes, in [`Self::skills`]' order.
    ///
    /// # Panics
    ///
    /// When the skills reach past the image.
    pub fn set_skills(&mut self, slot: usize, skills: [u8; 4]) {
        let [passing, velocity_heading, tackling_control, speed_finishing] = skills;
        self.set_passing(slot, passing);
        self.set_velocity_heading(slot, velocity_heading);
        self.set_tackling_control(slot, tackling_control);
        self.set_speed_finishing(slot, speed_finishing);
    }
}

/// The number of the team of `record`, its first word (big-endian: its file, its ordinal).
///
/// # Panics
///
/// For fewer bytes than a word.
#[must_use]
pub fn record_number(record: impl AsRef<[u8]>) -> u16 {
    let number = record.as_ref().first_chunk();
    u16::from_be_bytes(*number.expect("a record's number"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An image whose byte `n` is `n` modulo 251.
    fn image<const N: usize>() -> [u8; N] {
        std::array::from_fn(|index| u8::try_from(index % 251).expect("a byte"))
    }

    #[test]
    fn a_record_s_number_is_its_first_word() {
        assert_eq!(record_number([0x14, 0x07, 0xFF]), 0x1407);
    }

    #[test]
    fn a_selected_team_of_the_career_s_number_plays_as_its_copy() {
        let mut team = MatchTeam::selected(&[0; RECORD_LEN]);
        team.set_country(0x50);
        team.set_ordinal(4);
        assert_eq!(team.number(), 0x5004);
        assert!(team.plays_as_career(Some(0x5004)));
        assert!(!team.plays_as_career(Some(0x5005)));
        assert!(!team.plays_as_career(None));
        let line_up = CareerLineUp {
            order: [0; CAREER_LINE_UP],
            players: 0,
            form_modifiers: [0; CAREER_LINE_UP],
        };
        let mut career = MatchTeam::career(&[0; CAREER_RECORD_LEN], line_up);
        career.set_country(0x50);
        career.set_ordinal(4);
        assert!(
            !career.plays_as_career(Some(0x5004)),
            "the career team itself"
        );
    }

    #[test]
    fn the_fields_are_at_their_offsets() {
        let team = MatchTeam::selected(&image::<RECORD_LEN>());
        assert_eq!((team.country(), team.ordinal()), (0, 1));
        assert_eq!(team.global_number(), i16::from_le_bytes([2, 3]));
        assert_eq!((team.tactics(), team.values_dirty()), (24, 59));
        assert_eq!(team.player_number(0), 60);
        // The second player's record starts at 76 + 38.
        assert_eq!(team.match_value(1), 115);
        assert_eq!(team.position_and_face(1), 140);
        assert_eq!(team.skills(1), [142, 143, 144, 145]);
        assert_eq!(team.goals(1, 3), 150);
        assert_eq!((team.name_byte(1, 0), team.name_byte(1, 10)), (117, 127));
        assert_eq!(team.records(), PLAYERS);
        assert!(!team.is_career());
    }

    #[test]
    fn an_index_past_an_array_reaches_the_next_field() {
        let mut team = MatchTeam::selected(&[0; RECORD_LEN]);
        // Line-up place 16 is past `playerNumbers[16]`: the first player's nationality.
        team.set_player_number(16, 0xF0);
        assert_eq!(team.nationality(0), -16);
        assert_eq!(team.line_up(16), Some(-16));
        // Goal column 4 is past `goalStats[4]`: the player's form.
        team.set_goals(0, 4, 9);
        assert_eq!(team.form(0), 9);
        assert_eq!(team.line_up(RECORD_LEN), None);
    }

    #[test]
    fn a_name_s_bytes_and_the_skills_are_set_in_place() {
        let mut team = MatchTeam::selected(&image::<RECORD_LEN>());
        team.set_name_byte(1, 0, b'A');
        team.set_name_byte(1, 22, 0);
        team.set_skills(1, [1, 2, 3, 4]);
        assert_eq!((team.name_byte(1, 0), team.name_byte(1, 22)), (b'A', 0));
        // The name's neighbours, and the skills' (the face before them, the price after).
        assert_eq!((team.shirt(1), team.name_byte(1, 1)), (116, 118));
        assert_eq!(team.skills(1), [1, 2, 3, 4]);
        assert_eq!(
            (team.cards_injuries(1), team.price(1)),
            (141, 146_u8.cast_signed())
        );
    }

    #[test]
    fn a_squad_reaches_its_named_players_past_its_16_up_to_its_30() {
        let mut image = [0; CAREER_RECORD_LEN];
        for slot in [0, 16, 29, 30] {
            image[PLAYERS_OFFSET + slot * PLAYER_LEN + player_at::NAME] = b'A';
        }
        let squad = MatchTeam::squad(&image);
        assert!(!squad.is_career());
        assert_eq!(squad.records(), 2 * PLAYERS);
        assert!(squad.holds_extra(16) && squad.holds_extra(29));
        assert!(!squad.holds_extra(0), "one of its 16");
        assert!(!squad.holds_extra(17), "one of no name");
        assert!(!squad.holds_extra(30), "past its 30");
        let selected = MatchTeam::selected(&[b'A'; RECORD_LEN]);
        assert!(!selected.holds_extra(16), "a selected team's 16 only");
        let career = MatchTeam::career(
            &image,
            CareerLineUp {
                order: [0; CAREER_LINE_UP],
                players: 30,
                form_modifiers: [0; CAREER_LINE_UP],
            },
        );
        assert!(!career.holds_extra(16), "the career club's are its own");
    }

    #[test]
    fn the_career_club_fields_its_own_line_up_and_its_reserves() {
        let mut order = [0; CAREER_LINE_UP];
        order[0] = 20;
        let team = MatchTeam::career(
            &image::<CAREER_RECORD_LEN>(),
            CareerLineUp {
                order,
                players: 21,
                form_modifiers: [0; CAREER_LINE_UP],
            },
        );
        assert!(team.is_career());
        assert_eq!(team.records(), 2 * PLAYERS);
        assert_eq!(team.line_up(0), Some(20));
        assert_eq!(team.line_up(CAREER_LINE_UP), None);
        assert_eq!(
            team.career_line_up().map(|line_up| line_up.players),
            Some(21)
        );
    }
}
