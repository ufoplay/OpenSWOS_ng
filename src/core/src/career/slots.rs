//! The career's competition slots in its state (docs/PLAN.md M7 #8k; upstream
//! src/swos_competition_slots.c's five `CompetitionSlotBuffer`s, src/career_init.c's
//! `_careerCompetitionSlotPtrTable`, src/save_format_json.c's fields over them): each slot's
//! bytes, and the save's fields that read them (its type, a name, a trophy's bonus, a winner,
//! the menus' states, the primary's flags, counts and team lists). Upstream holds one buffer,
//! so a slot stored refreshes its fields.

use openswos_career_save_resource::CareerScalars;
use openswos_save_json_resource::SaveString;
use thiserror::Error;

use super::state::CareerState;
use crate::competition::running::NAME_LEN;
use crate::competition::slot::{SLOT_LEN, SlotBuffer};

/// The header's fields the save reads, by their offsets in a slot (a 64-bit build's
/// `DIYCompetition`, the name pointer 8 bytes): its type, its over flag (`isActive`'s union),
/// its name, its trophy's bonus (`avgSkill`'s union, a word), its teams, its winner, its
/// squad view's (`substitutesCount`'s union), its three states, its finished flag
/// (`roundIterator`'s union), its divisions' least index and most offset (`roundComplete`'s,
/// `competitionFinished`'s), its promotions and relegations (`currentRoundIndex`'s,
/// `numRounds`'s).
const TYPE_AT: usize = 0;

/// See [`TYPE_AT`].
const OVER_AT: usize = 2;

/// See [`TYPE_AT`].
const NAME_AT: usize = 4;

/// See [`TYPE_AT`].
const BONUS_AT: usize = 52;

/// See [`TYPE_AT`].
const TEAMS_AT: usize = 54;

/// See [`TYPE_AT`].
const WINNER_AT: usize = 62;

/// See [`TYPE_AT`].
const SQUAD_VIEW_AT: usize = 64;

/// See [`TYPE_AT`].
const STATE_A_AT: usize = 66;

/// See [`TYPE_AT`].
const STATE_B_AT: usize = 68;

/// See [`TYPE_AT`].
const STATE_C_AT: usize = 70;

/// See [`TYPE_AT`].
const FINISHED_AT: usize = 80;

/// See [`TYPE_AT`].
const MIN_DIVISION_AT: usize = 88;

/// See [`TYPE_AT`].
const MAX_DIVISION_AT: usize = 90;

/// See [`TYPE_AT`].
const PROMOTION_AT: usize = 92;

/// See [`TYPE_AT`].
const RELEGATION_AT: usize = 94;

/// A tournament's warnings flag's offset (`DIYTournamentState.leagueWarningsEnabled`, past the
/// header).
const WARNINGS_AT: usize = 104;

/// The primary slot's team lists the save reads (`diy_team_id_list_type_0`, `…_1`, `…_2`): a
/// league's teams (`DIYCompetitionEx.matchData.league.leagueTeamIds`), a cup's and on
/// (`cupTeamIds`, the save's 2,310 bytes), a tournament's (`DIYTournamentState.teamIds`); each
/// its offset and its bytes.
const LEAGUE_TEAM_IDS: (usize, usize) = (310, 288);

/// See [`LEAGUE_TEAM_IDS`].
const CUP_TEAM_IDS: (usize, usize) = (598, 2310);

/// See [`LEAGUE_TEAM_IDS`].
const TOURNAMENT_TEAM_IDS: (usize, usize) = (154, 148);

/// The primary slot's image and its team lists (`diy_team_id_list_type_0`, `…_1`, `…_2`),
/// views of it in upstream's memory: each list its offset in the image.
pub(crate) fn primary_lists(scalars: &mut CareerScalars) -> (&[u8], [(usize, &mut Vec<u8>); 3]) {
    (
        &scalars.primary_competition_context,
        [
            (LEAGUE_TEAM_IDS.0, &mut scalars.diy_team_id_list_type_0),
            (CUP_TEAM_IDS.0, &mut scalars.diy_team_id_list_type_1),
            (TOURNAMENT_TEAM_IDS.0, &mut scalars.diy_team_id_list_type_2),
        ],
    )
}

/// The career's competition slots (`_careerCompetitionSlotPtrTable`), as a calendar entry's
/// first byte names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CareerSlot {
    /// The league's (`_primaryCompetitionBuf`).
    Primary,
    /// The cup's (`_competitionContextBuf`).
    Secondary,
    /// The league cup's (`_tertiaryCompetitionContextBuf`).
    Tertiary,
    /// The European cups' (`_euroCupsCompetitionContextBuf`).
    EuroCups,
    /// The play-offs' (`_diyCompetitionContextBuf`).
    Diy,
}

/// Why a slot of the state's cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SlotError {
    /// A byte of no slot (upstream reads past its slots' table).
    #[error("no career slot {0}")]
    NoSlot(i8),
    /// A slot of the state's not of a slot's bytes.
    #[error("a slot of {0} bytes")]
    Len(usize),
}

impl TryFrom<u8> for CareerSlot {
    type Error = SlotError;

    fn try_from(byte: u8) -> Result<Self, SlotError> {
        match byte {
            0 => Ok(Self::Primary),
            1 => Ok(Self::Secondary),
            2 => Ok(Self::Tertiary),
            3 => Ok(Self::EuroCups),
            4 => Ok(Self::Diy),
            other => Err(SlotError::NoSlot(other.cast_signed())),
        }
    }
}

impl CareerSlot {
    /// The slot's index (`_careerCompetitionSlotPtrTable`'s).
    #[must_use]
    pub fn index(self) -> u8 {
        match self {
            Self::Primary => 0,
            Self::Secondary => 1,
            Self::Tertiary => 2,
            Self::EuroCups => 3,
            Self::Diy => 4,
        }
    }

    /// The slot's bytes in the state.
    #[must_use]
    pub fn bytes(self, state: &CareerState) -> &[u8] {
        let scalars = &state.scalars;
        match self {
            Self::Primary => &scalars.primary_competition_context,
            Self::Secondary => &scalars.competition_context,
            Self::Tertiary => &scalars.tertiary_competition_context,
            Self::EuroCups => &scalars.euro_cups_competition_context,
            Self::Diy => &scalars.diy_competition_context,
        }
    }

    /// The slot of the state's.
    ///
    /// # Errors
    ///
    /// [`SlotError::Len`] when its bytes are not a slot's.
    pub fn buffer(self, state: &CareerState) -> Result<SlotBuffer, SlotError> {
        let bytes = self.bytes(state);
        let image: &[u8; SLOT_LEN] = bytes.try_into().map_err(|_| SlotError::Len(bytes.len()))?;
        Ok(SlotBuffer::from_image(image))
    }

    /// `buffer` stored as the slot (`Career_StoreCompetitionSlotStateToBuffer`'s bytes into the
    /// state's), the save's fields over it refreshed from it.
    pub fn store(self, state: &mut CareerState, buffer: &SlotBuffer) {
        let image = buffer.image();
        let scalars = &mut state.scalars;
        let word = |at: usize| u16::from_le_bytes([image[at], image[at + 1]]);
        let kind = word(TYPE_AT).cast_signed();
        let name = || {
            let bytes = &image[NAME_AT..NAME_AT + NAME_LEN];
            let end = bytes.iter().position(|&byte| byte == 0).unwrap_or(NAME_LEN);
            SaveString(bytes[..end].to_vec())
        };
        let list = |(at, len): (usize, usize)| image[at..at + len].to_vec();
        match self {
            Self::Primary => {
                scalars.primary_competition_context = image.to_vec();
                scalars.primary_slot_type = kind;
                scalars.competition_over = word(OVER_AT);
                scalars.diy_preset_name_of_competition = name();
                scalars.major_trophy_bonus_value = word(BONUS_AT);
                scalars.num_diy_teams = word(TEAMS_AT);
                scalars.primary_comp_winner_team = word(WINNER_AT);
                scalars.primary_comp_squad_view_param = word(SQUAD_VIEW_AT);
                scalars.primary_comp_slot_state_a = word(STATE_A_AT);
                scalars.primary_comp_slot_state_b = word(STATE_B_AT);
                scalars.primary_comp_slot_state_c = word(STATE_C_AT);
                scalars.diy_team_min_division_index = word(MIN_DIVISION_AT);
                scalars.diy_team_max_division_offset = word(MAX_DIVISION_AT);
                scalars.league_promotion_count = word(PROMOTION_AT);
                scalars.league_relegation_count = word(RELEGATION_AT);
                scalars.league_warnings_enabled = word(WARNINGS_AT);
                scalars.diy_team_id_list_type_0 = list(LEAGUE_TEAM_IDS);
                scalars.diy_team_id_list_type_1 = list(CUP_TEAM_IDS);
                scalars.diy_team_id_list_type_2 = list(TOURNAMENT_TEAM_IDS);
            }
            Self::Secondary => {
                scalars.competition_context = image.to_vec();
                scalars.secondary_slot_type = kind;
                scalars.secondary_competition_name = name();
                scalars.minor_trophy_bonus_value = word(BONUS_AT);
                scalars.secondary_comp_winner_team = word(WINNER_AT);
                scalars.secondary_comp_slot_state_a = word(STATE_A_AT);
                scalars.secondary_comp_slot_state_b = word(STATE_B_AT);
                scalars.secondary_comp_slot_state_c = word(STATE_C_AT);
                scalars.secondary_comp_finished = word(FINISHED_AT);
            }
            Self::Tertiary => {
                scalars.tertiary_competition_context = image.to_vec();
                scalars.tertiary_slot_type = kind;
                scalars.tertiary_competition_name = name();
                scalars.league_title_bonus_value = word(BONUS_AT);
                scalars.tertiary_comp_winner_team = word(WINNER_AT);
                scalars.tertiary_comp_slot_state_a = word(STATE_A_AT);
                scalars.tertiary_comp_slot_state_b = word(STATE_B_AT);
                scalars.tertiary_comp_slot_state_c = word(STATE_C_AT);
                scalars.tertiary_comp_finished = word(FINISHED_AT);
            }
            Self::EuroCups => {
                scalars.euro_cups_competition_context = image.to_vec();
                scalars.quaternary_slot_type = kind;
                scalars.quaternary_competition_name = name();
                scalars.major_trophy_or_cup_bonus_value = word(BONUS_AT);
                scalars.quaternary_comp_winner_team = word(WINNER_AT);
                scalars.quaternary_comp_slot_state_a = word(STATE_A_AT);
                scalars.quaternary_comp_slot_state_b = word(STATE_B_AT);
                scalars.quaternary_comp_slot_state_c = word(STATE_C_AT);
            }
            Self::Diy => {
                scalars.diy_competition_context = image.to_vec();
                scalars.diy_slot_type = kind;
                scalars.diy_comp_slot_state_a = word(STATE_A_AT);
                scalars.diy_comp_slot_state_b = word(STATE_B_AT);
                scalars.diy_comp_slot_state_c = word(STATE_C_AT);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::roster::tests::career;

    /// A slot whose each byte is its offset's low byte, its name `name` (then 0s).
    fn patterned(name: &[u8]) -> SlotBuffer {
        let mut image = [0; SLOT_LEN];
        for (at, byte) in image.iter_mut().enumerate() {
            *byte = at.to_le_bytes()[0];
        }
        image[NAME_AT..NAME_AT + NAME_LEN].fill(0);
        image[NAME_AT..NAME_AT + name.len()].copy_from_slice(name);
        SlotBuffer::from_image(&image)
    }

    /// The word a patterned slot holds at `at`.
    fn at_word(at: usize) -> u16 {
        u16::from_le_bytes([at.to_le_bytes()[0], (at + 1).to_le_bytes()[0]])
    }

    #[test]
    fn a_slot_byte_names_its_slot() {
        let slots = [
            CareerSlot::Primary,
            CareerSlot::Secondary,
            CareerSlot::Tertiary,
            CareerSlot::EuroCups,
            CareerSlot::Diy,
        ];
        for (byte, slot) in (0..).zip(slots) {
            assert_eq!(CareerSlot::try_from(byte), Ok(slot));
            assert_eq!(slot.index(), byte);
        }
        assert_eq!(CareerSlot::try_from(5), Err(SlotError::NoSlot(5)));
        assert_eq!(CareerSlot::try_from(0xFF), Err(SlotError::NoSlot(-1)));
    }

    #[test]
    fn a_stored_primary_slot_refreshes_its_fields() {
        let mut state = career();
        let buffer = patterned(b"PREMIER");
        CareerSlot::Primary.store(&mut state, &buffer);
        let scalars = &state.scalars;
        assert_eq!(scalars.primary_competition_context, buffer.image().to_vec());
        assert_eq!(CareerSlot::Primary.buffer(&state), Ok(buffer.clone()));
        assert_eq!(scalars.primary_slot_type, at_word(TYPE_AT).cast_signed());
        assert_eq!(scalars.competition_over, at_word(OVER_AT));
        assert_eq!(
            scalars.diy_preset_name_of_competition.as_bytes(),
            b"PREMIER"
        );
        assert_eq!(scalars.major_trophy_bonus_value, at_word(BONUS_AT));
        assert_eq!(scalars.num_diy_teams, at_word(TEAMS_AT));
        assert_eq!(scalars.primary_comp_winner_team, at_word(WINNER_AT));
        assert_eq!(
            scalars.primary_comp_squad_view_param,
            at_word(SQUAD_VIEW_AT)
        );
        assert_eq!(
            [
                scalars.primary_comp_slot_state_a,
                scalars.primary_comp_slot_state_b,
                scalars.primary_comp_slot_state_c,
            ],
            [STATE_A_AT, STATE_B_AT, STATE_C_AT].map(at_word)
        );
        assert_eq!(
            scalars.diy_team_min_division_index,
            at_word(MIN_DIVISION_AT)
        );
        assert_eq!(
            scalars.diy_team_max_division_offset,
            at_word(MAX_DIVISION_AT)
        );
        assert_eq!(scalars.league_promotion_count, at_word(PROMOTION_AT));
        assert_eq!(scalars.league_relegation_count, at_word(RELEGATION_AT));
        assert_eq!(scalars.league_warnings_enabled, at_word(WARNINGS_AT));
        let image = buffer.image();
        for ((at, len), list) in [
            (LEAGUE_TEAM_IDS, &scalars.diy_team_id_list_type_0),
            (CUP_TEAM_IDS, &scalars.diy_team_id_list_type_1),
            (TOURNAMENT_TEAM_IDS, &scalars.diy_team_id_list_type_2),
        ] {
            assert_eq!(list.as_slice(), &image[at..at + len]);
        }
    }

    #[test]
    fn each_context_slot_refreshes_its_own_fields() {
        let mut state = career();
        let buffer = patterned(b"CUP");
        CareerSlot::Secondary.store(&mut state, &buffer);
        let scalars = &state.scalars;
        assert_eq!(scalars.competition_context, buffer.image().to_vec());
        assert_eq!(scalars.secondary_slot_type, at_word(TYPE_AT).cast_signed());
        assert_eq!(scalars.secondary_competition_name.as_bytes(), b"CUP");
        assert_eq!(scalars.minor_trophy_bonus_value, at_word(BONUS_AT));
        assert_eq!(scalars.secondary_comp_winner_team, at_word(WINNER_AT));
        assert_eq!(scalars.secondary_comp_slot_state_c, at_word(STATE_C_AT));
        assert_eq!(scalars.secondary_comp_finished, at_word(FINISHED_AT));
        let buffer = patterned(b"LEAGUE CUP");
        CareerSlot::Tertiary.store(&mut state, &buffer);
        let scalars = &state.scalars;
        assert_eq!(
            scalars.tertiary_competition_context,
            buffer.image().to_vec()
        );
        assert_eq!(scalars.tertiary_competition_name.as_bytes(), b"LEAGUE CUP");
        assert_eq!(scalars.league_title_bonus_value, at_word(BONUS_AT));
        assert_eq!(scalars.tertiary_comp_finished, at_word(FINISHED_AT));
        assert_eq!(scalars.tertiary_comp_slot_state_a, at_word(STATE_A_AT));
        let full = [b'E'; NAME_LEN];
        let buffer = patterned(&full);
        CareerSlot::EuroCups.store(&mut state, &buffer);
        let scalars = &state.scalars;
        assert_eq!(
            scalars.euro_cups_competition_context,
            buffer.image().to_vec()
        );
        assert_eq!(scalars.quaternary_competition_name.as_bytes(), full);
        assert_eq!(scalars.major_trophy_or_cup_bonus_value, at_word(BONUS_AT));
        assert_eq!(scalars.quaternary_comp_winner_team, at_word(WINNER_AT));
        assert_eq!(scalars.quaternary_comp_slot_state_b, at_word(STATE_B_AT));
        let buffer = patterned(b"");
        CareerSlot::Diy.store(&mut state, &buffer);
        let scalars = &state.scalars;
        assert_eq!(scalars.diy_competition_context, buffer.image().to_vec());
        assert_eq!(scalars.diy_slot_type, at_word(TYPE_AT).cast_signed());
        assert_eq!(scalars.diy_comp_slot_state_a, at_word(STATE_A_AT));
        // The primary's fields left.
        assert_eq!(
            scalars.primary_competition_context,
            career().scalars.primary_competition_context
        );
    }

    #[test]
    fn a_slot_of_other_bytes_is_refused() {
        let mut state = career();
        state.scalars.competition_context = vec![0; 3];
        assert_eq!(CareerSlot::Secondary.buffer(&state), Err(SlotError::Len(3)));
    }
}
