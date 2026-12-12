//! The match engine's tests' harness: random match states as upstream's registry lays them out
//! (every run's bytes random, every pointer a random identity of its kind, a fan tile slot a
//! random tile's), and an engine function run on a state on both sides, the states after it
//! compared byte for byte.
#![allow(dead_code)]

pub mod start;

use openswos_common::{BugFixes, ByteReader};
use openswos_core::match_engine::ids::FrameArray;
use openswos_core::match_engine::kit_variants::KitRule;
use openswos_core::match_engine::player_positioning::TacticsTable;
use openswos_core::match_engine::portable::{Pointer, RingByte, SpritesTableSlot, TeamSide};
use openswos_core::match_engine::rules::{BenchPlaces, MatchRules};
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{
    GOAL_RING_LEN, HUD_SPRITES, MatchState, ReplayState, Shape, Tiers,
};
use openswos_game_style::Amiga50Hz;
use openswos_game_style::GameStyle;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{
    BenchSetup, EndBuild, FacesSetup, FormSetup, KeyQueueSetup, KickOffSetup, MatchExtra, MatchFn,
    MatchSetup, StartBuild, TACTICS_RECORD, TACTICS_SLOTS, TeamBuild,
};
use openswos_oracle::match_state::SimRegion;
use openswos_tac_resource::TeamTactics;
use proptest::prelude::*;

/// `SIM_FIELD_POINTER`.
const POINTER: u8 = 3;

/// `SIM_FIELD_TILE_SLOT`.
const TILE: u8 = 4;

/// A run's bytes per count: bytes, words, longs, (pointer: 4), (tile: 4), local words, local
/// longs.
const WIDTHS: [usize; 7] = [1, 2, 4, 4, 4, 2, 4];

/// `SIM_VIEW`.
pub const VIEW: u32 = 0x2;

/// `SIM_OPTIONAL`.
const OPTIONAL: u32 = 0x8;

/// `SIM_LONGBENCH`.
const LONG_BENCH: u32 = 0x10;

/// The sprites' table's slots, its sentinel's past them.
const SPRITE_SLOTS: u32 = 104;

/// The highlight ring's bytes.
const RING: u32 = 38_000;

/// The pitch's tiles.
const TILES: u32 = 2310;

/// The tactics records and their bytes.
const TACTICS: (u32, u32) = (19, 370);

/// The shot-chance tables: the outfield players' and 8 goalkeepers'.
const SHOT_CHANCES: u32 = 9;

/// The animation tables.
const ANIM_TABLES: u32 = 33;

/// The null identity, the sentinel's, the unknown's.
const NULL: u32 = 0;

/// See [`NULL`].
const SENTINEL: u32 = u32::MAX;

/// See [`NULL`].
pub const UNKNOWN: u32 = u32::MAX - 1;

/// A tiny generator of the random bytes (xorshift64*): a state is 50 kB, too many for
/// proptest's own.
pub struct Bytes(pub u64);

impl Bytes {
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn word(&mut self) -> u32 {
        let [.., a, b, c, d] = self.next().to_be_bytes();
        u32::from_be_bytes([a, b, c, d])
    }
}

/// A random identity of pointer kind `kind`: now and then null or the sentinel.
pub fn identity(kind: u8, random: &mut Bytes) -> u32 {
    let (pick, object_pick, element_pick) = (random.word(), random.word(), random.word());
    match pick % 16 {
        0 => return NULL,
        1 => return SENTINEL,
        _ => {}
    }
    let (object, element) = match kind {
        1 => (object_pick % SPRITE_SLOTS, 0),
        2..=4 => (object_pick % 2, 0),
        5 => (0, element_pick % (SPRITE_SLOTS + 1)),
        6 => (object_pick % SHOT_CHANCES, 0),
        7 => (object_pick % ANIM_TABLES, 0),
        8 => {
            let arrays = u32::try_from(FrameArray::ALL.len()).expect("268");
            let array = object_pick % arrays;
            let (_, length) = FrameArray::ALL[usize::try_from(array).expect("268")].info();
            (array, element_pick % u32::from(length))
        }
        9 => (0, element_pick % (RING + 1)),
        10 => (object_pick % TACTICS.0, element_pick % TACTICS.1),
        _ => panic!("no kind {kind}"),
    };
    (object << 16 | element) + 1
}

/// Whether region flags `flags` are in a state of `tiers` and `shape`.
pub fn active(flags: u32, tiers: u32, shape: Shape) -> bool {
    let tier = if flags & VIEW != 0 { 2 } else { 1 };
    (flags & OPTIONAL == 0 || shape.mod_words)
        && (flags & LONG_BENCH == 0 || shape.long_bench)
        && tiers & tier != 0
}

/// Random portable bytes of `regions` for `tiers` and `shape`, and where each pointer's
/// identity is.
pub fn random_bytes(
    regions: &[SimRegion],
    tiers: u32,
    shape: Shape,
    random: &mut Bytes,
) -> (Vec<u8>, Vec<usize>) {
    let (mut bytes, mut pointers) = (Vec::new(), Vec::new());
    for region in regions {
        if !active(region.flags, tiers, shape) {
            continue;
        }
        for _ in 0..region.elements {
            for &(kind, count, pointer) in &region.runs {
                match kind {
                    POINTER => {
                        pointers.push(bytes.len());
                        bytes.extend(identity(pointer, random).to_be_bytes());
                    }
                    TILE => bytes.extend((random.word() % (TILES + 1)).to_be_bytes()),
                    _ => {
                        let width = WIDTHS[usize::from(kind)];
                        for _ in 0..usize::from(count) * width {
                            bytes.push(random.word().to_be_bytes()[0]);
                        }
                    }
                }
            }
        }
    }
    (bytes, pointers)
}

/// A tactics record's cells' bytes: after its name, 10 players' 35.
const CELLS: std::ops::Range<usize> = 9..359;

/// The shift of a cell's column, the columns on the pitch, a cell's row's bits.
const COLUMN_SHIFT: u32 = 4;

/// See [`COLUMN_SHIFT`].
const COLUMNS: u8 = 15;

/// See [`COLUMN_SHIFT`].
const ROW_BITS: u8 = 0xF;

/// A tactics record's byte of its ball-out-of-play tactics.
const BALL_OUT_OF_PLAY: usize = 369;

/// The tactic slots, as a byte.
const SLOTS: u8 = 18;

/// The match's tactics drawn from `seed`: every cell's column on the pitch, its ball-out-of-play
/// tactics a slot; ours and upstream's records.
pub fn tactics(seed: u64) -> (TacticsTable, [[u8; TACTICS_RECORD]; TACTICS_SLOTS]) {
    let mut word = seed | 1;
    let mut next = || {
        word ^= word << 13;
        word ^= word >> 7;
        word ^= word << 17;
        word.to_le_bytes()[0]
    };
    let records: [[u8; TACTICS_RECORD]; TACTICS_SLOTS] = std::array::from_fn(|_| {
        let mut record = [0; TACTICS_RECORD];
        for (at, byte) in record.iter_mut().enumerate() {
            let drawn = next();
            *byte = if CELLS.contains(&at) {
                ((drawn >> COLUMN_SHIFT) % COLUMNS) << COLUMN_SHIFT | drawn & ROW_BITS
            } else if at == BALL_OUT_OF_PLAY {
                drawn % SLOTS
            } else {
                drawn
            };
        }
        record
    });
    let table =
        TacticsTable(records.map(|record| {
            TeamTactics::read(&mut ByteReader::new(&record)).expect("a tactics record")
        }));
    (table, records)
}

/// A place drawn anywhere, kept within [`SPAN`] from [`SPAN_START`]: no two points a word's
/// range apart, where upstream's difference (`CalculateDeltaXAndY`) is undefined (its absolute
/// value of -32768).
pub fn bounded(at: i16) -> i16 {
    at.rem_euclid(SPAN) + SPAN_START
}

/// See [`bounded`].
const SPAN: i16 = 3000;

/// See [`bounded`].
const SPAN_START: i16 = -1000;

/// `state`'s sprites' places kept within [`bounded`]'s span.
pub fn bound_sprites(state: &mut MatchState) {
    for sprite in SpriteId::ALL {
        let placed = &mut state.sprites[sprite];
        placed.x = placed.x.with_whole(bounded(placed.x.whole()));
        placed.y = placed.y.with_whole(bounded(placed.y.whole()));
    }
}

/// A random match state of `shape`: both tiers' random bytes, decoded.
pub fn random_state(oracle: &mut Oracle, seed: u64, shape: Shape) -> MatchState {
    let regions = oracle.sim_regions();
    let mut random = Bytes(seed);
    let (bytes, _) = random_bytes(&regions, 3, shape, &mut random);
    let mut state =
        MatchState::from_portable(&bytes, Tiers::ALL, shape).expect("a random state decodes");
    state.unregistered.overlay_active = u16::try_from(random.word() % 2).expect("a bit");
    state.unregistered.last_team_booked = team_of(u8::try_from(random.word() % 4).expect("a code"));
    state
}

/// `TWEAK_CPU_CARDS`.
const TWEAK_CPU_CARDS: u32 = 1;

/// `TWEAK_MORE_FOULS`.
const TWEAK_MORE_FOULS: u32 = 1 << 3;

/// `TWEAK_STRONGER_GOALKEEPER_AI`.
const TWEAK_STRONGER_KEEPERS: u32 = 1 << 5;

/// `TWEAK_CONTEST_OWN_RATINGS`.
const TWEAK_CONTEST_OWN_RATINGS: u32 = 1 << 7;

/// `TWEAK_NO_TEAMMATE_TACKLES`.
const TWEAK_NO_TEAMMATE_TACKLES: u32 = 1 << 1;

/// `TWEAK_TACKLE_CONTROLLED_PLAYER`.
const TWEAK_TACKLE_CONTROLLED_PLAYER: u32 = 1 << 2;

/// `WRULE_CPU_CARDS`'s bit.
const WRULE_CPU_CARDS: u32 = 1 << 1;

/// `WRULE_STOPPAGE`'s bit.
const WRULE_STOPPAGE: u32 = 1;

/// `TWEAK_AI_INJURY_SUBS`'s bit.
const TWEAK_AI_INJURY_SUBS: u32 = 1 << 4;

/// `WRULE_OPPONENT_SQUAD`'s bit.
const WRULE_OPPONENT_SQUAD: u32 = 1 << 5;

/// What a call runs in: a game style, the rules, whether the computer's sides are booked by a
/// world's rule (else by the tweak).
#[derive(Debug, Clone)]
pub struct Setting {
    /// The game style.
    pub style: &'static dyn GameStyle,
    /// The rules.
    pub rules: MatchRules,
    /// Whether the computer's bookings are a world's rule's.
    pub cpu_cards_by_world: bool,
    /// The world the match is played in and how.
    pub world: WorldSetting,
    /// Whether the HUD sprites' display-local fields (`x`, `onScreen`) are left out of the
    /// comparison, as the checksum leaves them out: the view places them.
    pub display_local_ignored: bool,
    /// The tactics records of each engine slot, none for upstream's as compiled.
    pub tactics: Option<[[u8; TACTICS_RECORD]; TACTICS_SLOTS]>,
    /// What the players' form is rolled from, none to leave it.
    pub form: Option<FormSetup>,
    /// The faces the players' pictures are drawn with, none to leave them.
    pub faces: Option<FacesSetup>,
    /// The keyboard's queue, none to leave it.
    pub keys: Option<KeyQueueSetup>,
    /// The teams as they kicked off, none to leave them.
    pub kick_off: Option<KickOffSetup>,
    /// What an in-game team is built from, none for the other calls.
    pub team_build: Option<TeamBuild>,
    /// What a match is started from, none for the other calls.
    pub start_build: Option<StartBuild>,
    /// What a match's end is kept in, none for the other calls.
    pub end_build: Option<EndBuild>,
    /// Whether the highlights are asked for (a frame step's).
    pub go_into_highlights: bool,
}

/// The world a match is played in and how: its first year (none for 1996-97's game), the
/// game's type, the world's stoppage time rule.
#[derive(Debug, Clone, Copy, Default)]
pub struct WorldSetting {
    /// The world's first year, none for 1996-97's game.
    pub first_year: Option<u16>,
    /// The game's type (`_gameType`).
    pub game_type: u16,
    /// The world's STOPPAGE TIME rule on.
    pub stoppage_rule: bool,
}

/// The rules upstream plays a match by when it is called with no tweak: the original's bugs but
/// those it fixes without one.
pub fn upstream_rules() -> MatchRules {
    MatchRules {
        fixes: BugFixes::UPSTREAM_RIGS,
        ..MatchRules::default()
    }
}

impl Default for Setting {
    fn default() -> Self {
        Self {
            style: &Amiga50Hz,
            rules: upstream_rules(),
            cpu_cards_by_world: false,
            world: WorldSetting::default(),
            display_local_ignored: false,
            tactics: None,
            form: None,
            faces: None,
            keys: None,
            kick_off: None,
            team_build: None,
            start_build: None,
            end_build: None,
            go_into_highlights: false,
        }
    }
}

/// The extra's code of a team pointer.
fn team_code(pointer: Pointer<TeamSide>) -> u8 {
    match pointer {
        Pointer::Null => 0,
        Pointer::To(TeamSide::Top) => 1,
        Pointer::To(TeamSide::Bottom) => 2,
        Pointer::Sentinel => 3,
    }
}

/// The team pointer of an extra's code.
fn team_of(code: u8) -> Pointer<TeamSide> {
    match code {
        0 => Pointer::Null,
        1 => Pointer::To(TeamSide::Top),
        2 => Pointer::To(TeamSide::Bottom),
        _ => Pointer::Sentinel,
    }
}

/// `function` run on `state` by upstream and `ours` on ours, the Amiga's game style applied: the
/// states after it alike.
///
/// # Errors
///
/// A test case's failure when upstream refuses the state or the states after differ.
pub fn alike(
    oracle: &mut Oracle,
    state: &MatchState,
    function: MatchFn,
    ours: impl FnOnce(&mut MatchState),
) -> Result<(), TestCaseError> {
    alike_answer(oracle, (state, &Setting::default()), function, |state| {
        ours(state);
        0
    })
    .map(|_| ())
}

/// `function` run on `state` in `setting` by upstream and `ours` on ours: the states after it and
/// the answers alike.
///
/// # Errors
///
/// A test case's failure when upstream refuses the state or the states or answers differ.
pub fn alike_answer(
    oracle: &mut Oracle,
    (state, setting): (&MatchState, &Setting),
    function: MatchFn,
    ours: impl FnOnce(&mut MatchState) -> i64,
) -> Result<MatchState, TestCaseError> {
    let shape = state.shape();
    let setup = match_setup(state, setting);
    let (after, extra, answer) = oracle
        .match_call(
            (&state.to_portable(Tiers::ALL), state_extra(state)),
            setup,
            function,
        )
        .ok_or_else(|| TestCaseError::fail("upstream refuses the state"))?;
    let mut mine = state.clone();
    let mine_answer = ours(&mut mine);
    let upstream = upstream_state((&after, extra), shape)?;
    alike_states(
        oracle,
        (&mut mine, &upstream),
        setting,
        &format!("{function:?}"),
    )?;
    prop_assert_eq!(mine_answer, answer, "{:?}: the answers differ", function);
    Ok(mine)
}

/// The unregistered state of `state` as the oracle takes it.
pub fn state_extra(state: &MatchState) -> MatchExtra {
    MatchExtra {
        overlay_active: state.unregistered.overlay_active,
        last_team_booked: team_code(state.unregistered.last_team_booked),
        audio_flag: state.unregistered.audio_flag,
        opponent_page: state.unregistered.opponent_page,
    }
}

/// Upstream's state of portable bytes `after` and its unregistered state `extra`.
///
/// # Errors
///
/// When the bytes do not decode.
pub fn upstream_state(
    (after, extra): (&[u8], MatchExtra),
    shape: Shape,
) -> Result<MatchState, TestCaseError> {
    let mut upstream = MatchState::from_portable(after, Tiers::ALL, shape)
        .map_err(|error| TestCaseError::fail(format!("upstream's state: {error}")))?;
    upstream.unregistered.overlay_active = extra.overlay_active;
    upstream.unregistered.last_team_booked = team_of(extra.last_team_booked);
    upstream.unregistered.audio_flag = extra.audio_flag;
    upstream.unregistered.opponent_page = extra.opponent_page;
    Ok(upstream)
}

/// `mine` alike `upstream` (the HUD sprites' display-local fields left out when `setting` says),
/// `what` named in the failure.
///
/// # Errors
///
/// The first region whose bytes differ.
pub fn alike_states(
    oracle: &mut Oracle,
    (mine, upstream): (&mut MatchState, &MatchState),
    setting: &Setting,
    what: &str,
) -> Result<(), TestCaseError> {
    if setting.display_local_ignored {
        for sprite in HUD_SPRITES {
            mine.sprites[sprite].x = upstream.sprites[sprite].x;
            mine.sprites[sprite].on_screen = upstream.sprites[sprite].on_screen;
        }
    }
    if *mine != *upstream {
        let regions = oracle.sim_regions();
        return Err(TestCaseError::fail(format!(
            "{what}: the states after differ: {}",
            where_they_differ(&regions, mine, upstream)
        )));
    }
    Ok(())
}

/// The oracle's setup of `setting` for a call on `state`.
pub fn match_setup(state: &MatchState, setting: &Setting) -> MatchSetup {
    let shape = state.shape();
    let rules = &setting.rules;
    MatchSetup {
        shape: (shape.long_bench, shape.mod_words),
        style: setting.style.code(),
        cards_track: rules.cards_track,
        tweaks: if rules.cpu_cards && !setting.cpu_cards_by_world {
            TWEAK_CPU_CARDS
        } else {
            0
        } | if rules.more_fouls {
            TWEAK_MORE_FOULS
        } else {
            0
        } | if rules.stronger_keepers {
            TWEAK_STRONGER_KEEPERS
        } else {
            0
        } | if rules.fixes.contains(BugFixes::CONTEST_RATINGS) {
            TWEAK_CONTEST_OWN_RATINGS
        } else {
            0
        } | if rules.no_teammate_tackles {
            TWEAK_NO_TEAMMATE_TACKLES
        } else {
            0
        } | if rules.tackle_controlled_player {
            TWEAK_TACKLE_CONTROLLED_PLAYER
        } else {
            0
        } | if rules.ai_injury_subs.contains(&true) {
            TWEAK_AI_INJURY_SUBS
        } else {
            0
        },
        world_rules: if rules.cpu_cards && setting.cpu_cards_by_world {
            WRULE_CPU_CARDS
        } else {
            0
        } | if setting.world.stoppage_rule {
            WRULE_STOPPAGE
        } else {
            0
        } | if rules.opponent_squad {
            WRULE_OPPONENT_SQUAD
        } else {
            0
        },
        no_injuries_cards: rules.no_injuries_cards,
        world: setting.world.first_year,
        game_type: setting.world.game_type,
        training: rules.training,
        view: (rules.view.width, rules.view.height, rules.view.draw_width),
        fixed_random: rules.fixed_random,
        shirt_numbers_made: rules.shirt_numbers_made,
        game_length: rules.game_length,
        card_chance: rules.card_chance,
        computer_teams: (rules.team1_computer, rules.team2_computer),
        team_controls: [rules.team1_controls, rules.team2_controls]
            .map(|controls| (controls.player, controls.coach, controls.player_coaches)),
        scorer_font: {
            let font = &rules.scorer_font;
            (
                font.glyph_widths,
                font.char_spacing,
                font.space_width,
                font.row_width,
            )
        },
        pitch: u8::try_from(rules.pitch.index()).expect("7 pitches"),
        name_widths: rules.name_widths.game,
        team1_name_width: rules.name_widths.team1,
        second_leg: rules
            .second_leg
            .map(|leg| (leg.playing_second_game, leg.first_leg_goals)),
        dos_view: rules.dos_view,
        tactics: setting.tactics,
        pictures: rules.pictures.0.map(|picture| {
            [
                picture.width,
                picture.height,
                picture.center_x,
                picture.center_y,
            ]
        }),
        highlights: (rules.auto_save_highlights, rules.auto_replays),
        online: rules.online,
        fire_hold_lockout: !rules.fixes.contains(BugFixes::FIRE_HOLD),
        extended_kits: rules.kit_rule == KitRule::Extended,
        fans_sides_swapped: rules.fans_sides_swapped,
        form: setting.form,
        faces: setting.faces,
        bench: BenchSetup {
            places: (rules.bench_places != BenchPlaces::default()).then_some(rules.bench_places.0),
            max_subs: rules.max_subs,
            bench_size: rules.bench_size,
            extra_time_sub: rules.extra_time_sub,
            taps_off: rules.bench_taps_off,
            ai_injury_subs: rules.ai_injury_subs,
        },
        keys: setting.keys,
        kick_off: setting.kick_off,
        team_build: setting.team_build,
        start_build: setting.start_build,
        end_build: setting.end_build,
        go_into_highlights: setting.go_into_highlights,
    }
}

/// The first region whose bytes differ between `ours` and `upstream`, and the unregistered part.
fn where_they_differ(regions: &[SimRegion], ours: &MatchState, upstream: &MatchState) -> String {
    let shape = ours.shape();
    let (mine, theirs) = (
        ours.to_portable(Tiers::ALL),
        upstream.to_portable(Tiers::ALL),
    );
    let mut at = 0;
    for region in regions {
        if !active(region.flags, 3, shape) {
            continue;
        }
        let size = usize::try_from(region.portable).expect("a size");
        if mine.get(at..at + size) != theirs.get(at..at + size) {
            let offset = (0..size)
                .find(|&byte| mine[at + byte] != theirs[at + byte])
                .unwrap_or(0);
            return format!(
                "region {} at byte {offset}: ours {:?}, upstream {:?}",
                region.name,
                &mine[at + offset..(at + offset + 8).min(at + size)],
                &theirs[at + offset..(at + offset + 8).min(at + size)]
            );
        }
        at += size;
    }
    format!(
        "unregistered: ours {:?}, upstream {:?}",
        ours.unregistered, upstream.unregistered
    )
}

/// The crowd's draws within the stands, and its table's entries.
const CROWD_DRAWS: u8 = 63;

/// See [`CROWD_DRAWS`].
const CROWD_TABLE: u16 = 64;

/// The pictures a sprite shows one of.
const PICTURE_COUNT: i16 = 2931;

/// `state` made a match's to kick off from: the game's sprites' tables, its players numbered as
/// the set-up numbers them, the highlights' ring whole, the game played, nothing paused, held or
/// replayed, no highlights played back, the bench closed, its places within a span.
pub fn kick_off_base(state: &mut MatchState) {
    state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
    state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
    for (first, number) in [(0, 1), (TEAM_PLAYERS, 2)] {
        for (ordinal, player) in (1..).zip(SpritesTableSlot(first).players().expect("11 sprites")) {
            state.sprites[player].team_number = number;
            state.sprites[player].player_ordinal = ordinal;
        }
    }
    state.highlights.goal_base_ptr = Pointer::To(RingByte(0));
    state.highlights.next_goal_ptr = Pointer::To(RingByte(
        u16::try_from(GOAL_RING_LEN).expect("a ring's byte"),
    ));
    state.clock.play_game = 1;
    // Not paused, no statistics up, no replay under way: a match's start.
    state.replay.paused = 0;
    state.bench.showing_user_stats = 0;
    state.replay.replay_state = ReplayState::None;
    state.replay.play_highlight_flag = 0;
    // The bench closed, nobody coming on or going off.
    let bench = &mut state.bench;
    bench.in_substitutes_menu = 0;
    bench.bench1_called = 0;
    bench.bench2_called = 0;
    bench.substitute_in_progress = 0;
    // Upstream's 64-bit build clears only this pointer's low half (see `init_teams_data`).
    state.ball.last_keeper_played = Pointer::Null;
    // The places within a span upstream's deltas do not overflow in (see `bounded`).
    bound_sprites(state);
    let flow = &mut state.flow;
    flow.foul_xcoordinate = bounded(flow.foul_xcoordinate.cast_signed()).cast_unsigned();
    flow.foul_ycoordinate = bounded(flow.foul_ycoordinate.cast_signed()).cast_unsigned();
    // The crowd's draws within the stands (as its own test draws them), each sprite's picture
    // one of the pictures (as its animation sets it).
    let animation = &mut state.animation;
    for drawn in &mut animation.anim_patterns_random_table {
        *drawn %= CROWD_DRAWS;
    }
    animation.anim_patterns_index %= CROWD_TABLE;
    for sprite in SpriteId::ALL {
        let picture = &mut state.sprites[sprite].image_index;
        *picture = picture.rem_euclid(PICTURE_COUNT);
    }
}

/// Whether the players', the ball's and the referee's places are within the span [`bounded`]
/// draws them in, where upstream's deltas between them are defined: past it a difference may
/// overflow (upstream's undefined behaviour).
pub fn within_span(state: &MatchState) -> bool {
    let players = [0, TEAM_PLAYERS]
        .into_iter()
        .flat_map(|first| SpritesTableSlot(first).players().expect("11 sprites"));
    players
        .chain([SpriteId::Ball, SpriteId::Referee])
        .all(|sprite| {
            let placed = &state.sprites[sprite];
            [placed.x.whole(), placed.y.whole()]
                .into_iter()
                .all(|at| (SPAN_START..SPAN_START + SPAN).contains(&at))
        })
}
