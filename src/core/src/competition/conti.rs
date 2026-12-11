//! A world's other confederations' club cups (docs/PLAN.md M8 #6h2-#6h3; upstream src/world_conti.c,
//! include/world_conti.h, ported from the SWOS 96/97 Mod's tools/conti.c, Copyright (c) 2026
//! Davide Lorigliola, MIT licence: "Permission is hereby granted, free of charge, to any person
//! obtaining a copy of this software and associated documentation files (the "Software"), to deal
//! in the Software without restriction, including without limitation the rights to use, copy,
//! modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to
//! permit persons to whom the Software is furnished to do so, subject to the following
//! conditions: The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT
//! WARRANTY OF ANY KIND.").
//!
//! The cups are the world's data ([`ContinentalCups`]): their rounds (knockouts, group stages),
//! draws, routes (winners, losers, group places into another round, possibly of another cup),
//! the access places per association and the holders' places. The season end fills the world's
//! tables ([`Input`]) country by country ([`Conti::begin`], [`Conti::table_words`],
//! [`Conti::country`]), then [`Conti::go`] ([`Conti::season`]) builds the next edition of every
//! cup from them: its entrants (the access), kept with the career ([`Edition`]), then every round in
//! calendar order, draws seeded by the confederation's ranking, matches simulated by strength, up
//! to the career club's next game ([`Segment`]). Each of its results ([`Conti::result`]) plays
//! the edition again from the start, the club's games as it played them; in its cup's game
//! contest its rounds ([`Conti::game_in`]) and its group's place ([`Conti::group_place`],
//! [`Conti::group_end`]). The season end's [`Conti::finish`] plays it to its end, its winners
//! the next edition's holders ([`Holders`]).
//!
//! [`Conti`] holds upstream's globals (`CT_IN`, `CT_ST`, `CT_OUT`, `CT_ED`, `CT_SEG`, `CT_LP`)
//! and the statics its calls leave for the next (the generator, the rounds' entrants, the last
//! draw, the clubs placed, the last table): a session keeps one.

mod access;
mod contest;
mod draw;
mod edition;
mod round;
mod season_end;

pub use contest::ContestGroups;
pub use edition::main_round;
pub use round::{game_month, game_round_byte};
pub use season_end::{TOP_RECORDS, contest_id, record_strength};

use openswos_world_rules_resource::{Club, ContinentalCups, ContinentalRound, RoundKind, TieLevel};

use crate::world::continental_cups::{ASSOCIATIONS, CUPS, ENTRANTS, ROUNDS};

/// An association's league clubs kept, in final table order (`CT_NL`).
pub const LEAGUE_PLACES: usize = 32;

/// The clubs seen kept, the guest clubs included (`CT_NC`).
pub const CLUBS: usize = 1024;

/// An edition's entrants kept (`CT_NED`: the save's room).
pub const EDITION_ENTRANTS: usize = 440;

/// The career club's results an edition keeps (`CT_ED.f`).
pub const RESULTS: usize = 16;

/// The words of a cup's contest list the engine writes at most (`CT_LP`'s 32).
pub const LIST_ROOM: usize = 32;

/// The clubs a segment's list keeps (`CT_SEG.club`).
pub const SEGMENT_CLUBS: usize = 32;

/// An edition's mark: it is under way (`CT_ED.mark`, 'CE').
pub const EDITION_MARK: u16 = 0x4543;

/// The holders' mark: an edition was built (`CT_ST.mark`, 'CT').
pub const HOLDERS_MARK: u16 = 0x5443;

/// No club in a contest list or a segment's list (a team word).
pub const NO_CLUB: u16 = 0xFFFF;

/// A club that reached no round (`CT_OUT.last`, `CT_NONE`).
pub const NO_ROUND: u8 = 0xFF;

/// An edition's rules: its season-1 block's (`CT_ED_S1`; none in ours, kept as read).
pub const RULES_SEASON_ONE: u8 = 1;

/// An edition's rules: the 4.0.6 goals model, half the goals (`CT_ED_G2`).
pub const RULES_HALF_GOALS: u8 = 2;

/// An edition's rules: the Mod 4.1.1's draws, the club ranking first in the pots and a group
/// stage drawn again while two clubs of one association meet (`CT_ED_R`).
pub const RULES_RANKED: u8 = 4;

/// The association of a club of no association: the UEFA holder, or a team word of no
/// association's file (`0xFD`).
pub const NO_ASSOCIATION: u8 = 0xFD;

/// The years an edition's year is past the world's first: the first season end (in the first
/// year + 1) builds the next calendar year's editions (upstream's `2028 + CT_ST.season`, World
/// 2026-27's first year 2026).
pub const EDITION_YEAR_OFFSET: u16 = 2;

/// A club seen (`CT_IN.club`, `CT_ST.hold`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SeenClub {
    /// Its team word, the Mod's (`file | ordinal << 8`); 0 none.
    pub id: u16,
    /// Its association's index (`assoc`): the spec's, a guest's own, [`NO_ASSOCIATION`].
    pub association: u8,
    /// Its strength (`str`: its first 16 players' values).
    pub strength: u32,
    /// Its confederation ranking's points (`pts`), 0 unranked.
    pub points: u32,
}

/// The world's tables at the season end (`CT_IN`): clubs are numbered from 1 in
/// [`Input::clubs`], 0 none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    /// The edition's seed (`seed`).
    pub seed: u32,
    /// The clubs seen (`nclub`).
    pub clubs_count: u16,
    /// The career club's number, 0 none (`manager`).
    pub manager: u16,
    /// Each association's league clubs, in final table order (`league`).
    pub league: Box<[[u16; LEAGUE_PLACES]; ASSOCIATIONS]>,
    /// Each association's cup winner (`cup`).
    pub cup: [u16; ASSOCIATIONS],
    /// Each association's Apertura champion (`ap`).
    pub apertura: [u16; ASSOCIATIONS],
    /// Each association's Clausura champion (`cl`).
    pub clausura: [u16; ASSOCIATIONS],
    /// The clubs (`club`), the first [`Input::clubs_count`] seen; the rest as earlier calls
    /// left them.
    pub clubs: Box<[SeenClub; CLUBS]>,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            seed: 0,
            clubs_count: 0,
            manager: 0,
            league: Box::new([[0; LEAGUE_PLACES]; ASSOCIATIONS]),
            cup: [0; ASSOCIATIONS],
            apertura: [0; ASSOCIATIONS],
            clausura: [0; ASSOCIATIONS],
            clubs: Box::new([SeenClub::default(); CLUBS]),
        }
    }
}

/// Each cup's holder, kept with the career (`CT_ST`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Holders {
    /// [`HOLDERS_MARK`] once an edition was built (`mark`).
    pub mark: u16,
    /// The editions built (`season`).
    pub season: u16,
    /// Each cup's holder, id 0 none (`hold`).
    pub hold: [SeenClub; CUPS],
}

/// An edition played (`CT_OUT`): clubs by number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// The cups (`ncup`).
    pub cups_count: u8,
    /// Each cup's winner (`winner`).
    pub winner: [u16; CUPS],
    /// Each cup's runner-up (`second`).
    pub second: [u16; CUPS],
    /// The last round each club reached, `cup << 4 | round`, [`NO_ROUND`] none (`last`).
    pub last: Box<[u8; CLUBS]>,
    /// 1 for a club that won its last round's cup (`out_of`).
    pub out_of: Box<[u8; CLUBS]>,
    /// Each round's entrants after its draw (`nent`).
    pub entrants_count: [[u8; ROUNDS]; CUPS],
    /// Each round's entrants in drawn order: ties `(a, b)`, groups of their size (`ent`).
    pub entrants: Box<[[[u16; ENTRANTS]; ROUNDS]; CUPS]>,
    /// Each round's results: a tie's 1 when its first club went through, a group club's place
    /// (`res`).
    pub results: Box<[[[u8; ENTRANTS]; ROUNDS]; CUPS]>,
}

impl Default for Output {
    fn default() -> Self {
        Self {
            cups_count: 0,
            winner: [0; CUPS],
            second: [0; CUPS],
            last: Box::new([0; CLUBS]),
            out_of: Box::new([0; CLUBS]),
            entrants_count: [[0; ROUNDS]; CUPS],
            entrants: Box::new([[[0; ENTRANTS]; ROUNDS]; CUPS]),
            results: Box::new([[[0; ENTRANTS]; ROUNDS]; CUPS]),
        }
    }
}

/// Where an edition's entrant enters (`CT_ED.e.cr`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntrantPlace {
    /// A round (`cup << 4 | round`).
    Round {
        /// Its cup (the high nibble).
        cup: u8,
        /// Its round (the low nibble).
        round: u8,
    },
    /// A reserve club for a group stage's fill (`0xFF`).
    Reserve,
}

/// A reserve's byte (`cr`).
const RESERVE: u8 = 0xFF;

/// A round byte's cup's shift (`cup << 4 | round`).
const CUP_SHIFT: u32 = 4;

/// A round byte's round's bits.
const ROUND_MASK: u8 = 0x0F;

impl EntrantPlace {
    /// Its byte (`cr`).
    #[must_use]
    pub const fn byte(self) -> u8 {
        match self {
            Self::Round { cup, round } => cup << CUP_SHIFT | round & ROUND_MASK,
            Self::Reserve => RESERVE,
        }
    }

    /// The place of byte `byte`.
    #[must_use]
    pub const fn of_byte(byte: u8) -> Self {
        match byte {
            RESERVE => Self::Reserve,
            byte => Self::Round {
                cup: byte >> CUP_SHIFT,
                round: byte & ROUND_MASK,
            },
        }
    }
}

/// An edition's entrant (`CT_ED.e`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EditionEntrant {
    /// Its team word (`id0`, `id1`).
    pub id: u16,
    /// Where it enters (`cr`).
    pub place: EntrantPlace,
    /// Its strength / 16, 12 bits (`s0`, `s1`'s low nibble).
    pub strength: u16,
    /// Its slot, 4 bits: the Intercontinental's stepladder (`s1`'s high nibble).
    pub slot: u8,
}

/// An entrant's strength word's slot's shift (`s1`'s high nibble).
const SLOT_SHIFT: u32 = 12;

/// An entrant's strength word's strength's bits.
const STRENGTH_WORD: u16 = 0x0FFF;

impl EditionEntrant {
    /// Its strength and slot as their word (`s0 | s1 << 8`).
    #[must_use]
    pub fn strength_word(self) -> u16 {
        self.strength | u16::from(self.slot) << SLOT_SHIFT
    }

    /// The entrant of team word `id`, place byte `place` and strength word `word` (as
    /// [`EditionEntrant::strength_word`]).
    #[must_use]
    pub fn of_words(id: u16, place: u8, word: u16) -> Self {
        Self {
            id,
            place: EntrantPlace::of_byte(place),
            strength: word & STRENGTH_WORD,
            slot: u8::try_from(word >> SLOT_SHIFT).expect("a nibble"),
        }
    }
}

/// A career club's result of an edition (`CT_ED.f`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct EditionResult {
    /// Its cup (`c`).
    pub cup: u8,
    /// Its round (`r`).
    pub round: u8,
    /// A tie's 1 won / 0 lost, a group stage's place (`v`).
    pub value: u8,
}

/// The edition under way, kept with the career (`CT_ED`): its entrants (the access's), the
/// career club's results so far. Every step plays it again from its start.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Edition {
    /// [`EDITION_MARK`] while it is under way (`mark`).
    pub mark: u16,
    /// Its seed (`seed`).
    pub seed: u32,
    /// The career club's team word, 0 none (`mgr`).
    pub manager: u16,
    /// The career club's results kept (`nf`).
    pub results_count: u8,
    /// Its rules ([`RULES_HALF_GOALS`], [`RULES_RANKED`], [`RULES_SEASON_ONE`]; `pad`).
    pub rules: u8,
    /// The career club's results, the first [`Edition::results_count`] its own (`f`).
    pub results: [EditionResult; RESULTS],
    /// Its entrants (`ne`, `e`).
    pub entrants: Vec<EditionEntrant>,
}

/// The career club's next game (`CT_SEG`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// Its cup (`cup`).
    pub cup: u8,
    /// Its round (`round`).
    pub round: u8,
    /// Its round's kind (`kind`'s low bits).
    pub kind: RoundKind,
    /// Its cup's main round, the game's contest (`kind & 0x80`).
    pub main: bool,
    /// A later round of the cup whose contest the club is alive in (`kind & 0x40`).
    pub live: bool,
    /// The game's round byte ([`LEGS_TWO`], [`LEGS_TWO_EXTRA_TIME`], [`LEGS_ONE`]; `legs`).
    pub legs: u8,
    /// Its ties' level (`level`).
    pub level: TieLevel,
    /// Its month × 8 from January, as a contest's (`month`).
    pub month: u8,
    /// The club's place in the list (`pos`).
    pub position: u8,
    /// A tie's two clubs, a group stage's drawn clubs ([`NO_CLUB`] none): team words (`n`,
    /// `club`).
    pub clubs: Vec<u16>,
}

/// The game's round byte of two legs, extra time after the second (`0x94`).
pub const LEGS_TWO_EXTRA_TIME: u8 = 0x94;

/// The game's round byte of two legs (`0x84`).
pub const LEGS_TWO: u8 = 0x84;

/// The game's round byte of one game (`0x14`).
pub const LEGS_ONE: u8 = 0x14;

/// A round's entrant, or a drawn place (`E`/`EV`/`EK`, `D`/`DV`/`DK`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Slot {
    /// Its club's number, 0 none.
    club: u16,
    /// 1 when it came through an earlier round, its group's number + 1 above the low bit when
    /// from a group's place (the association exception, `D_PLACE`).
    via: u8,
    /// Its side (`0x80`: another cup's) and rank key (`D_CROSS`, `D_SEED12`, `D_SLOT`).
    side: u8,
}

/// The statics upstream's calls leave for the next.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Work {
    /// The generator (`rng`).
    rng: u32,
    /// Each round's entrants before its draw (`E`, `EV`, `EK`).
    entrants: Box<[[[Slot; ENTRANTS]; ROUNDS]; CUPS]>,
    /// Each round's entrants' count (`EN`).
    counts: [[u8; ROUNDS]; CUPS],
    /// Whether a club has a place this edition, by number (`taken`).
    taken: Box<[bool; CLUBS + 1]>,
    /// The last draw (`D`, `DV`, `DK`): its places past a draw's own are an earlier one's.
    drawn: [Slot; ENTRANTS],
    /// The last top division's final table, team words (`TAB`).
    table: [u16; LEAGUE_PLACES],
    /// Its clubs (`ntab`).
    table_count: usize,
}

impl Default for Work {
    fn default() -> Self {
        Self {
            rng: 0,
            entrants: Box::new([[[Slot::default(); ENTRANTS]; ROUNDS]; CUPS]),
            counts: [[0; ROUNDS]; CUPS],
            taken: Box::new([false; CLUBS + 1]),
            drawn: [Slot::default(); ENTRANTS],
            table: [0; LEAGUE_PLACES],
            table_count: 0,
        }
    }
}

/// The engine: upstream's globals and its calls' statics.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Conti {
    /// The world's tables at the season end (`CT_IN`).
    pub input: Input,
    /// The holders (`CT_ST`).
    pub holders: Holders,
    /// The edition played (`CT_OUT`).
    pub output: Output,
    /// The edition under way (`CT_ED`).
    pub edition: Edition,
    /// The career club's next game, none (`CT_SEG`, kind `0xFF`).
    pub segment: Option<Segment>,
    /// Each cup's contest list, its main round's clubs in drawn order (team words), none for a
    /// cup of no contest (`CT_LP`).
    pub lists: [Option<[u16; LIST_ROOM]>; CUPS],
    /// The UEFA Champions League holder's team word (`g_uefa`).
    pub uefa_holder: u16,
    /// The last segment's cup and round, kept when none follows (`CT_SEG.cup`, `.round` while
    /// its kind is `0xFF`).
    pub last_segment: (u8, u8),
    /// The statics.
    work: Work,
}

impl Conti {
    /// An engine as a process starts: everything zero, no segment.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The generator's state (`rng`).
    #[must_use]
    pub const fn rng(&self) -> u32 {
        self.work.rng
    }

    /// The last top division's final table caught, team words (`TAB`, `ntab`).
    #[must_use]
    pub fn table(&self) -> &[u16] {
        &self.work.table[..self.work.table_count]
    }
}

/// The team word of `club` (the Mod's, `file | ordinal << 8`).
#[must_use]
pub fn team_word(club: Club) -> u16 {
    u16::from_le_bytes([club.file, club.ordinal])
}

/// The record of club `club` of `input`. Faithful to the original: club 0 (none) reads the
/// record before the first, the Clausura champions' last six words.
fn record(input: &Input, club: u16) -> SeenClub {
    let Some(index) = usize::from(club).checked_sub(1) else {
        let [.., id, association, low, high, points_low, points_high] = input.clausura;
        let [association, _] = association.to_le_bytes();
        return SeenClub {
            id,
            association,
            strength: u32::from(low) | u32::from(high) << u16::BITS,
            points: u32::from(points_low) | u32::from(points_high) << u16::BITS,
        };
    };
    input.clubs.get(index).copied().unwrap_or_default()
}

/// A club's strength's scale to its match weight (`str / 16`).
const STRENGTH_SCALE: u32 = 16;

/// A club's scaled strength's cap (`sq`'s 4000).
const STRENGTH_CAP: u32 = 4000;

/// A ranked club's seeding points' base: above every unranked one (`RANKED`).
const RANKED_BASE: u32 = 0x1_0000;

/// An unranked club's strength's scale to its seeding points (`str / 64`).
const UNRANKED_SCALE: u32 = 64;

/// Club `club`'s match weight: its scaled strength's square, the strength 1 to 4000 (`sq`).
fn weight(input: &Input, club: u16) -> u32 {
    let scaled = (record(input, club).strength / STRENGTH_SCALE).clamp(1, STRENGTH_CAP);
    scaled * scaled
}

/// Club `club`'s seeding points under `rules` (`pts`): its ranking's above every unranked
/// club's, else its strength.
fn points(input: &Input, rules: u8, club: u16) -> u32 {
    let record = record(input, club);
    if rules & RULES_RANKED != 0 && record.points != 0 {
        return RANKED_BASE.wrapping_add(record.points);
    }
    record.strength / UNRANKED_SCALE
}

/// Cup `cup`'s rounds (`nrd`), 0 for no cup.
fn rounds_of(cups: &ContinentalCups, cup: usize) -> usize {
    cups.cups.get(cup).map_or(0, |cup| cup.rounds.len())
}

/// Round `round` of cup `cup` (`RND`): one of the cups' rounds.
fn round_spec(cups: &ContinentalCups, cup: usize, round: usize) -> &ContinentalRound {
    &cups.cups[cup].rounds[round]
}

#[cfg(test)]
pub(crate) mod tests {
    use openswos_competitions_json_resource::SymbolId;
    use openswos_world_rules_resource::{
        AccessClub, AccessEntrant, AccessPlace, Association, AssociationRule, Confederation,
        ContinentalClub, ContinentalCup, Draw, HolderOf, HolderPlace, RankedClub, Route,
    };

    use super::*;

    /// A knockout round of month `month`, drawn `draw`, of `field` places, its winners
    /// `winners`.
    pub(crate) fn knockout(month: u8, draw: Draw, field: u8, winners: Route) -> ContinentalRound {
        ContinentalRound {
            kind: RoundKind::Knockout,
            legs: 2,
            level: TieLevel::AwayGoals,
            neutral: false,
            draw,
            rule: AssociationRule::No,
            groups: 0,
            group_size: 0,
            grounds: 0,
            month,
            winners,
            losers: Route::Out,
            places: [Route::Out; 4],
            holder_first: false,
            main: false,
            field,
            league_stage: 0,
            league_stage_to: Route::Out,
            limited_place: 0,
            limited_count: 0,
            no_fill: false,
        }
    }

    /// A group stage of month `month`, `groups` groups of `size`, its first place's route
    /// `first`.
    pub(crate) fn group_stage(
        month: u8,
        (groups, size): (u8, u8),
        first: Route,
    ) -> ContinentalRound {
        ContinentalRound {
            kind: RoundKind::Groups,
            legs: 0,
            level: TieLevel::Penalties,
            draw: Draw::Groups,
            groups,
            group_size: size,
            grounds: 2,
            places: [first, Route::Out, Route::Out, Route::Out],
            field: groups * size,
            ..knockout(month, Draw::Groups, 0, Route::Out)
        }
    }

    /// A club of file `file`.
    pub(crate) const fn club(file: u8, ordinal: u8) -> Club {
        Club { file, ordinal }
    }

    /// Two cups: A (a two-legged round of 8 in September, its final in October, the main
    /// round) of associations 0 and 1, B (a group stage of 2 groups of 2 in September, its
    /// final in November) of association 2, a guest and association 1's next club.
    pub(crate) fn cups() -> ContinentalCups {
        let cup = |name: &str, rounds| ContinentalCup {
            names: [name.to_owned(), name.to_owned()],
            confederation: Confederation::Conmebol,
            rank: 0,
            contest: true,
            contest_id: None,
            round_names: [0; 8],
            first_holder: None,
            rounds,
        };
        let place = |association, club, cup| AccessPlace {
            cup,
            round: 0,
            entrant: AccessEntrant::Association { association, club },
        };
        let mut a = cup(
            "A",
            vec![
                knockout(9, Draw::Pots2, 8, Route::Round { cup: 0, round: 1 }),
                ContinentalRound {
                    legs: 1,
                    level: TieLevel::ExtraTime,
                    main: true,
                    ..knockout(10, Draw::Order, 4, Route::Champion)
                },
            ],
        );
        a.first_holder = Some(ContinentalClub {
            club: club(10, 5),
            association: 0,
            strength: 900,
        });
        let mut b = cup(
            "B",
            vec![
                ContinentalRound {
                    main: true,
                    ..group_stage(9, (2, 2), Route::Round { cup: 1, round: 1 })
                },
                knockout(11, Draw::Order, 2, Route::Champion),
            ],
        );
        b.confederation = Confederation::Caf;
        ContinentalCups {
            tie_comp_id: 242,
            main_comp_id: 243,
            groups_template: SymbolId("_euroCup".to_owned()),
            knockout_template: SymbolId("_cupWinnersCup".to_owned()),
            associations: vec![
                Association {
                    file: 10,
                    region: Some(0),
                },
                Association {
                    file: 11,
                    region: Some(1),
                },
                Association {
                    file: 12,
                    region: None,
                },
            ],
            cups: vec![a, b],
            access: vec![
                place(0, AccessClub::Champion, 0),
                place(0, AccessClub::Place(2), 0),
                place(1, AccessClub::Champion, 0),
                place(1, AccessClub::CupWinner, 0),
                place(2, AccessClub::Champion, 1),
                place(2, AccessClub::Place(2), 1),
                AccessPlace {
                    cup: 1,
                    round: 0,
                    entrant: AccessEntrant::Guest(0),
                },
                place(1, AccessClub::Next, 1),
            ],
            holders: vec![HolderPlace {
                of: HolderOf::Cup(0),
                cup: 0,
                round: 1,
                own: false,
                even_only: false,
                odd_only: false,
                slot: 0,
            }],
            ranking: vec![RankedClub {
                club: club(10, 0),
                points: 500,
            }],
            guests: vec![ContinentalClub {
                club: club(99, 1),
                association: 7,
                strength: 1600,
            }],
            world_files: vec![10, 11],
            forced: None,
        }
    }

    /// An engine of the fixture's tables: each association's 4 clubs, its league in their
    /// order, association 1's cup won by its third.
    pub(crate) fn engine() -> Conti {
        let mut conti = Conti::new();
        for association in 0..3u8 {
            for ordinal in 0..4u8 {
                let index = usize::from(conti.input.clubs_count);
                conti.input.clubs[index] = SeenClub {
                    id: team_word(club(10 + association, ordinal)),
                    association,
                    strength: 1000 - 100 * u32::from(ordinal),
                    points: 0,
                };
                conti.input.clubs_count += 1;
                conti.input.league[usize::from(association)][usize::from(ordinal)] =
                    conti.input.clubs_count;
            }
        }
        conti.input.cup[1] = 7;
        conti.input.seed = 1234;
        conti
    }

    #[test]
    fn a_team_word_is_its_file_then_its_ordinal() {
        assert_eq!(team_word(club(0x2B, 3)), 0x032B);
    }

    #[test]
    fn club_zero_reads_the_clausura_champions_last_words() {
        let mut input = Input::default();
        input.clausura[122..].copy_from_slice(&[0x0A0B, 0x0105, 0x0010, 0x0002, 7, 1]);
        assert_eq!(
            record(&input, 0),
            SeenClub {
                id: 0x0A0B,
                association: 5,
                strength: 0x0002_0010,
                points: 0x0001_0007,
            }
        );
        input.clubs[2].id = 9;
        assert_eq!(record(&input, 3).id, 9, "a club's own");
        assert_eq!(
            record(&input, u16::MAX),
            SeenClub::default(),
            "none past the table"
        );
    }

    #[test]
    fn a_club_s_weight_is_its_scaled_strength_squared_within_bounds() {
        let mut input = Input::default();
        input.clubs[0].strength = 160;
        input.clubs[1].strength = 0;
        input.clubs[2].strength = u32::MAX;
        assert_eq!(weight(&input, 1), 100);
        assert_eq!(weight(&input, 2), 1, "at least 1");
        assert_eq!(weight(&input, 3), 4000 * 4000, "at most 4000 squared");
    }

    #[test]
    fn a_ranked_club_s_points_are_above_every_unranked_one_under_the_ranked_rules() {
        let mut input = Input::default();
        input.clubs[0] = SeenClub {
            strength: 6400,
            points: 3,
            ..SeenClub::default()
        };
        assert_eq!(points(&input, RULES_RANKED, 1), RANKED_BASE + 3);
        assert_eq!(points(&input, 0, 1), 100, "by strength under the old rules");
        input.clubs[0].points = 0;
        assert_eq!(
            points(&input, RULES_RANKED, 1),
            100,
            "unranked: by strength"
        );
    }

    #[test]
    fn a_cup_s_rounds_are_its_own_and_none_of_no_cup() {
        let cups = cups();
        assert_eq!(rounds_of(&cups, 1), 2);
        assert_eq!(rounds_of(&cups, 5), 0);
        assert_eq!(round_spec(&cups, 1, 0).kind, RoundKind::Groups);
    }

    #[test]
    fn an_entrant_s_place_is_its_byte() {
        let place = EntrantPlace::Round { cup: 3, round: 5 };
        assert_eq!(place.byte(), 0x35);
        assert_eq!(EntrantPlace::of_byte(0x35), place);
        assert_eq!(EntrantPlace::Reserve.byte(), 0xFF);
        assert_eq!(EntrantPlace::of_byte(0xFF), EntrantPlace::Reserve);
    }

    #[test]
    fn an_entrant_s_strength_and_slot_are_one_word() {
        let entrant = EditionEntrant::of_words(0x1234, 0x21, 0x3ABC);
        assert_eq!(entrant.place, EntrantPlace::Round { cup: 2, round: 1 });
        assert_eq!((entrant.strength, entrant.slot), (0x0ABC, 3));
        assert_eq!(entrant.strength_word(), 0x3ABC);
    }

    #[test]
    fn a_new_engine_is_zero_with_no_segment() {
        let conti = Conti::new();
        assert_eq!(conti.rng(), 0);
        assert_eq!(conti.segment, None);
        assert_eq!(conti.input.clubs_count, 0);
        assert_eq!(conti.output.last[0], 0);
    }
}
