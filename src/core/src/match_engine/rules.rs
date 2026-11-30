//! A match's rules that do not change in play (upstream's settings read by the engine): the
//! competition's suspensions' track, whether the computer's sides are booked, the testers' rule,
//! a world's stoppage time, a training match, the view the match is simulated in, which teams
//! the computer plays.

use super::kit_variants::KitRule;

/// The rules a match is played by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct MatchRules {
    /// The competition's suspensions' track (`_plgD3Param`, the kick-off's mode): 0 the game's
    /// own cards, else a competition's.
    pub cards_track: u16,
    /// The computer's sides booked too (`[tweaks] cpu_cards`, or a world's CPU RED CARDS:
    /// `Tweaks_On(TWEAK_CPU_CARDS)`, `WorldRules_On(WRULE_CPU_CARDS)`).
    pub cpu_cards: bool,
    /// The testers' rule: no injuries, no cards (`TestRules_NoInjuriesCards`).
    pub no_injuries_cards: bool,
    /// A world's stoppage time and its era, none without (`Stoppage_Wanted`: a world's STOPPAGE
    /// TIME rule, not in a training match; the era by the world, `Stoppage_Reset`).
    pub stoppage: Option<StoppageEra>,
    /// A training match (`_trainingGame`).
    pub training: bool,
    /// The view the match is simulated in.
    pub view: SimView,
    /// A recording's fixed random value, which both generators return without moving, none
    /// otherwise (`_replayFixedRandom`: the swos-port recordings were made with one).
    pub fixed_random: Option<u8>,
    /// Whether the match's shirt numbers 17 to 99 have sprites of their own (upstream
    /// src/shirt_numbers.c `s_match.ok`: the view makes them from the match's sprites; without
    /// them those numbers show none).
    pub shirt_numbers_made: bool,
    /// The game's length, by its setting's index: 3, 5, 7 or 10 minutes (`_gameLengthInGame`:
    /// the tackles' injury chance, the clock's step).
    pub game_length: u16,
    /// The match's chance of a foul's card, of 16 (`_playerCardChance`, drawn at kick-off).
    pub card_chance: i16,
    /// The more fouls tweak: one borderline tackle in 16 a foul (`[tweaks] more_fouls`,
    /// `TWEAK_MORE_FOULS`).
    pub more_fouls: bool,
    /// The stronger keepers tweak: the Amiga's goalkeepers reach a step further (`[tweaks]
    /// stronger_goalkeeper_ai`, `TWEAK_STRONGER_GOALKEEPER_AI`; `GameStyle::dive_deltas`).
    pub stronger_keepers: bool,
    /// The contest own ratings tweak: a contested ball rates each side by its man at it, not
    /// the original's rating of this side by the opponent's man's place in its record (`[tweaks]
    /// contest_own_ratings`, `TWEAK_CONTEST_OWN_RATINGS`; never online).
    pub contest_own_ratings: bool,
    /// Whether the computer plays the game's first team (`_team1Computer`, set at kick-off from
    /// `_gameTeam1`'s controls): with both teams the computer's, the computer dismisses the
    /// breaks' results.
    pub team1_computer: bool,
    /// Whether the computer plays the game's second team (`_team2Computer`).
    pub team2_computer: bool,
    /// Who plays the game's first team (`_topTeamPlayerNo`, `_topTeamCoachNo`, `_pl1Coach`).
    pub team1_controls: TeamControls,
    /// Who plays the game's second team (`_bottomTeamPlayerNo`, `_bottomTeamCoachNo`,
    /// `_pl2Coach`).
    pub team2_controls: TeamControls,
    /// The small font a scorer's row is measured in, and a row's width: whether a scorer's next
    /// goal's minute fits his row or takes another (the view's metrics, `Text2Sprite`'s).
    pub scorer_font: ScorerFont,
    /// The pitch's surface: the ball's friction and bounce (`_pitchNumberAndType`'s low byte,
    /// `ApplyPitchPaletteAndFactors`).
    pub pitch: PitchSurface,
    /// The players' names' widths, as the view measures them in the small font
    /// (`_plNamesLengthTable`, a long bench's `s_nameLen`): copied into the match at its start.
    pub name_widths: NameWidths,
    /// A two-legged tie's second leg, none otherwise (`_secondLeg`, `_playing2ndGame`, the first
    /// leg's goals): away goals decide a draw.
    pub second_leg: Option<SecondLeg>,
    /// The DOS release's view (`_gDosView`): its clock 16 rows up and 6 columns left.
    pub dos_view: bool,
    /// The pictures' geometry, as the view's graphics have it: a diving goalkeeper reaches the
    /// ball within his picture's width; a sprite is on the view by its picture's.
    pub pictures: Pictures,
    /// The tackle controlled player tweak: on a human's team the slide is the controlled
    /// player's, not a nearer receiver's (`[tweaks] tackle_controlled_player`,
    /// `TWEAK_TACKLE_CONTROLLED_PLAYER`).
    pub tackle_controlled_player: bool,
    /// The no teammate tackles tweak: on a human's team the receiver leaves the ball to the
    /// controlled player on it (`[tweaks] no_teammate_tackles`, `TWEAK_NO_TEAMMATE_TACKLES`).
    pub no_teammate_tackles: bool,
    /// The setting that saves each goal's highlight (`_autoSaveHighlights`).
    pub auto_save_highlights: bool,
    /// The setting that replays each goal (`_autoReplays`).
    pub auto_replays: bool,
    /// An online match: no goal's replay, a loop of its own the session cannot roll back
    /// (`NetplayMatch_IsLive`).
    pub online: bool,
    /// The original's fire hold lockout: the computer's header or tackle spends the first
    /// player's fire hold, as the Amiga's shared tail does (`_gOriginalFireHoldLockout`,
    /// `[gameplay] fire_hold_lockout`; upstream fixes it by default).
    pub fire_hold_lockout: bool,
    /// The stands' fans swapped: the bottom stand the game's first team's (`_fansSidesSwapped`,
    /// set as the pitch is loaded by the first team's name's first byte).
    pub fans_sides_swapped: bool,
    /// A team's places, its eleven's and its bench's (long_bench.c `s_places`: the competition's).
    pub bench_places: BenchPlaces,
    /// The substitutes a team may make (`_maxSubsPerTeam`, the competition's).
    pub max_subs: u16,
    /// The substitutes a team names (`_gameMaxSubstitutes`): over 127 the bench's first place is
    /// the goalkeeper's only.
    pub bench_size: u16,
    /// A substitute more in extra time (long_bench.c `s_et`, the competition's).
    pub extra_time_sub: bool,
    /// The bench called by the second fire button only, each player's own (the first's, the
    /// second's): his stick's taps not counted (`_gBenchTapsOff[2]`, CALL BENCH: BUTTON ONLY).
    pub bench_taps_off: [bool; 2],
    /// How two kits' colours are judged alike (`KitVariants_MatchRule`; the settings'
    /// `kit_colours`, upstream's default the extended).
    pub kit_rule: KitRule,
    /// The opponent's squad shown from the bench (`WorldRules_On(WRULE_OPPONENT_SQUAD)`; none
    /// online).
    pub opponent_squad: bool,
    /// The computer's substitutions of its injured players, each team's (the `ai_injury_subs`
    /// tweak with the set-up's `_aiInjurySubsTeam1Allowed`, `_aiInjurySubsTeam2Allowed`).
    pub ai_injury_subs: [bool; 2],
}

/// A team's places in a match: the game's 16 (`LB_GAME_PLACES`), a long bench's up to 26.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BenchPlaces(pub u16);

impl Default for BenchPlaces {
    fn default() -> Self {
        Self(GAME_PLACES)
    }
}

/// The places of the game's own team (`LB_GAME_PLACES`).
pub const GAME_PLACES: u16 = 16;

/// The pictures the match's sprites show: the sprites' graphics' slots (upstream SDL's
/// `_spriteGraphics`, `LB_ARROW_SPRITE + 1`: the game's 1220, then the view's own: the clock's,
/// the shirt numbers, the faces, the players' looks, a long bench's names and arrow).
pub const PICTURES: usize = 2931;

/// A picture's geometry in pixels, as the view's graphics have it (upstream `SpriteGraphics`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Picture {
    /// Its width (`pixWidth`).
    pub width: i16,
    /// Its height (`nlines`).
    pub height: i16,
    /// Its hotspot's x from its left (`centerX`).
    pub center_x: i16,
    /// Its hotspot's y from its top (`centerY`).
    pub center_y: i16,
}

/// Each picture's geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Pictures(pub [Picture; PICTURES]);

impl Default for Pictures {
    fn default() -> Self {
        Self([Picture::default(); PICTURES])
    }
}

impl Pictures {
    /// Picture `picture`'s geometry, none past the table.
    #[must_use]
    pub fn get(&self, picture: i16) -> Option<&Picture> {
        usize::try_from(picture)
            .ok()
            .and_then(|picture| self.0.get(picture))
    }

    /// The width of picture `picture`, none past the table.
    #[must_use]
    pub fn width(&self, picture: i16) -> Option<i16> {
        self.get(picture).map(|picture| picture.width)
    }
}

/// The players' names' widths in pixels: each "NN SURNAME" name sprite's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct NameWidths {
    /// The game's first team's 16 players', then the second's (`_plNamesLengthTable`).
    pub game: [u8; 32],
    /// A long bench's places past the game's 16, each team's 10 (`s_nameLen`).
    pub long_bench: [[u8; 10]; 2],
    /// The game's first team's name's (`_team1NameLength`: its name sprite's, the result
    /// panel's).
    pub team1: u16,
}

/// A two-legged tie's second leg.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct SecondLeg {
    /// Whether this is the tie's second game (`_playing2ndGame`).
    pub playing_second_game: bool,
    /// The first leg's goals of the game's first and second teams (`_team1GoalsFirstLeg`,
    /// `_team2GoalsFirstLeg`).
    pub first_leg_goals: (u16, u16),
}

/// The match clock's step each frame by the game's length (3, 5, 7, 10 minutes): its
/// accumulator loses this, an in-game second passing when it runs out (upstream
/// `_gameLenSecondsTable`, `_timeDelta`).
pub const CLOCK_STEPS: [u16; 4] = [30, 18, 12, 9];

/// A pitch's surface (upstream's pitch types 0 to 6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PitchSurface {
    /// Frozen.
    Frozen,
    /// Muddy.
    Muddy,
    /// Wet.
    Wet,
    /// Soft.
    Soft,
    /// Normal.
    #[default]
    Normal,
    /// Dry.
    Dry,
    /// Hard.
    Hard,
}

/// The ball's speed lost to a bounce on each surface, of 256 (upstream
/// `_kBallSpeedBounceFactorTable`).
const SPEED_BOUNCE: [u16; 7] = [24, 80, 80, 72, 64, 40, 32];

/// The ball's vertical speed lost to a bounce on each surface, of 256
/// (`_kBallBounceFactorTable`).
const BOUNCE: [u16; 7] = [88, 112, 104, 104, 96, 88, 80];

/// The surfaces, by their pitch type.
const SURFACES: [PitchSurface; 7] = [
    PitchSurface::Frozen,
    PitchSurface::Muddy,
    PitchSurface::Wet,
    PitchSurface::Soft,
    PitchSurface::Normal,
    PitchSurface::Dry,
    PitchSurface::Hard,
];

impl TryFrom<u8> for PitchSurface {
    type Error = u8;

    /// The surface of pitch type `pitch_type` (0 to 6); the type past them back.
    fn try_from(pitch_type: u8) -> Result<Self, u8> {
        SURFACES
            .get(usize::from(pitch_type))
            .copied()
            .ok_or(pitch_type)
    }
}

impl PitchSurface {
    /// Its index among the pitch types (the style's `pitch_friction`'s).
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Frozen => 0,
            Self::Muddy => 1,
            Self::Wet => 2,
            Self::Soft => 3,
            Self::Normal => 4,
            Self::Dry => 5,
            Self::Hard => 6,
        }
    }

    /// The ball's speed lost to a bounce, of 256 (`_ballSpeedBounceFactor`).
    #[must_use]
    pub const fn speed_bounce(self) -> u16 {
        SPEED_BOUNCE[self.index()]
    }

    /// The ball's vertical speed lost to a bounce, of 256 (`_ballBounceFactor`).
    #[must_use]
    pub const fn bounce(self) -> u16 {
        BOUNCE[self.index()]
    }
}

/// The characters the small font measures, from the space on (upstream's conversion table's).
pub const FONT_CHARS: usize = 224;

/// The small font's metrics and a scorer's row's width (upstream `_smallCharsTable` and the
/// sprites' graphics: each character's glyph's `pixWidth`, the scorer sprites'). The default
/// measures every text 0 wide, in rows 0 wide: every text fits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScorerFont {
    /// Each character's glyph's width, from the space on.
    pub glyph_widths: [u16; FONT_CHARS],
    /// The pixels after each glyph (`charSpacing`).
    pub char_spacing: u16,
    /// A space's or an underscore's width (`spaceWidth`).
    pub space_width: u16,
    /// A scorer's row's width (a scorer sprite's `pixWidth`).
    pub row_width: u16,
}

impl Default for ScorerFont {
    fn default() -> Self {
        Self {
            glyph_widths: [0; FONT_CHARS],
            char_spacing: 0,
            space_width: 0,
            row_width: 0,
        }
    }
}

/// Who plays a team of the game, as the kick-off's set-up decides it (upstream `SetupPlayers`):
/// copied into the team's match info at each start (`InitTeamsData`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TeamControls {
    /// The number of the player whose controls play the team, 0 none (`playerNumber`).
    pub player: u16,
    /// The number of the player who coaches it, 0 none (`playerCoachNumber`).
    pub coach: u16,
    /// Whether its player coaches it too: its low byte set (`isPlCoach`).
    pub player_coaches: u16,
}

/// The view a match is simulated in (upstream display.h `_sim_view_width`, `_sim_view_height`,
/// `_sim_draw_width`): what the camera aims and is clamped by, and the width the match's
/// draw-dependent decisions measure from (both online peers agree it). The Amiga's and a 4:3
/// display's: 336 by 272, drawn 336 wide; the DOS view's 320 by 200.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SimView {
    /// The view's width.
    pub width: i16,
    /// The view's height.
    pub height: i16,
    /// The width the match's draw-dependent decisions measure from.
    pub draw_width: i32,
}

/// The original's view: the Amiga's buffer's width (display.h `SCREEN_WIDTH`).
pub const SCREEN_WIDTH: i16 = 336;

/// Its height (`SCREEN_HEIGHT`).
pub const SCREEN_HEIGHT: i16 = 272;

impl Default for SimView {
    fn default() -> Self {
        Self {
            width: SCREEN_WIDTH,
            height: SCREEN_HEIGHT,
            draw_width: i32::from(SCREEN_WIDTH),
        }
    }
}

/// The HUD box's widest (display.h `WIDESCREEN_WIDTH`: 16:9's).
const WIDESCREEN_WIDTH: i16 = 480;

impl SimView {
    /// The HUD's box across the view, as the screen of this view sees it (`HUD_MARGIN`,
    /// `HUD_WIDTH`): its left from the view's left, its width (the view's, capped at a
    /// widescreen's and centred).
    #[must_use]
    pub fn hud_box(&self) -> (i16, i16) {
        let width = self.width.min(WIDESCREEN_WIDTH);
        (self.width.wrapping_sub(width) / 2, width)
    }

    /// The original's view's left from this view's left (`WIDE_MARGIN`): the result panel's and
    /// the clock's 336 columns centred.
    #[must_use]
    pub fn wide_margin(&self) -> i16 {
        self.width.wrapping_sub(SCREEN_WIDTH) / 2
    }
}

/// A stoppage time's era (the SWOS 96/97 Mod's `era(y)`): the most minutes each half may add,
/// the minutes every half adds, and the dead-ball ticks that count as an event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct StoppageEra {
    /// The most minutes added: the first half, the second, each half of extra time.
    pub caps: [u8; 3],
    /// The minutes every half adds.
    pub base: u8,
    /// The dead-ball ticks a 10-second unit of events is worth, 0 none counted.
    pub dead_ball_ticks: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pitch_type_is_its_surface_s_index() {
        for (pitch_type, surface) in (0..).zip(SURFACES) {
            assert_eq!(PitchSurface::try_from(pitch_type), Ok(surface));
            assert_eq!(surface.index(), usize::from(pitch_type));
        }
        let past = u8::try_from(SURFACES.len()).expect("7 surfaces");
        assert_eq!(PitchSurface::try_from(past), Err(past));
    }
}
