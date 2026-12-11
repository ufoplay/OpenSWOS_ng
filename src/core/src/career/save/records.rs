//! The career's records as the save writes them through their typed fields (upstream
//! src/save_format_json.c `emit_team_file_ex_body`, `emit_player_file_body`,
//! `emit_market_player_body`, `s_transfer_offer_fields`, `s_job_offer_fields`), and back as its
//! loader reads them: a team, a player, a foreign market's player, a club's offer for the
//! manager's players, a job offer.

use thiserror::Error;

use openswos_career_save_resource::{
    JOB_OFFER_TEAM_NAME_LEN, JobOffer, MarketPlayer, SavePlayer, SaveTeam, TransferOffer,
};
use openswos_common::{ByteReader, ByteWriter, ReadError};
use openswos_team_resource::{GlobalTeamNumber, PLAYER_RECORD_LEN, Player, RecordError, Team};

use crate::career::state::{JOB_OFFER_LEN, MARKET_PLAYER_LEN, TRANSFER_OFFER_LEN};
use crate::match_engine::kit_variants::normalise_team;
use crate::sim::RECORD_LEN;

/// A team record's global number (`globalTeamNumber`): the host's word, at its offset.
const GLOBAL_AT: usize = 2;

/// A foreign market's record's fields' offsets: past its team (`teamId`), the player's place
/// in it (`playerOrdinal`), the header's last byte (`padding`), the player.
const MARKET_ORDINAL_AT: usize = 2;

/// See [`MARKET_ORDINAL_AT`].
const MARKET_PADDING_AT: usize = 3;

/// See [`MARKET_ORDINAL_AT`].
const MARKET_PLAYER_AT: usize = 4;

/// A transfer offer's fields' offsets (`TransferOfferEntry`): the team offering, the players
/// (four signed bytes), the amount, the two improved amounts, the lifespan, the seen flag.
const OFFER_PLAYERS_AT: usize = 2;

/// See [`OFFER_PLAYERS_AT`].
const OFFER_AMOUNT_AT: usize = 6;

/// See [`OFFER_PLAYERS_AT`].
const OFFER_STEP1_AT: usize = 8;

/// See [`OFFER_PLAYERS_AT`].
const OFFER_STEP2_AT: usize = 10;

/// See [`OFFER_PLAYERS_AT`].
const OFFER_LIFESPAN_AT: usize = 12;

/// See [`OFFER_PLAYERS_AT`].
const OFFER_SEEN_AT: usize = 13;

/// A job offer's fields' offsets (`JobOffer`): the team, its name, the amount, the record's
/// last word.
const JOB_NAME_AT: usize = 2;

/// See [`JOB_NAME_AT`].
const JOB_AMOUNT_AT: usize = JOB_NAME_AT + JOB_OFFER_TEAM_NAME_LEN;

/// See [`JOB_NAME_AT`].
const JOB_RESERVED_AT: usize = JOB_AMOUNT_AT + 4;

/// Why a record is none of the save's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SaveRecordError {
    /// A team record of no team's codes.
    #[error(transparent)]
    Team(#[from] RecordError),
    /// A player record of no player's codes.
    #[error(transparent)]
    Player(#[from] ReadError),
}

/// The host's word at `at` of `bytes`.
fn word(bytes: &[u8], at: usize) -> [u8; 2] {
    [bytes[at], bytes[at + 1]]
}

/// Team `record` as the save writes it (`emit_team_file_ex_body`): its fields, each kit byte its
/// base and its variant (`KitColour_Base`, `KitColour_Var`; a shirt type's `KitPattern_Base`,
/// `KitPattern_Ext`: the legacy purple written as its variant), its global number the host's word.
///
/// # Errors
///
/// [`SaveRecordError::Team`] for a record of no team's codes.
pub fn save_team(record: &[u8; RECORD_LEN]) -> Result<SaveTeam, SaveRecordError> {
    let mut written = *record;
    normalise_team(&mut written);
    let mut team = Team::read(&mut ByteReader::new(&written))?;
    team.global_number = GlobalTeamNumber(i16::from_le_bytes(word(record, GLOBAL_AT)));
    Ok(SaveTeam(team))
}

/// The record of saved team `team` (the loader's), its global number the host's word.
#[must_use]
pub fn team_record(team: &SaveTeam) -> [u8; RECORD_LEN] {
    let mut writer = ByteWriter::with_capacity(RECORD_LEN);
    team.0.write(&mut writer);
    let mut record: [u8; RECORD_LEN] = writer
        .into_bytes()
        .try_into()
        .expect("a team record's bytes");
    record[GLOBAL_AT..GLOBAL_AT + 2].copy_from_slice(&team.0.global_number.0.to_le_bytes());
    record
}

/// Player `record` as the save writes it (`emit_player_file_body`).
///
/// # Errors
///
/// [`SaveRecordError::Player`] for a record of no player's codes.
pub fn save_player(record: &[u8; PLAYER_RECORD_LEN]) -> Result<SavePlayer, SaveRecordError> {
    Ok(SavePlayer(Player::read(&mut ByteReader::new(record))?))
}

/// The record of saved player `player`.
#[must_use]
pub fn player_record(player: &SavePlayer) -> [u8; PLAYER_RECORD_LEN] {
    let mut writer = ByteWriter::with_capacity(PLAYER_RECORD_LEN);
    player.0.write(&mut writer);
    writer
        .into_bytes()
        .try_into()
        .expect("a player record's bytes")
}

/// Foreign market's `record` as the save writes it (`emit_market_player_body`): its header,
/// its player.
///
/// # Errors
///
/// [`SaveRecordError::Player`] for a player of no player's codes.
pub fn market_player(record: &[u8; MARKET_PLAYER_LEN]) -> Result<MarketPlayer, SaveRecordError> {
    let (_, player) = record.split_at(MARKET_PLAYER_AT);
    let player: &[u8; PLAYER_RECORD_LEN] = player.try_into().expect("a player past the header");
    Ok(MarketPlayer {
        team_id: i16::from_le_bytes(word(record, 0)),
        player_ordinal: record[MARKET_ORDINAL_AT],
        padding: record[MARKET_PADDING_AT],
        player: save_player(player)?,
    })
}

/// The record of saved market player `player`.
#[must_use]
pub fn market_record(player: &MarketPlayer) -> [u8; MARKET_PLAYER_LEN] {
    let mut record = [0; MARKET_PLAYER_LEN];
    record[..2].copy_from_slice(&player.team_id.to_le_bytes());
    record[MARKET_ORDINAL_AT] = player.player_ordinal;
    record[MARKET_PADDING_AT] = player.padding;
    record[MARKET_PLAYER_AT..].copy_from_slice(&player_record(&player.player));
    record
}

/// Transfer offer `record` as the save writes it (`s_transfer_offer_fields`).
#[must_use]
pub fn transfer_offer(record: &[u8; TRANSFER_OFFER_LEN]) -> TransferOffer {
    let signed = |at: usize| record[at].cast_signed();
    TransferOffer {
        team_offering: u16::from_le_bytes(word(record, 0)),
        primary_player: signed(OFFER_PLAYERS_AT),
        second_player: signed(OFFER_PLAYERS_AT + 1),
        swap_player: signed(OFFER_PLAYERS_AT + 2),
        extra_player: signed(OFFER_PLAYERS_AT + 3),
        offer_amount: u16::from_le_bytes(word(record, OFFER_AMOUNT_AT)),
        negotiation_step1: i16::from_le_bytes(word(record, OFFER_STEP1_AT)),
        negotiation_step2: i16::from_le_bytes(word(record, OFFER_STEP2_AT)),
        lifespan: record[OFFER_LIFESPAN_AT],
        seen_flag: record[OFFER_SEEN_AT],
    }
}

/// The record of saved transfer offer `offer`.
#[must_use]
pub fn offer_record(offer: &TransferOffer) -> [u8; TRANSFER_OFFER_LEN] {
    let mut record = [0; TRANSFER_OFFER_LEN];
    record[..2].copy_from_slice(&offer.team_offering.to_le_bytes());
    let players = [
        offer.primary_player,
        offer.second_player,
        offer.swap_player,
        offer.extra_player,
    ];
    for (at, player) in players.into_iter().enumerate() {
        record[OFFER_PLAYERS_AT + at] = player.cast_unsigned();
    }
    record[OFFER_AMOUNT_AT..OFFER_AMOUNT_AT + 2].copy_from_slice(&offer.offer_amount.to_le_bytes());
    record[OFFER_STEP1_AT..OFFER_STEP1_AT + 2]
        .copy_from_slice(&offer.negotiation_step1.to_le_bytes());
    record[OFFER_STEP2_AT..OFFER_STEP2_AT + 2]
        .copy_from_slice(&offer.negotiation_step2.to_le_bytes());
    record[OFFER_LIFESPAN_AT] = offer.lifespan;
    record[OFFER_SEEN_AT] = offer.seen_flag;
    record
}

/// Job offer `record` as the save writes it (`s_job_offer_fields`).
#[must_use]
pub fn job_offer(record: &[u8; JOB_OFFER_LEN]) -> JobOffer {
    JobOffer {
        team_no: u16::from_le_bytes(word(record, 0)),
        team_name: record[JOB_NAME_AT..JOB_AMOUNT_AT]
            .try_into()
            .expect("the name's bytes"),
        amount_offered: u32::from_le_bytes(
            record[JOB_AMOUNT_AT..JOB_RESERVED_AT]
                .try_into()
                .expect("the amount's bytes"),
        ),
        reserved: u16::from_le_bytes(word(record, JOB_RESERVED_AT)),
    }
}

/// The record of saved job offer `offer`.
#[must_use]
pub fn job_record(offer: &JobOffer) -> [u8; JOB_OFFER_LEN] {
    let mut record = [0; JOB_OFFER_LEN];
    record[..2].copy_from_slice(&offer.team_no.to_le_bytes());
    record[JOB_NAME_AT..JOB_AMOUNT_AT].copy_from_slice(&offer.team_name);
    record[JOB_AMOUNT_AT..JOB_RESERVED_AT].copy_from_slice(&offer.amount_offered.to_le_bytes());
    record[JOB_RESERVED_AT..].copy_from_slice(&offer.reserved.to_le_bytes());
    record
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fixture's global number and a team's name (its 17 bytes, past its end zeros).
    const GLOBAL: i16 = 0x0123;

    /// See [`GLOBAL`].
    const TEAM: &[u8] = b"TEAM";

    /// A team record's controls' and name's offsets (`teamControls`, `teamName`).
    const CONTROLS_AT: usize = 4;

    /// See [`CONTROLS_AT`].
    const TEAM_NAME_AT: usize = 5;

    #[test]
    fn a_team_s_global_number_is_the_host_s_word() {
        let mut record = [0; RECORD_LEN];
        record[GLOBAL_AT..GLOBAL_AT + 2].copy_from_slice(&GLOBAL.to_le_bytes());
        record[TEAM_NAME_AT..TEAM_NAME_AT + TEAM.len()].copy_from_slice(TEAM);
        let team = save_team(&record).expect("a team");
        assert_eq!(team.0.global_number, GlobalTeamNumber(GLOBAL));
        assert_eq!(team_record(&team), record);
        record[CONTROLS_AT] = u8::MAX;
        assert!(
            matches!(save_team(&record), Err(SaveRecordError::Team(_))),
            "no team controls of that code"
        );
    }

    #[test]
    fn a_team_s_legacy_purple_saves_as_its_variant() {
        /// A team record's first kit's main colour (`prBasicColor`), and the legacy purple.
        const BASIC_AT: usize = 28;
        /// See [`BASIC_AT`].
        const PURPLE: u8 = 10;
        let mut record = [0; RECORD_LEN];
        record[TEAM_NAME_AT..TEAM_NAME_AT + TEAM.len()].copy_from_slice(TEAM);
        record[BASIC_AT] = PURPLE;
        let saved = team_record(&save_team(&record).expect("a team"));
        assert_eq!(saved[BASIC_AT], 0x56, "burgundy's fifth variant");
        record[BASIC_AT] = 0x56;
        assert_eq!(team_record(&save_team(&record).expect("a team")), saved);
    }

    #[test]
    fn a_player_and_a_market_s_player_round_trip() {
        let player = [0; PLAYER_RECORD_LEN];
        assert_eq!(
            player_record(&save_player(&player).expect("a player")),
            player
        );
        let mut record = [0; MARKET_PLAYER_LEN];
        record[..2].copy_from_slice(&(-2_i16).to_le_bytes());
        record[MARKET_ORDINAL_AT] = 9;
        record[MARKET_PADDING_AT] = 0xFF;
        let market = market_player(&record).expect("a market's player");
        assert_eq!(
            (market.team_id, market.player_ordinal, market.padding),
            (-2, 9, 0xFF)
        );
        assert_eq!(market_record(&market), record);
    }

    #[test]
    fn the_offers_are_their_records_fields() {
        let record: [u8; TRANSFER_OFFER_LEN] = [
            0x34, 0x12, 14, 0xFF, 0xFE, 0x80, 120, 0, 0xFE, 0xFF, 0xFF, 0xFF, 3, 1,
        ];
        let offer = transfer_offer(&record);
        assert_eq!(
            (
                offer.team_offering,
                offer.primary_player,
                offer.second_player,
                offer.swap_player,
                offer.extra_player
            ),
            (0x1234, 14, -1, -2, i8::MIN)
        );
        assert_eq!(
            (
                offer.offer_amount,
                offer.negotiation_step1,
                offer.negotiation_step2,
                offer.lifespan,
                offer.seen_flag
            ),
            (120, -2, -1, 3, 1)
        );
        assert_eq!(offer_record(&offer), record);
        let mut job = [0; JOB_OFFER_LEN];
        job[..2].copy_from_slice(&0x023F_u16.to_le_bytes());
        job[JOB_NAME_AT..JOB_NAME_AT + TEAM.len()].copy_from_slice(TEAM);
        job[JOB_AMOUNT_AT - 1] = 0xFF;
        job[JOB_AMOUNT_AT..JOB_RESERVED_AT].copy_from_slice(&70_000_u32.to_le_bytes());
        job[JOB_RESERVED_AT] = 7;
        let offer = job_offer(&job);
        assert_eq!(
            (offer.team_no, offer.amount_offered, offer.reserved),
            (0x023F, 70_000, 7)
        );
        assert_eq!(offer.team_name.last(), Some(&0xFF), "the name's raw bytes");
        assert_eq!(job_record(&offer), job);
    }
}
