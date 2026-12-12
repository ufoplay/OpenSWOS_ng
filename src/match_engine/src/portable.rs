//! The match state's portable encoding (upstream src/sim_state.c, include/sim_state.h): the same
//! bytes in every build. Byte runs are copied, 16- and 32-bit values written big-endian, and
//! every pointer written as a 32-bit identity of what it points at: its object's place in its
//! kind's list and the element it points at in it, plus one (0 the null pointer, all ones the
//! -1 sentinel). A decode refuses an identity upstream's `resolve` would not load.

use openswos_common::{ByteReader, ByteWriter, ReadError};
use thiserror::Error;

use super::ids::{AnimTable, FrameArray};
use super::sprites::{SpriteId, TEAM_PLAYERS, TEAM_SPRITE_SLOTS};

/// The null pointer's identity (`IDENTITY_NULL`).
const IDENTITY_NULL: u32 = 0;

/// The -1 sentinel's identity (`IDENTITY_SENTINEL`).
const IDENTITY_SENTINEL: u32 = u32::MAX;

/// How far an identity's object is shifted above its element.
const OBJECT_SHIFT: u32 = u16::BITS;

/// The tactics records a pointer can point into (`TACTICS_COUNT`).
pub const TACTICS: u8 = 19;

/// A tactics record's bytes (`sizeof(TeamTactics)`).
pub(crate) const TACTICS_BYTES: u16 = 370;

/// The goalkeepers' skill tables (`GOALIE_SKILL_TABLES`), after the outfield players' table.
pub(crate) const GOALIE_SKILL_TABLES: u8 = 8;

/// A highlights scene's bytes (`GOAL_SCENE_BYTES`): a 4:3 replay's.
pub const GOAL_SCENE_BYTES: u32 = 19_000;

/// The highlight ring's bytes (`GOAL_RING_BYTES`: the SDL build's, twice a scene).
pub const GOAL_RING_BYTES: u32 = 2 * GOAL_SCENE_BYTES;

/// The pitch's tiles (`PITCH_TILES`), a fan tile slot's identity among them.
pub(crate) const PITCH_TILES: u32 = 2310;

/// Why portable bytes do not decode.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PortableError {
    /// The bytes end early, or go on past the state.
    #[error(transparent)]
    Bytes(#[from] ReadError),
    /// An identity that does not resolve to an object of its kind (upstream's load refuses
    /// the state).
    #[error("identity {word:#010x} resolves to no {kind}")]
    Unresolved {
        /// What the pointer points into.
        kind: &'static str,
        /// The identity.
        word: u32,
    },
}

/// What a pointer of one kind points at: an object of the kind's list and an element in it.
pub trait Target: Sized + Copy {
    /// The kind's name, for errors.
    const KIND: &'static str;

    /// Its object's place in the kind's list and its element there.
    fn place(self) -> (u16, u16);

    /// The target at `object`'s element `element`, none past the kind's list or the object.
    fn at(object: u16, element: u16) -> Option<Self>;
}

/// A pointer of the match state: null, upstream's -1 sentinel, or to a target.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Pointer<T> {
    /// Null.
    #[default]
    Null,
    /// The -1 sentinel (the "no animation table" every sprite but the players holds).
    Sentinel,
    /// To a target.
    To(T),
}

impl<T: Target> Pointer<T> {
    /// Its identity word.
    #[must_use]
    pub fn identity(self) -> u32 {
        match self {
            Self::Null => IDENTITY_NULL,
            Self::Sentinel => IDENTITY_SENTINEL,
            Self::To(target) => {
                let (object, element) = target.place();
                (u32::from(object) << OBJECT_SHIFT | u32::from(element)) + 1
            }
        }
    }

    /// The pointer of identity `word`.
    ///
    /// # Errors
    ///
    /// [`PortableError::Unresolved`] when it resolves to nothing (the unknown identity
    /// included).
    pub(crate) fn from_identity(word: u32) -> Result<Self, PortableError> {
        match word {
            IDENTITY_NULL => Ok(Self::Null),
            IDENTITY_SENTINEL => Ok(Self::Sentinel),
            word => {
                let [object_high, object_low, element_high, element_low] = (word - 1).to_be_bytes();
                let object = u16::from_be_bytes([object_high, object_low]);
                let element = u16::from_be_bytes([element_high, element_low]);
                // The unknown identity's object (0xFFFF) is past every kind's list.
                T::at(object, element)
                    .map(Self::To)
                    .ok_or(PortableError::Unresolved {
                        kind: T::KIND,
                        word,
                    })
            }
        }
    }

    /// Written as its identity.
    pub fn encode(self, out: &mut ByteWriter) {
        out.write_u32_be(self.identity());
    }

    /// Read from its identity.
    ///
    /// # Errors
    ///
    /// As [`Self::from_identity`], or when the bytes end.
    pub fn decode(input: &mut ByteReader<'_>) -> Result<Self, PortableError> {
        Self::from_identity(input.read_u32_be()?)
    }
}

/// The element of an object of one element.
const WHOLE: u16 = 0;

impl Target for SpriteId {
    const KIND: &'static str = "sprite";

    fn place(self) -> (u16, u16) {
        (self.slot(), WHOLE)
    }

    fn at(object: u16, element: u16) -> Option<Self> {
        (element == WHOLE).then(|| Self::at_slot(object)).flatten()
    }
}

/// A slot of `_teamSpritesTable`, its sentinel's included (a team's `spritesTable`: its 11's
/// first).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SpritesTableSlot(pub u16);

impl Target for SpritesTableSlot {
    const KIND: &'static str = "slot of the sprites' table";

    fn place(self) -> (u16, u16) {
        (0, self.0)
    }

    fn at(object: u16, element: u16) -> Option<Self> {
        (object == 0 && usize::from(element) <= TEAM_SPRITE_SLOTS).then_some(Self(element))
    }
}

impl SpritesTableSlot {
    /// The 11 sprites of the team whose table starts here, none when the table holds no 11 from
    /// here.
    #[must_use]
    pub fn players(self) -> Option<Vec<SpriteId>> {
        (0..TEAM_PLAYERS)
            .map(|offset| self.0.checked_add(offset).and_then(SpriteId::at_slot))
            .collect()
    }
}

/// One of the two teams: the top (team 1's data, game and statistics), the bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TeamSide {
    /// `_topTeamData`, `_topTeamInGame`, `_team1StatsData`.
    Top,
    /// `_bottomTeamData`, `_bottomTeamInGame`, `_team2StatsData`.
    Bottom,
}

impl Target for TeamSide {
    const KIND: &'static str = "team";

    fn place(self) -> (u16, u16) {
        match self {
            Self::Top => (0, WHOLE),
            Self::Bottom => (1, WHOLE),
        }
    }

    fn at(object: u16, element: u16) -> Option<Self> {
        match (object, element) {
            (0, WHOLE) => Some(Self::Top),
            (1, WHOLE) => Some(Self::Bottom),
            _ => None,
        }
    }
}

/// A team's shot-chance table: the outfield players' (`_teamPlOfs24Table`), or a goalkeeper's
/// skill's (`_kGoalieSkillTables`, 0 to 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShotChance {
    /// `_teamPlOfs24Table`.
    Outfield,
    /// `_kGoalieSkillTables[skill]`.
    Goalie(u8),
}

impl Target for ShotChance {
    const KIND: &'static str = "shot-chance table";

    fn place(self) -> (u16, u16) {
        match self {
            Self::Outfield => (0, WHOLE),
            Self::Goalie(skill) => (u16::from(skill) + 1, WHOLE),
        }
    }

    fn at(object: u16, element: u16) -> Option<Self> {
        if element != WHOLE {
            return None;
        }
        match object.checked_sub(1) {
            None => Some(Self::Outfield),
            Some(skill) => u8::try_from(skill)
                .ok()
                .filter(|&skill| skill < GOALIE_SKILL_TABLES)
                .map(Self::Goalie),
        }
    }
}

impl Target for AnimTable {
    const KIND: &'static str = "animation table";

    fn place(self) -> (u16, u16) {
        let index = Self::ALL
            .iter()
            .position(|&table| table == self)
            .expect("every table listed");
        (u16::try_from(index).expect("33 tables"), WHOLE)
    }

    fn at(object: u16, element: u16) -> Option<Self> {
        (element == WHOLE)
            .then(|| Self::ALL.get(usize::from(object)).copied())
            .flatten()
    }
}

/// A word of a frame-index array: the array and its place in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FrameRef {
    /// The array.
    pub array: FrameArray,
    /// The word.
    pub element: u16,
}

impl Target for FrameRef {
    const KIND: &'static str = "frame-index word";

    fn place(self) -> (u16, u16) {
        (self.array as u16, self.element)
    }

    fn at(object: u16, element: u16) -> Option<Self> {
        let array = *FrameArray::ALL.get(usize::from(object))?;
        let (_, length) = array.info();
        (element < length).then_some(Self { array, element })
    }
}

/// A byte of a tactics record (`_teamTacticsTable`'s, 19 of 370 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TacticsByte {
    /// The record.
    pub tactics: u8,
    /// The byte.
    pub byte: u16,
}

impl Target for TacticsByte {
    const KIND: &'static str = "tactics byte";

    fn place(self) -> (u16, u16) {
        (u16::from(self.tactics), self.byte)
    }

    fn at(object: u16, element: u16) -> Option<Self> {
        let tactics = u8::try_from(object)
            .ok()
            .filter(|&tactics| tactics < TACTICS)?;
        (element < TACTICS_BYTES).then_some(Self {
            tactics,
            byte: element,
        })
    }
}

/// A byte of the highlight ring (`_goalBase`), or its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RingByte(pub u16);

impl Target for RingByte {
    const KIND: &'static str = "highlight ring byte";

    fn place(self) -> (u16, u16) {
        (0, self.0)
    }

    fn at(object: u16, element: u16) -> Option<Self> {
        (object == 0 && u32::from(element) <= GOAL_RING_BYTES).then_some(Self(element))
    }
}

/// A fan tile slot of the pitch's map: none, or a tile's (`SIM_FIELD_TILE_SLOT`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TileSlot(pub Option<u16>);

impl TileSlot {
    /// Written as its identity: 0 none, else its tile plus one.
    pub fn encode(self, out: &mut ByteWriter) {
        out.write_u32_be(self.0.map_or(IDENTITY_NULL, |tile| u32::from(tile) + 1));
    }

    /// Read from its identity.
    ///
    /// # Errors
    ///
    /// [`PortableError::Unresolved`] for an identity past the pitch's tiles (the unknown
    /// identity and the sentinel included), or when the bytes end.
    pub fn decode(input: &mut ByteReader<'_>) -> Result<Self, PortableError> {
        match input.read_u32_be()? {
            IDENTITY_NULL => Ok(Self(None)),
            word => u16::try_from(word - 1)
                .ok()
                .filter(|&tile| u32::from(tile) < PITCH_TILES)
                .map(|tile| Self(Some(tile)))
                .ok_or(PortableError::Unresolved {
                    kind: "pitch tile",
                    word,
                }),
        }
    }
}

/// A record of the match state in its portable layout.
pub(crate) trait Portable: Sized {
    /// Written.
    fn encode(&self, out: &mut ByteWriter);

    /// Read back.
    ///
    /// # Errors
    ///
    /// [`PortableError`] when the bytes end or an identity does not resolve.
    fn decode(input: &mut ByteReader<'_>) -> Result<Self, PortableError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An identity upstream wrote for a pointer it could not identify (`IDENTITY_UNKNOWN`): never
    /// loaded.
    const IDENTITY_UNKNOWN: u32 = u32::MAX - 1;

    /// The identity of `object`'s element `element`.
    fn word(object: u32, element: u32) -> u32 {
        (object << OBJECT_SHIFT | element) + 1
    }

    fn unresolved<T: Target + std::fmt::Debug>(word: u32) -> bool {
        matches!(
            Pointer::<T>::from_identity(word),
            Err(PortableError::Unresolved { .. })
        )
    }

    #[test]
    fn a_team_s_players_are_the_11_from_its_slot() {
        let bottom = SpritesTableSlot(TEAM_PLAYERS)
            .players()
            .expect("the bottom team's");
        assert_eq!(
            (bottom.first(), bottom.last(), bottom.len()),
            (Some(&SpriteId::Goalie2), Some(&SpriteId::Team2Player11), 11)
        );
        let last = u16::try_from(TEAM_SPRITE_SLOTS).expect("104") - TEAM_PLAYERS;
        assert!(SpritesTableSlot(last).players().is_some());
        assert_eq!(SpritesTableSlot(last + 1).players(), None, "past the table");
        assert_eq!(SpritesTableSlot(u16::MAX).players(), None);
    }

    #[test]
    fn null_and_the_sentinel_are_their_own_identities() {
        assert_eq!(Pointer::<SpriteId>::Null.identity(), 0);
        assert_eq!(Pointer::<SpriteId>::Sentinel.identity(), u32::MAX);
        assert_eq!(Pointer::<AnimTable>::from_identity(0), Ok(Pointer::Null));
        assert_eq!(
            Pointer::<AnimTable>::from_identity(u32::MAX),
            Ok(Pointer::Sentinel)
        );
        assert!(unresolved::<TacticsByte>(IDENTITY_UNKNOWN));
        assert!(unresolved::<SpritesTableSlot>(IDENTITY_UNKNOWN));
    }

    #[test]
    fn a_sprite_is_its_first_slot() {
        assert_eq!(Pointer::To(SpriteId::Team1Player2).identity(), word(1, 0));
        assert_eq!(
            Pointer::<SpriteId>::from_identity(word(26, 0)),
            Ok(Pointer::To(SpriteId::Goalie1)),
            "a slot listing it again"
        );
        assert!(unresolved::<SpriteId>(word(1, 1)), "inside a sprite");
        assert!(unresolved::<SpriteId>(word(104, 0)), "the sentinel's slot");
    }

    #[test]
    fn each_kind_resolves_within_its_objects() {
        assert_eq!(Pointer::To(TeamSide::Bottom).identity(), word(1, 0));
        assert!(unresolved::<TeamSide>(word(2, 0)));
        assert_eq!(Pointer::To(ShotChance::Outfield).identity(), word(0, 0));
        assert_eq!(Pointer::To(ShotChance::Goalie(7)).identity(), word(8, 0));
        assert!(unresolved::<ShotChance>(word(9, 0)));
        assert!(unresolved::<ShotChance>(word(1, 1)));
        assert_eq!(Pointer::To(AnimTable::ThrowInPass).identity(), word(32, 0));
        assert!(unresolved::<AnimTable>(word(33, 0)));
        assert_eq!(
            Pointer::<SpritesTableSlot>::from_identity(word(0, 104)),
            Ok(Pointer::To(SpritesTableSlot(104))),
            "the sentinel's slot"
        );
        assert!(unresolved::<SpritesTableSlot>(word(0, 105)));
        assert!(unresolved::<SpritesTableSlot>(word(1, 0)));
    }

    #[test]
    fn an_element_is_within_its_object_the_ring_s_end_included() {
        let moving = FrameRef {
            array: FrameArray::BallMovingFrameIndices,
            element: 4,
        };
        let pointer = Pointer::To(moving);
        assert_eq!(Pointer::from_identity(pointer.identity()), Ok(pointer));
        assert!(unresolved::<FrameRef>(word(
            u32::from(moving.array as u16),
            5
        )));
        assert!(unresolved::<FrameRef>(word(268, 0)));
        assert_eq!(
            Pointer::<TacticsByte>::from_identity(word(18, 369)),
            Ok(Pointer::To(TacticsByte {
                tactics: 18,
                byte: 369
            }))
        );
        assert!(unresolved::<TacticsByte>(word(19, 0)));
        assert!(unresolved::<TacticsByte>(word(0, 370)));
        assert_eq!(
            Pointer::<RingByte>::from_identity(word(0, GOAL_RING_BYTES)),
            Ok(Pointer::To(RingByte(38_000)))
        );
        assert!(unresolved::<RingByte>(word(0, GOAL_RING_BYTES + 1)));
    }

    #[test]
    fn a_tile_slot_is_a_pitch_tile_plus_one() {
        let encode = |slot: TileSlot| {
            let mut out = ByteWriter::new();
            slot.encode(&mut out);
            out.into_bytes()
        };
        let decode = |word: u32| TileSlot::decode(&mut ByteReader::new(&word.to_be_bytes()));
        assert_eq!(encode(TileSlot(None)), [0; 4]);
        assert_eq!(encode(TileSlot(Some(2309))), 2310u32.to_be_bytes());
        assert_eq!(decode(0), Ok(TileSlot(None)));
        assert_eq!(decode(PITCH_TILES), Ok(TileSlot(Some(2309))));
        assert!(decode(PITCH_TILES + 1).is_err());
        assert!(decode(u32::MAX).is_err());
        assert!(decode(IDENTITY_UNKNOWN).is_err());
        assert!(TileSlot::decode(&mut ByteReader::new(&[0; 3])).is_err());
    }
}
