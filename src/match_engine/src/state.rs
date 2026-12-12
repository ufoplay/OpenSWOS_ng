//! The match state (docs/PLAN.md M6 #1b; upstream src/sim_state.c, include/sim_state.h): every
//! global the match reads and writes, as the registry lists them, in two tiers. The SIM tier is
//! what the match reads and everything that decides it (the draw list and every sprite in it
//! included); the VIEW tier the highlight ring, which only a replay reads. Its portable encoding
//! is upstream's byte for byte ([`MatchState::to_portable`]), its checksum and layout hash too.

mod codec;
mod codes;
mod regions;
mod table;

use super::game_types::{GameState, PlayState};
use std::ops::{Index, IndexMut};

use openswos_common::{ByteReader, ByteWriter};
use openswos_hil_resource::{TeamGame, WordOrder};
use openswos_rng::Generator;

use super::ids::{AnimTable, FrameArray};
use super::portable::{
    GOAL_RING_BYTES, GOALIE_SKILL_TABLES, PITCH_TILES, Pointer, PortableError, RingByte,
    SpritesTableSlot, TACTICS, TeamSide,
};
use super::records::Sprite;
use super::sound::Cues;
use super::sprites::{SPRITES, SpriteId, TEAM_PLAYERS, TEAM_SPRITE_SLOTS};

pub use codes::{Arrival, BenchMenu, BreakStep, CardShown, RefereeState, ReplayState, TackleState};
pub use regions::*;

/// The highlight ring's bytes, as an array's length.
pub const GOAL_RING_LEN: usize = GOAL_RING_BYTES as usize;

/// The top team's players' sprites' team number (`teamNumber`), the bottom team's.
const TOP_TEAM: i16 = 1;

/// See [`TOP_TEAM`].
const BOTTOM_TEAM: i16 = 2;

/// A gameplay mod's match words (`MOD_MATCH_WORDS`).
pub const MOD_MATCH_WORDS: usize = 32;

/// A team's game record's bytes, a blank one's.
const TEAM_GAME_BYTES: usize = 1018;

/// The FNV-1a hash's offset basis (`SimState_Hash`, `SimState_LayoutHash`).
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

/// The FNV-1a hash's prime.
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// A region's flag: the VIEW tier (`SIM_VIEW`).
const FLAG_VIEW: u32 = 0x2;

/// A region's flag: there only while a gameplay mod keeps match words (`SIM_OPTIONAL`).
const FLAG_OPTIONAL: u32 = 0x8;

/// A region's flag: a long bench's (`SIM_LONGBENCH`), never in the layout hash.
const FLAG_LONG_BENCH: u32 = 0x10;

/// The tiers of the state a save, a load or a hash covers (`SIM_TIER_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tiers(u8);

impl Tiers {
    /// The SIM tier (`SIM_TIER_SIM`).
    pub const SIM: Self = Self(1);
    /// The VIEW tier (`SIM_TIER_VIEW`).
    pub const VIEW: Self = Self(2);
    /// Both (`SIM_TIER_ALL`).
    pub const ALL: Self = Self(Self::SIM.0 | Self::VIEW.0);

    /// Whether these tiers include all of `other`'s.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

/// How the state is written: as a save carries it, or as the checksum counts it (a HUD
/// sprite's display fields 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Encoding {
    /// A save's or a resync's.
    Saved,
    /// The checksum's.
    Hashed,
}

impl Encoding {
    /// `sprite` as this encoding writes it, `hud` whether it is the HUD's.
    fn sprite(self, sprite: &Sprite, hud: bool) -> Sprite {
        match self {
            Self::Hashed if hud => sprite.hashed_as_hud(),
            Self::Saved | Self::Hashed => *sprite,
        }
    }
}

/// The two random generators (`_seed`, `_randXorIndex`, `_randXorKey`; the second's).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Generators {
    /// `Rand`'s.
    pub primary: Generator,
    /// `Rand2`'s.
    pub secondary: Generator,
}

/// The match's sprites, by their identity.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Sprites([Sprite; SPRITES]);

impl Default for Sprites {
    fn default() -> Self {
        Self([Sprite::default(); SPRITES])
    }
}

/// The place of `sprite` in [`SpriteId::ALL`].
fn sprite_index(sprite: SpriteId) -> usize {
    SpriteId::ALL
        .iter()
        .position(|&listed| listed == sprite)
        .expect("every sprite listed")
}

impl Index<SpriteId> for Sprites {
    type Output = Sprite;

    fn index(&self, sprite: SpriteId) -> &Sprite {
        &self.0[sprite_index(sprite)]
    }
}

impl IndexMut<SpriteId> for Sprites {
    fn index_mut(&mut self, sprite: SpriteId) -> &mut Sprite {
        &mut self.0[sprite_index(sprite)]
    }
}

/// Which optional regions a state has: a long bench's places (the match's teams decide it at
/// the kick-off), a gameplay mod's words.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Shape {
    /// A long bench.
    pub long_bench: bool,
    /// A mod's match words.
    pub mod_words: bool,
}

/// What the match keeps outside upstream's registry that it reads back: the overlay's flag
/// (`_overlayActiveFlag`: the pause copies it into its backup, `_overlayFlagBackup`), the team
/// last booked (`_lastTeamBooked`: the referee and the HUD read it), the audio's flag the
/// ball's sounds are gated by (`_audioDbgFlagA`: the audio's, set each frame; 0 without one),
/// the opponent's squad's page the bench shows. Not in the portable encoding.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Unregistered {
    /// `_overlayActiveFlag`.
    pub overlay_active: u16,
    /// `_lastTeamBooked`.
    pub last_team_booked: Pointer<TeamSide>,
    /// `_audioDbgFlagA`.
    pub audio_flag: u8,
    /// The opponent's squad's page shown from the bench (src/bench_subs.c `s_opponentPage`).
    pub opponent_page: u16,
}

/// A match's state (`g_simStateRegions`, and what the match keeps outside it).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct MatchState {
    /// The random generators.
    pub generators: Generators,
    /// The clock.
    pub clock: Clock,
    /// The input latch.
    pub input: InputLatch,
    /// The match's flow.
    pub flow: Flow,
    /// The camera.
    pub camera: Camera,
    /// The ball's and players' bookkeeping.
    pub ball: BallBook,
    /// The computer's play.
    pub ai: Ai,
    /// The teams.
    pub teams: Teams,
    /// The sprites.
    pub sprites: Sprites,
    /// The referee.
    pub referee: Referee,
    /// The controls.
    pub controls: Controls,
    /// The bench.
    pub bench: Bench,
    /// A long bench's places, none without one.
    pub long_bench: Option<LongBench>,
    /// The penalty shoot-out.
    pub penalties: Penalties,
    /// The instant replay.
    pub replay: Replay,
    /// The crowd.
    pub crowd: Crowd,
    /// The advertising boards.
    pub adverts: Adverts,
    /// The crowd's animation.
    pub animation: Animation,
    /// The draw list.
    pub draw_list: DrawList,
    /// The highlight ring (VIEW).
    pub highlights: Highlights,
    /// The result's panel.
    pub result: ResultPanel,
    /// A gameplay mod's words, none without one.
    pub mod_words: Option<[u32; MOD_MATCH_WORDS]>,
    /// What the match keeps outside the registry.
    pub unregistered: Unregistered,
    /// The cues it sends the audio, not its state.
    pub cues: Cues,
}

/// A blank highlight ring.
fn blank_ring() -> Box<[u8; GOAL_RING_LEN]> {
    Box::new([0; GOAL_RING_LEN])
}

/// A blank team game record.
fn blank_team_game() -> TeamGame {
    TeamGame::read(&mut ByteReader::new(&[0; TEAM_GAME_BYTES]), WordOrder::Big)
        .expect("a record of its bytes")
}

impl MatchState {
    /// Whether the ball is in play (`_gameStatePl == ST_GAME_IN_PROGRESS`).
    pub(crate) fn in_play(&self) -> bool {
        PlayState::of_word(self.flow.game_state_pl) == Some(PlayState::InProgress)
    }

    /// The game's state, none for a code of no state.
    pub(crate) fn game_state(&self) -> Option<GameState> {
        GameState::of_word(self.flow.game_state)
    }

    /// A blank state of `shape`.
    #[must_use]
    pub(crate) fn of_shape(shape: Shape) -> Self {
        Self {
            long_bench: shape.long_bench.then(LongBench::default),
            mod_words: shape.mod_words.then_some([0; MOD_MATCH_WORDS]),
            ..Self::default()
        }
    }

    /// The state of `shape` as the game holds it before a match (upstream's static data and
    /// `InitSkinAndDefaultPointers`): each team's sprites' table its own (the top team's the
    /// table's first eleven slots, the bottom team's the next), each of its players' sprites
    /// its team's number and his ordinal, the highlights' ring its whole buffer.
    ///
    /// # Panics
    ///
    /// Never: the sprites' table holds both teams' eleven, the ring's end is a ring's byte.
    #[must_use]
    pub fn at_start(shape: Shape) -> Self {
        let mut state = Self::of_shape(shape);
        for (side, (first, number)) in [(0, TOP_TEAM), (TEAM_PLAYERS, BOTTOM_TEAM)]
            .into_iter()
            .enumerate()
        {
            let table = Pointer::To(SpritesTableSlot(first));
            let data = if side == 0 {
                &mut state.teams.top_team_data
            } else {
                &mut state.teams.bottom_team_data
            };
            data.sprites_table = table;
            let players = SpritesTableSlot(first).players().expect("eleven sprites");
            for (ordinal, player) in (1..).zip(players) {
                state.sprites[player].team_number = number;
                state.sprites[player].player_ordinal = ordinal;
            }
        }
        state.highlights.goal_base_ptr = Pointer::To(RingByte(0));
        // The ring's end (`goalBase` + `GOAL_RING_BYTES`).
        let end = u16::try_from(GOAL_RING_BYTES).expect("a ring's byte");
        state.highlights.next_goal_ptr = Pointer::To(RingByte(end));
        state
    }

    /// Its optional regions.
    #[must_use]
    pub fn shape(&self) -> Shape {
        Shape {
            long_bench: self.long_bench.is_some(),
            mod_words: self.mod_words.is_some(),
        }
    }

    /// Its regions of `tiers` in the portable encoding (`SimState_SavePortable`).
    #[must_use]
    pub fn to_portable(&self, tiers: Tiers) -> Vec<u8> {
        let mut out = ByteWriter::new();
        self.encode_regions(tiers, Encoding::Saved, &mut out);
        out.into_bytes()
    }

    /// The state of `shape` whose regions of `tiers` are `bytes` (`SimState_LoadPortable`),
    /// the others blank, its unregistered part too.
    ///
    /// # Errors
    ///
    /// [`PortableError`] when the bytes are not the regions' (short, long, or an identity that
    /// resolves to nothing).
    pub fn from_portable(bytes: &[u8], tiers: Tiers, shape: Shape) -> Result<Self, PortableError> {
        let mut state = Self::of_shape(shape);
        let mut input = ByteReader::new(bytes);
        Self::decode_regions(&mut state, tiers, &mut input)?;
        input.finish()?;
        Ok(state)
    }

    /// Its checksum over `tiers` (`SimState_Hash`): FNV-1a of the portable encoding, a HUD
    /// sprite's display fields counted 0.
    #[must_use]
    pub fn hash(&self, tiers: Tiers) -> u64 {
        let mut out = ByteWriter::new();
        self.encode_regions(tiers, Encoding::Hashed, &mut out);
        mix_bytes(FNV_OFFSET, &out.into_bytes())
    }
}

/// `bytes` mixed into FNV-1a hash `hash`.
fn mix_bytes(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
    })
}

/// `value`'s big-endian bytes mixed into `hash`.
fn mix_u32(hash: u64, value: u32) -> u64 {
    mix_bytes(hash, &value.to_be_bytes())
}

/// A layout field's type (`SimFieldType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum FieldType {
    /// `SIM_FIELD_BYTES`.
    Bytes = 0,
    /// `SIM_FIELD_WORD16`.
    Word16 = 1,
    /// `SIM_FIELD_WORD32`.
    Word32 = 2,
    /// `SIM_FIELD_POINTER`.
    Pointer = 3,
    /// `SIM_FIELD_TILE_SLOT`.
    TileSlot = 4,
    /// `SIM_FIELD_LOCAL16`.
    Local16 = 5,
    /// `SIM_FIELD_LOCAL32`.
    Local32 = 6,
}

/// A pointer field's kind (`SIM_PTR_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum PointerKind {
    /// No pointer.
    None = 0,
    /// `SIM_PTR_SPRITE`.
    Sprite = 1,
    /// `SIM_PTR_TEAM_INFO`.
    TeamInfo = 2,
    /// `SIM_PTR_TEAM_GAME`.
    TeamGame = 3,
    /// `SIM_PTR_TEAM_STATS`.
    TeamStats = 4,
    /// `SIM_PTR_SPRITES_TABLE`.
    SpritesTable = 5,
    /// `SIM_PTR_SHOT_CHANCE`.
    ShotChance = 6,
    /// `SIM_PTR_ANIM_TABLE`.
    AnimTable = 7,
    /// `SIM_PTR_FRAME_INDICES`.
    FrameIndices = 8,
    /// `SIM_PTR_GOAL_RING`.
    GoalRing = 9,
    /// `SIM_PTR_TACTICS`.
    Tactics = 10,
}

/// A run of a layout: its type, count and pointer kind (`SimField`).
type Field = (FieldType, u32, PointerKind);

/// A word run.
const fn words(count: u32) -> Field {
    (FieldType::Word16, count, PointerKind::None)
}

/// A long-word run.
const fn longs(count: u32) -> Field {
    (FieldType::Word32, count, PointerKind::None)
}

/// A byte run.
const fn bytes(count: u32) -> Field {
    (FieldType::Bytes, count, PointerKind::None)
}

/// A pointer of `kind`.
const fn pointer(kind: PointerKind) -> Field {
    (FieldType::Pointer, 1, kind)
}

/// A sprite's runs (`k_spriteFields`).
const SPRITE_FIELDS: [Field; 15] = [
    words(3),
    pointer(PointerKind::AnimTable),
    words(1),
    bytes(2),
    words(2),
    pointer(PointerKind::FrameIndices),
    words(4),
    longs(3),
    words(2),
    longs(3),
    words(2),
    bytes(6),
    words(3),
    longs(1),
    words(16),
];

/// A HUD sprite's runs (`k_hudSpriteFields`): its `x` and `onScreen` local.
const HUD_SPRITE_FIELDS: [Field; 18] = [
    words(3),
    pointer(PointerKind::AnimTable),
    words(1),
    bytes(2),
    words(2),
    pointer(PointerKind::FrameIndices),
    words(4),
    (FieldType::Local32, 1, PointerKind::None),
    longs(2),
    words(2),
    longs(3),
    words(2),
    bytes(6),
    words(3),
    longs(1),
    words(3),
    (FieldType::Local16, 1, PointerKind::None),
    words(12),
];

/// A team's match info's runs (`k_teamInfoFields`).
const TEAM_INFO_FIELDS: [Field; 19] = [
    pointer(PointerKind::TeamInfo),
    words(3),
    pointer(PointerKind::TeamGame),
    pointer(PointerKind::TeamStats),
    words(1),
    pointer(PointerKind::SpritesTable),
    pointer(PointerKind::ShotChance),
    words(2),
    pointer(PointerKind::Sprite),
    pointer(PointerKind::Sprite),
    words(4),
    bytes(4),
    words(4),
    bytes(10),
    words(1),
    pointer(PointerKind::Sprite),
    words(14),
    pointer(PointerKind::Sprite),
    words(18),
];

/// A team game record's bytes after its words (`teamName` .. its 16 players).
const TEAM_GAME_TAIL: u32 = 996;

/// A team game record's runs (`k_teamGameFields`).
const TEAM_GAME_FIELDS: [Field; 2] = [words(11), bytes(TEAM_GAME_TAIL)];

/// A scorer's goal's time bytes.
const GOAL_TIME: u32 = 4;

/// A scorer's runs (`k_scorerFields`): its three words, then each goal's type and time.
const SCORER_FIELDS: [Field; 21] = [
    words(3),
    words(1),
    bytes(GOAL_TIME),
    words(1),
    bytes(GOAL_TIME),
    words(1),
    bytes(GOAL_TIME),
    words(1),
    bytes(GOAL_TIME),
    words(1),
    bytes(GOAL_TIME),
    words(1),
    bytes(GOAL_TIME),
    words(1),
    bytes(GOAL_TIME),
    words(1),
    bytes(GOAL_TIME),
    words(1),
    bytes(GOAL_TIME),
    words(1),
    bytes(GOAL_TIME),
];

/// A byte's run (`k_bytes`).
const BYTE_FIELD: [Field; 1] = [bytes(1)];

/// A word's run (`k_word16`).
const WORD_FIELD: [Field; 1] = [words(1)];

/// A long word's run (`k_word32`).
const LONG_FIELD: [Field; 1] = [longs(1)];

/// A tile slot's run (`k_tileSlot`).
const TILE_FIELD: [Field; 1] = [(FieldType::TileSlot, 1, PointerKind::None)];

/// A sprite pointer (`k_ptrSprite`).
const SPRITE_POINTER: [Field; 1] = [pointer(PointerKind::Sprite)];

/// A team info pointer (`k_ptrTeamInfo`).
const TEAM_INFO_POINTER: [Field; 1] = [pointer(PointerKind::TeamInfo)];

/// A team game pointer (`k_ptrTeamGame`).
const TEAM_GAME_POINTER: [Field; 1] = [pointer(PointerKind::TeamGame)];

/// A tactics pointer (`k_ptrTactics`).
const TACTICS_POINTER: [Field; 1] = [pointer(PointerKind::Tactics)];

/// A highlight ring pointer (`k_ptrGoalRing`).
const GOAL_RING_POINTER: [Field; 1] = [pointer(PointerKind::GoalRing)];

/// A region's layout (`SimLayout`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layout {
    /// `k_bytes`.
    Bytes,
    /// `k_word16`.
    Word16,
    /// `k_word32`.
    Word32,
    /// `k_tileSlot`.
    TileSlot,
    /// `k_ptrSprite`.
    PointerSprite,
    /// `k_ptrTeamInfo`.
    PointerTeamInfo,
    /// `k_ptrTeamGame`.
    PointerTeamGame,
    /// `k_ptrTactics`.
    PointerTactics,
    /// `k_ptrGoalRing`.
    PointerGoalRing,
    /// `k_sprite`.
    Sprite,
    /// `k_hudSprite`.
    HudSprite,
    /// `k_teamInfo`.
    TeamInfo,
    /// `k_teamGame`.
    TeamGame,
    /// `k_scorer`.
    Scorer,
}

impl Layout {
    /// Its runs.
    fn fields(self) -> &'static [Field] {
        match self {
            Self::Bytes => &BYTE_FIELD,
            Self::Word16 => &WORD_FIELD,
            Self::Word32 => &LONG_FIELD,
            Self::TileSlot => &TILE_FIELD,
            Self::PointerSprite => &SPRITE_POINTER,
            Self::PointerTeamInfo => &TEAM_INFO_POINTER,
            Self::PointerTeamGame => &TEAM_GAME_POINTER,
            Self::PointerTactics => &TACTICS_POINTER,
            Self::PointerGoalRing => &GOAL_RING_POINTER,
            Self::Sprite => &SPRITE_FIELDS,
            Self::HudSprite => &HUD_SPRITE_FIELDS,
            Self::TeamInfo => &TEAM_INFO_FIELDS,
            Self::TeamGame => &TEAM_GAME_FIELDS,
            Self::Scorer => &SCORER_FIELDS,
        }
    }
}

/// The registry's layout hash (`SimState_LayoutHash`): each region in it (a mod's words only
/// while `mod_words`, a long bench's never) by its name, portable bytes, flags and runs; the
/// identities' tables by their names and lengths; the sprites' slots, the tactics, the
/// goalkeepers' tables, the pitch's tiles. Two builds whose states encode alike hash alike.
#[must_use]
pub fn layout_hash(mod_words: bool) -> u64 {
    let mut hash = FNV_OFFSET;
    for &(name, portable, flags, layout) in &table::REGION_TABLE {
        if (flags & FLAG_OPTIONAL != 0 && !mod_words) || flags & FLAG_LONG_BENCH != 0 {
            continue;
        }
        hash = mix_bytes(hash, name.as_bytes());
        hash = mix_bytes(hash, &[0]);
        hash = mix_u32(hash, portable);
        hash = mix_u32(hash, flags);
        // Faithful to the original: no region is disabled outside its rollback rig.
        hash = mix_u32(hash, 0);
        for &(kind, count, pointer) in layout.fields() {
            hash = mix_u32(hash, kind as u32);
            hash = mix_u32(hash, count);
            hash = mix_u32(hash, pointer as u32);
        }
    }
    for table in AnimTable::ALL {
        hash = mix_bytes(hash, table.name().as_bytes());
        hash = mix_bytes(hash, &[0]);
    }
    for array in FrameArray::ALL {
        let (name, length) = array.info();
        hash = mix_bytes(hash, name.as_bytes());
        hash = mix_bytes(hash, &[0]);
        hash = mix_u32(hash, u32::from(length));
    }
    hash = mix_u32(hash, u32::try_from(TEAM_SPRITE_SLOTS).expect("104 slots"));
    hash = mix_u32(hash, u32::from(TACTICS));
    hash = mix_u32(hash, u32::from(GOALIE_SKILL_TABLES));
    mix_u32(hash, PITCH_TILES)
}

/// Whether region flags `flags` are the VIEW tier's.
#[must_use]
const fn is_view(flags: u32) -> bool {
    flags & FLAG_VIEW != 0
}

/// The registry's regions: each one's name, portable bytes and whether it is the VIEW tier's.
#[must_use]
pub fn regions() -> Vec<(&'static str, u32, bool)> {
    table::REGION_TABLE
        .iter()
        .map(|&(name, portable, flags, _)| (name, portable, is_view(flags)))
        .collect()
}

#[cfg(test)]
mod tests {
    use openswos_math::Fixed;

    use super::*;
    use crate::portable::{Pointer, TeamSide};

    /// The VIEW tier's bytes: the ring, its four pointers, its two words.
    const VIEW_BYTES: usize = GOAL_RING_LEN + 4 * 4 + 2 * 2;

    /// The SIM tier's bytes without a long bench or a mod's words (upstream's regions at the pin;
    /// the online shoot-out's keeper's dive, `g_modKeeperDive`, its 14 since 2026-11).
    const SIM_BYTES: usize = 15_032;

    /// A long bench's bytes: 2 × 10 places of 61, their ordinals and names' lengths.
    const LONG_BENCH_BYTES: usize = 1220 + 20 + 20;

    #[test]
    fn a_state_s_tiers_are_their_regions_bytes() {
        let blank = MatchState::default();
        assert_eq!(blank.to_portable(Tiers::VIEW).len(), VIEW_BYTES);
        assert_eq!(blank.to_portable(Tiers::SIM).len(), SIM_BYTES);
        assert_eq!(blank.to_portable(Tiers::ALL).len(), SIM_BYTES + VIEW_BYTES);
        let full = MatchState::of_shape(Shape {
            long_bench: true,
            mod_words: true,
        });
        assert_eq!(
            full.to_portable(Tiers::SIM).len(),
            SIM_BYTES + LONG_BENCH_BYTES + 4 * MOD_MATCH_WORDS
        );
        assert_eq!(
            full.shape(),
            Shape {
                long_bench: true,
                mod_words: true
            }
        );
        assert!(Tiers::ALL.contains(Tiers::VIEW));
        assert!(!Tiers::SIM.contains(Tiers::VIEW));
    }

    #[test]
    fn a_state_reads_back_what_it_writes() {
        let mut state = MatchState::of_shape(Shape {
            long_bench: true,
            mod_words: false,
        });
        state.generators.secondary.xor_key = 7;
        state.flow.game_state = 0x1234;
        state.camera.camera_x = Fixed::from_parts(-3, 9);
        state.sprites[SpriteId::Ball].z = Fixed::from_raw(77);
        state.teams.top_team_data.opponents_team = Pointer::To(TeamSide::Bottom);
        state.highlights.goal_base[GOAL_RING_LEN - 1] = 5;
        if let Some(long_bench) = &mut state.long_bench {
            long_bench.lb_ordinals[19] = 3;
        }
        let bytes = state.to_portable(Tiers::ALL);
        assert_eq!(
            MatchState::from_portable(&bytes, Tiers::ALL, state.shape()),
            Ok(state.clone())
        );
        let sim =
            MatchState::from_portable(&state.to_portable(Tiers::SIM), Tiers::SIM, state.shape())
                .expect("the SIM tier");
        assert_eq!(sim.highlights, Highlights::default(), "the VIEW tier blank");
        assert_eq!(sim.flow, state.flow);
        assert!(MatchState::from_portable(&bytes[1..], Tiers::ALL, state.shape()).is_err());
        assert!(MatchState::from_portable(&bytes, Tiers::ALL, Shape::default()).is_err());
    }

    #[test]
    fn the_checksum_counts_a_hud_sprite_s_display_fields_as_0() {
        let state = MatchState::default();
        let mut hud = state.clone();
        hud.sprites[SpriteId::CurrentTime].x = Fixed::from_parts(40, 0);
        hud.sprites[SpriteId::CurrentTime].on_screen = 1;
        assert_eq!(hud.hash(Tiers::SIM), state.hash(Tiers::SIM));
        assert_ne!(hud.to_portable(Tiers::SIM), state.to_portable(Tiers::SIM));
        let mut ball = state.clone();
        ball.sprites[SpriteId::Ball].x = Fixed::from_parts(40, 0);
        assert_ne!(ball.hash(Tiers::SIM), state.hash(Tiers::SIM));
        assert_eq!(
            state.hash(Tiers::VIEW),
            mix_bytes(FNV_OFFSET, &state.to_portable(Tiers::VIEW))
        );
    }

    #[test]
    fn the_layout_hash_counts_a_mod_s_words_only_while_on() {
        assert_ne!(layout_hash(false), layout_hash(true));
        assert_eq!(layout_hash(false), layout_hash(false));
        let listed = regions();
        assert_eq!(listed.len(), table::REGIONS);
        assert_eq!(listed[0], ("_seed", 1, false));
        assert!(
            listed
                .iter()
                .any(|&(name, _, view)| name == "_goalBase" && view)
        );
        assert_eq!(HUD_SPRITES.len(), 41);
    }

    #[test]
    fn a_match_s_start_numbers_each_team_s_sprites_its_ring_whole() {
        let state = MatchState::at_start(Shape::default());
        let tables = [
            &state.teams.top_team_data.sprites_table,
            &state.teams.bottom_team_data.sprites_table,
        ];
        for (table, (first, number)) in tables
            .into_iter()
            .zip([(0, TOP_TEAM), (TEAM_PLAYERS, BOTTOM_TEAM)])
        {
            assert_eq!(*table, Pointer::To(SpritesTableSlot(first)));
            let players = SpritesTableSlot(first).players().expect("eleven sprites");
            let numbered: Vec<(i16, i16)> = players
                .iter()
                .map(|&player| {
                    (
                        state.sprites[player].team_number,
                        state.sprites[player].player_ordinal,
                    )
                })
                .collect();
            let expected: Vec<(i16, i16)> = (1..=11).map(|ordinal| (number, ordinal)).collect();
            assert_eq!(numbered, expected);
        }
        assert_eq!(state.highlights.goal_base_ptr, Pointer::To(RingByte(0)));
        assert_eq!(
            state.highlights.next_goal_ptr,
            Pointer::To(RingByte(
                u16::try_from(GOAL_RING_BYTES).expect("a ring's byte")
            ))
        );
        assert_eq!(state.shape(), Shape::default());
    }
}
