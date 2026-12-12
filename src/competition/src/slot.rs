//! A career's competition slot (docs/PLAN.md M7 #2d2; upstream include/game_types.h
//! `CompetitionSlotBuffer`): the image a career keeps each of its competitions in, a
//! tournament's state (`tourn`) then its current stage's competition (`stageSnapshot`). A
//! league's or a cup's slot is read as a competition under way over the same bytes, as
//! upstream's code casts it (`(DIYCompetitionEx *)&_primaryCompetitionBuf`).

use super::running::{IMAGE_LEN, RunningCompetition, TeamBytes, kind_of};
use super::tournament::{STATE_LEN, TournamentState};
use crate::refs::NameBytes;
use openswos_competitions_json_resource::CompetitionType;

/// The bytes of a slot (`sizeof(CompetitionSlotBuffer)`).
pub const SLOT_LEN: usize = STATE_LEN + IMAGE_LEN;

/// The bytes of a cup's competition a slot keeps (upstream `DIY_CUP_COPY_WORDS`' words: through
/// its bracket's team offsets, `offsetof(DIYCompetitionEx, bracketScratch.scratchTail)`, a
/// 64-bit build's).
const CUP_BYTES: usize = 1100;

/// The names of the contest a slot holds (its record's `comp_name_table`): its long name, its
/// short one (none: the long one stands for it).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct HeldNames {
    /// Its long name.
    pub long: Vec<u8>,
    /// Its short name.
    pub short: Option<Vec<u8>>,
}

impl HeldNames {
    /// A record's names of its name table `names`, its first two; none for a table without a
    /// first (a record of the default names: `comp_name_table`'s null).
    #[must_use]
    pub fn of_table(names: &[NameBytes]) -> Option<Self> {
        let [Some(long), rest @ ..] = names else {
            return None;
        };
        Some(Self {
            long: long.clone(),
            short: rest.first().cloned().flatten(),
        })
    }

    /// A career contest's copy's names: its record's table `names`
    /// ([`of_table`](Self::of_table)), the first the copy's own `name` when the career gave it
    /// one (a tour's).
    #[must_use]
    pub fn of_copy(names: &[NameBytes], name: Option<&[u8]>) -> Option<Self> {
        match name {
            Some(long) => Some(Self {
                long: long.to_vec(),
                short: names.get(1).cloned().flatten(),
            }),
            None => Self::of_table(names),
        }
    }

    /// A built record's names, `long` and `short` (upstream's `name[0]`, `name[1]`).
    #[must_use]
    pub fn of_pair(long: &str, short: &str) -> Self {
        Self {
            long: long.as_bytes().to_vec(),
            short: Some(short.as_bytes().to_vec()),
        }
    }
}

/// A career's competition slot: upstream's image of it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SlotBuffer {
    /// The image.
    image: Box<[u8; SLOT_LEN]>,
}

impl SlotBuffer {
    /// The slot `image` holds.
    #[must_use]
    pub fn from_image(image: &[u8; SLOT_LEN]) -> Self {
        Self {
            image: Box::new(*image),
        }
    }

    /// Its image.
    #[must_use]
    pub fn image(&self) -> &[u8; SLOT_LEN] {
        &self.image
    }

    /// How the slot's competition is played, by its first word; none for a word of no type,
    /// which the slot's loads and stores take as a tournament.
    #[must_use]
    pub fn kind(&self) -> Option<CompetitionType> {
        let [low, high, ..] = *self.image;
        kind_of(i16::from_le_bytes([low, high]))
    }

    /// The slot loaded (upstream `Career_LoadCompetitionSlotStateFromBuffer`): by its type, a
    /// league's the competition under way whole, a cup's its first bytes through its bracket's
    /// team offsets (the rest kept), any other's the tournament's state and its stage's
    /// competition.
    pub fn load(&self, competition: &mut RunningCompetition, tournament: &mut TournamentState) {
        match self.kind() {
            Some(CompetitionType::League) => *competition = self.competition(),
            Some(CompetitionType::Cup) => {
                let mut image = *competition.image();
                image[..CUP_BYTES].copy_from_slice(&self.image[..CUP_BYTES]);
                *competition = RunningCompetition::from_image(&image);
            }
            Some(CompetitionType::Tournament) | None => {
                *tournament = self.tournament();
                *competition = self.stage();
            }
        }
    }

    /// The slot stored (upstream `Career_StoreCompetitionSlotStateToBuffer`), by its own type as
    /// it is: [`SlotBuffer::load`]'s bytes the other way.
    pub fn store(&mut self, competition: &RunningCompetition, tournament: &TournamentState) {
        match self.kind() {
            Some(CompetitionType::League) => {
                self.image[..IMAGE_LEN].copy_from_slice(competition.image());
            }
            Some(CompetitionType::Cup) => {
                self.image[..CUP_BYTES].copy_from_slice(&competition.image()[..CUP_BYTES]);
            }
            Some(CompetitionType::Tournament) | None => {
                self.image[..STATE_LEN].copy_from_slice(tournament.image());
                self.image[STATE_LEN..].copy_from_slice(competition.image());
            }
        }
    }

    /// The slot read as a competition under way (its first bytes: a league's, a cup's).
    #[must_use]
    pub fn competition(&self) -> RunningCompetition {
        let (bytes, _) = self.image.split_first_chunk::<IMAGE_LEN>().expect("a slot");
        RunningCompetition::from_image(bytes)
    }

    /// The slot read as a tournament's state (`tourn`).
    #[must_use]
    pub fn tournament(&self) -> TournamentState {
        let (bytes, _) = self.image.split_first_chunk::<STATE_LEN>().expect("a slot");
        TournamentState::from_image(bytes)
    }

    /// The tournament's current stage's competition (`stageSnapshot`).
    #[must_use]
    pub fn stage(&self) -> RunningCompetition {
        let (_, bytes) = self.image.split_last_chunk::<IMAGE_LEN>().expect("a slot");
        RunningCompetition::from_image(bytes)
    }

    /// Its cup team `place`'s number set (`((DIYCompetitionEx *)slot)->cupTeamIds`: over its
    /// first bytes, whatever its type).
    pub fn set_cup_team(&mut self, place: usize, team: TeamBytes) {
        let mut view = self.competition();
        view.set_cup_team(place, team);
        self.image[..IMAGE_LEN].copy_from_slice(view.image());
    }

    /// Its slot's word set (`compSlot`, `slotId`: the slot's index, its high byte the id's).
    pub fn set_slot_word(&mut self, word: u16) {
        let [low, high] = word.to_le_bytes();
        let mut view = self.competition();
        view.set_comp_slot(low);
        view.set_slot_id(high);
        self.image[..IMAGE_LEN].copy_from_slice(view.image());
    }

    /// Its type word set (its first: the competition's type it loads and stores as).
    pub fn set_kind(&mut self, kind: CompetitionType) {
        let word = u16::from(u8::from(kind));
        self.image[..2].copy_from_slice(&word.to_le_bytes());
    }

    /// Its header's three states set (`tourn.header.slotStateA`, `…B`, `…C`).
    pub fn set_slot_states(&mut self, [a, b, c]: [i16; 3]) {
        let mut header = self.tournament();
        header.set_slot_state_a(a);
        header.set_slot_state_b(b);
        header.set_slot_state_c(c);
        self.image[..STATE_LEN].copy_from_slice(header.image());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_s_names_are_its_table_s_first_two() {
        let table = [
            Some(b"CUP".to_vec()),
            Some(b"C.".to_vec()),
            Some(b"X".to_vec()),
        ];
        let names = HeldNames::of_table(&table).expect("named");
        assert_eq!(names.long, b"CUP");
        assert_eq!(names.short.as_deref(), Some(&b"C."[..]));
        let single = HeldNames::of_table(&table[..1]).expect("named");
        assert_eq!(single.short, None);
        assert_eq!(HeldNames::of_table(&[None, Some(b"C.".to_vec())]), None);
        assert_eq!(HeldNames::of_table(&[]), None);
        // A copy the career names: its short name its record's still.
        let copy = [None, Some(b"TOUR".to_vec())];
        assert_eq!(
            HeldNames::of_copy(&copy, Some(b"ASIAN TOUR")),
            Some(HeldNames::of_pair("ASIAN TOUR", "TOUR"))
        );
        assert_eq!(HeldNames::of_copy(&copy, None), None);
        assert_eq!(HeldNames::of_copy(&table, None), Some(names.clone()));
        let pair = HeldNames::of_pair("TIE", "T.");
        assert_eq!(
            (pair.long, pair.short),
            (b"TIE".to_vec(), Some(b"T.".to_vec()))
        );
    }

    #[test]
    fn a_slot_s_views_are_its_bytes() {
        let mut image = [0; SLOT_LEN];
        image[0] = 2;
        image[STATE_LEN] = 1;
        let slot = SlotBuffer::from_image(&image);
        assert_eq!(slot.competition().competition_type(), 2);
        assert_eq!(slot.tournament().competition_type(), 2);
        assert_eq!(slot.stage().competition_type(), 1);
        assert_eq!(slot.image(), &image);
    }

    /// A slot of type `kind`, its bytes their offsets' low bytes past its type word.
    fn slot(kind: u8) -> SlotBuffer {
        let mut image: [u8; SLOT_LEN] = std::array::from_fn(|at| at.to_le_bytes()[0]);
        image[..2].copy_from_slice(&[kind, 0]);
        SlotBuffer::from_image(&image)
    }

    #[test]
    fn a_slot_s_cup_team_and_states_are_set_over_its_bytes() {
        let mut buffer = slot(2);
        let before = buffer.clone();
        buffer.set_cup_team(3, [8, 9]);
        assert_eq!(buffer.competition().cup_team(3), [8, 9]);
        buffer.set_slot_states([-1, 2, 3]);
        let header = buffer.tournament();
        assert_eq!(
            [
                header.slot_state_a(),
                header.slot_state_b(),
                header.slot_state_c()
            ],
            [-1, 2, 3]
        );
        let changed: Vec<usize> = (0..SLOT_LEN)
            .filter(|&at| buffer.image()[at] != before.image()[at])
            .collect();
        assert!(changed.len() <= 8, "only those bytes: {changed:?}");
    }

    #[test]
    fn a_slot_loads_and_stores_by_its_type() {
        let ones = RunningCompetition::from_image(&[1; IMAGE_LEN]);
        let state = TournamentState::from_image(&[2; STATE_LEN]);
        // A league's: the competition whole.
        let league = slot(0);
        let (mut competition, mut tournament) = (ones.clone(), state.clone());
        league.load(&mut competition, &mut tournament);
        assert_eq!(competition.image()[..], league.image()[..IMAGE_LEN]);
        assert_eq!(tournament, state, "the tournament's state kept");
        // A cup's: its first bytes, the rest kept.
        let cup = slot(1);
        let mut competition = ones.clone();
        cup.load(&mut competition, &mut TournamentState::default());
        assert_eq!(competition.image()[..CUP_BYTES], cup.image()[..CUP_BYTES]);
        assert!(
            competition.image()[CUP_BYTES..]
                .iter()
                .all(|&byte| byte == 1)
        );
        // Any other's: the tournament's state and its stage.
        for kind in [2, u8::MAX] {
            let tournament_slot = slot(kind);
            let (mut competition, mut tournament) = (ones.clone(), state.clone());
            tournament_slot.load(&mut competition, &mut tournament);
            assert_eq!(tournament.image()[..], tournament_slot.image()[..STATE_LEN]);
            assert_eq!(
                competition.image()[..],
                tournament_slot.image()[STATE_LEN..]
            );
        }
        // Stored back: the same bytes the other way, the rest of the slot kept.
        let mut stored = slot(1);
        stored.store(&ones, &state);
        assert!(stored.image()[..CUP_BYTES].iter().all(|&byte| byte == 1));
        assert_eq!(stored.image()[CUP_BYTES..], slot(1).image()[CUP_BYTES..]);
        let mut stored = slot(0);
        stored.store(&ones, &state);
        assert_eq!(stored.image()[IMAGE_LEN..], slot(0).image()[IMAGE_LEN..]);
        let mut stored = slot(2);
        stored.store(&ones, &state);
        assert_eq!(stored.image()[..STATE_LEN], *state.image());
        assert_eq!(stored.image()[STATE_LEN..], *ones.image());
    }
}
