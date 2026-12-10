//! A world's other confederations' club cups (upstream src/world_conti.c, the SWOS 96/97 Mod's
//! conti.c): the season end's tables (`ct_begin`, `ct_table_words`, `ct_country`, `ct_go`), an
//! edition built and played up to the career club's next game (`ct_season`), its results
//! (`ct_result`, `ct_gamein`, `ct_gplace`, `ct_gend`), the segment again (`ct_resume`), the
//! edition finished (`ct_finish`), over the spec, tables and state a test sets; the state after
//! each call read back.

use crate::Oracle;
use crate::ffi;

/// The cups (`CT_NCUP`).
pub const CUPS: usize = 16;

/// A cup's rounds (`CT_NRD`).
pub const ROUNDS: usize = 8;

/// A round's entrants (`CT_NE`).
pub const ENTRANTS: usize = 64;

/// The associations (`CT_NA`).
pub const ASSOCIATIONS: usize = 128;

/// An association's league clubs (`CT_NL`).
pub const LEAGUE_PLACES: usize = 32;

/// The clubs seen (`CT_NC`).
pub const CLUBS: usize = 1024;

/// An edition's entrants (`CT_NED`).
pub const EDITION_ENTRANTS: usize = 440;

/// The career club's results kept (`CT_ED.f`).
pub const RESULTS: usize = 16;

/// A contest list's words (`CT_LP`'s 32).
pub const LIST_ROOM: usize = 32;

/// A segment's clubs (`CT_SEG.club`).
pub const SEGMENT_CLUBS: usize = 32;

/// A club record's bytes (`REC`, `sizeof(TeamFileEx)`).
pub const RECORD: usize = 0x2AC;

/// The records of a country's top division `ct_country` reads (`9`).
pub const TOP_RECORDS: usize = 9;

/// The room of a group end's list (`s_list[64]`).
pub const GROUP_LIST: usize = 64;

/// A club seen, or a holder (`CT_IN.club`, `CT_ST.hold`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContiClub {
    /// `id`.
    pub id: u16,
    /// `assoc`.
    pub assoc: u8,
    /// `str`.
    pub strength: u32,
    /// `pts`.
    pub points: u32,
}

/// An edition played (`CT_OUT`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContiOut {
    /// `ncup`.
    pub ncup: u8,
    /// `winner`.
    pub winner: Vec<u16>,
    /// `second`.
    pub second: Vec<u16>,
    /// `last`.
    pub last: Vec<u8>,
    /// `out_of`.
    pub out_of: Vec<u8>,
    /// `nent`, by cup.
    pub nent: Vec<[u8; ROUNDS]>,
    /// `ent`, cup by cup, round by round.
    pub ent: Vec<u16>,
    /// `res`, cup by cup, round by round.
    pub res: Vec<u8>,
}

/// The edition under way (`CT_ED`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContiEdition {
    /// `mark`.
    pub mark: u16,
    /// `seed`.
    pub seed: u32,
    /// `mgr`.
    pub mgr: u16,
    /// `nf`.
    pub nf: u8,
    /// `pad`.
    pub pad: u8,
    /// `f`: cup, round, value.
    pub f: [[u8; 3]; RESULTS],
    /// `e`, `ne` of them: team word, `cr`, strength / 16 | slot << 12.
    pub e: Vec<(u16, u8, u16)>,
}

/// The career club's next game (`CT_SEG`, kind not `0xFF`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContiSegment {
    /// `cup`.
    pub cup: u8,
    /// `round`.
    pub round: u8,
    /// `kind`.
    pub kind: u8,
    /// `legs`.
    pub legs: u8,
    /// `level`.
    pub level: u8,
    /// `month`.
    pub month: u8,
    /// `pos`.
    pub pos: u8,
    /// `club`, `n` of them.
    pub clubs: Vec<u16>,
}

/// The engine's state: its globals and the generator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContiState {
    /// `CT_IN.seed`.
    pub seed: u32,
    /// `CT_IN.nclub`.
    pub nclub: u16,
    /// `CT_IN.manager`.
    pub manager: u16,
    /// `CT_IN.league`, by association.
    pub league: Vec<[u16; LEAGUE_PLACES]>,
    /// `CT_IN.cup`.
    pub cup: Vec<u16>,
    /// `CT_IN.ap`.
    pub ap: Vec<u16>,
    /// `CT_IN.cl`.
    pub cl: Vec<u16>,
    /// `CT_IN.club`, all [`CLUBS`].
    pub clubs: Vec<ContiClub>,
    /// `CT_ST.mark`.
    pub holders_mark: u16,
    /// `CT_ST.season`.
    pub season: u16,
    /// `CT_ST.hold`.
    pub hold: Vec<ContiClub>,
    /// `CT_OUT`.
    pub out: ContiOut,
    /// `CT_ED`.
    pub edition: ContiEdition,
    /// `CT_SEG`, none for kind `0xFF`.
    pub segment: Option<ContiSegment>,
    /// `CT_LP`'s lists' first words, none for a null pointer.
    pub lists: Vec<Option<[u16; LIST_ROOM]>>,
    /// `g_uefa`.
    pub uefa: u16,
    /// `rng`.
    pub rng: u32,
    /// `TAB`, `ntab` of it.
    pub table: Vec<u16>,
    /// The last call's answer.
    pub reply: ContiReply,
}

/// A call's answer: its value, and the buffers it wrote.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContiReply {
    /// Its return value (0 for a call of none).
    pub value: u32,
    /// `ct_gend`'s rows after it.
    pub rows: Vec<u8>,
    /// `ct_gend`'s list after it (64 bytes, `0xFF` first).
    pub list: Vec<u8>,
}

impl Default for ContiState {
    fn default() -> Self {
        Self {
            seed: 0,
            nclub: 0,
            manager: 0,
            league: vec![[0; LEAGUE_PLACES]; ASSOCIATIONS],
            cup: vec![0; ASSOCIATIONS],
            ap: vec![0; ASSOCIATIONS],
            cl: vec![0; ASSOCIATIONS],
            clubs: vec![ContiClub::default(); CLUBS],
            holders_mark: 0,
            season: 0,
            hold: vec![ContiClub::default(); CUPS],
            out: ContiOut::default(),
            edition: ContiEdition::default(),
            segment: None,
            lists: vec![None; CUPS],
            uefa: 0,
            rng: 0,
            table: Vec::new(),
            reply: ContiReply::default(),
        }
    }
}

/// An engine call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContiCall {
    /// `ct_season`.
    Season,
    /// `ct_finish`.
    Finish,
    /// `ct_result(v)`.
    Result(u32),
    /// `ct_resume`.
    Resume,
    /// `ct_begin`.
    Begin,
    /// `ct_table_words(w, n)`.
    TableWords(Vec<u16>),
    /// `ct_country(stand, cuprec)`: [`TOP_RECORDS`] records, then one.
    Country {
        /// `stand`.
        standing: Vec<u8>,
        /// `cuprec`.
        cup_winner: Vec<u8>,
    },
    /// `ct_go(manager, seed, uefa)`.
    Go {
        /// `manager`.
        manager: u32,
        /// `seed`.
        seed: u32,
        /// `uefa`.
        uefa: u32,
    },
    /// `ct_gamein(id, nx, won)`.
    GameIn {
        /// `id`.
        id: u32,
        /// `nx`.
        next: u32,
        /// `won`.
        won: u32,
    },
    /// `ct_gplace(c, ng, gs, word, played)`.
    GroupPlace {
        /// `c`.
        cup: i32,
        /// `ng`, `gs`.
        shape: (i32, i32),
        /// `word`.
        words: Vec<u16>,
        /// `played`.
        played: Vec<u16>,
    },
    /// `ct_gend(c, ng, gs, row, word, pts, list)`, its list 64 bytes of `0xFF` first.
    GroupEnd {
        /// `c`.
        cup: i32,
        /// `ng`, `gs`.
        shape: (i32, i32),
        /// `row`.
        rows: Vec<u8>,
        /// `word`.
        words: Vec<u16>,
        /// `pts`.
        points: Vec<u16>,
    },
    /// `ct_contest_id(c)`.
    ContestId(i32),
}

impl Oracle {
    /// World 2026-27's baked spec's bytes (`kWorld2627ContiSpec`).
    #[must_use]
    pub fn conti_spec(&mut self) -> Vec<u8> {
        ffi::conti::spec()
    }

    /// `state`'s tables, holders, edition, lists and UEFA holder set as upstream's (the
    /// output, the segment and the statics as a process starts), `spec` its spec; each of
    /// `calls` made, the state after each.
    #[must_use]
    pub fn conti(
        &mut self,
        spec: &[u8],
        state: &ContiState,
        calls: &[ContiCall],
    ) -> Vec<ContiState> {
        ffi::conti::run(spec, state, calls)
    }
}
