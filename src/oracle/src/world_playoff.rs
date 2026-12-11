//! The career club's own play-off as the season end reads it (upstream src/world_playoff.c:
//! `WorldPlayoff_WinnerOf`, `WorldPlayoff_ItalianResult`, `WorldPlayoff_StageTitle`,
//! `WorldPlayoff_PlayedTie`, `WorldPlayoff_PlayedTitle`, `WorldPlayoff_RestoreEarlyTable`): the
//! questions asked of a state the test writes, World 2026-27's tables answering the play-offs'
//! specs; an early table restored into a competition the test writes. And the contests built at
//! the league's end (M8 #6i4: `group_tie`, `group_placement`, `c_playoff`) of a league's rules
//! the test sets, the other groups' seasons simulated early its tables; the pack's knockouts
//! (M8 #6i5: `k_*`) and their build (`k_make_ex`, `spec_playoff`) of World 2026-27's leagues.

use crate::Oracle;
use crate::ffi;
use crate::play::Teams;
use crate::running::IMAGE_LEN;

/// A contest's entrants and ties at most (`WORLD_PLAYOFF_MAX`).
pub const ENTRANTS: usize = 32;

/// The other divisions simulated early at most (`WORLD_PLAYOFF_EARLY`).
pub const EARLY_DIVISIONS: usize = 9;

/// An early table's rows at most (`WORLD_PLAYOFF_EARLY_ROWS`).
pub const EARLY_ROWS: usize = 24;

/// A stage title (`WorldStageTitle`; its club result zero).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StageTitleSetup {
    /// `season`.
    pub season: u8,
    /// `done`.
    pub done: u8,
    /// `team`.
    pub teams: [u16; 2],
    /// `glob`.
    pub globals: [u16; 2],
    /// `pidx1`.
    pub play_off: u8,
}

/// The state the questions read (`g_worldPlayoff`'s, the rest zero; `g_worldStageTitle`;
/// `g_worldCups.seasons`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryState {
    /// `kind`.
    pub kind: u8,
    /// `n`.
    pub count: u8,
    /// `country`.
    pub country: u8,
    /// `pidx`.
    pub play_off: u8,
    /// `season`.
    pub season: u8,
    /// `winner`.
    pub winner: u16,
    /// `team`.
    pub teams: [u16; ENTRANTS],
    /// `tw`.
    pub winners: [u8; ENTRANTS],
    /// `tl`.
    pub losers: [u8; ENTRANTS],
    /// `g_worldStageTitle`.
    pub titles: [StageTitleSetup; 3],
    /// `g_worldCups.seasons`.
    pub seasons: u8,
}

/// A question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Query {
    /// `WorldPlayoff_WinnerOf(play_off, tie)`.
    WinnerOf {
        /// `pidx`.
        play_off: i32,
        /// `tie`.
        tie: i32,
    },
    /// `WorldPlayoff_ItalianResult(k)`.
    Italian(i32),
    /// `WorldPlayoff_StageTitle(stage)`.
    StageTitle(i32),
    /// `WorldPlayoff_PlayedTie(play_off, a, b)`.
    PlayedTie {
        /// `pidx`.
        play_off: i32,
        /// `a`.
        a: u16,
        /// `b`.
        b: u16,
    },
    /// `WorldPlayoff_PlayedTitle(play_off)`.
    PlayedTitle(i32),
}

/// An answer: the function's result (a title's: 1 found, 0 none) and the words it wrote (a
/// winner's first; a title's champion, runner-up; a stage title's teams, then its globals),
/// zero where it wrote none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Answer {
    /// The result.
    pub result: i32,
    /// The words written.
    pub words: [u16; 4],
}

/// An early row (`WorldPlayoffRow`): team, played, won, drawn, lost, gf, ga, pts.
pub type EarlyRowSetup = [u16; 8];

/// The early tables (`early`, `earlyDiv`, `earlyN`, `earlyRow`; the rest of the state zero).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlySetup {
    /// `early`.
    pub early: u8,
    /// `earlyDiv`.
    pub divisions: [u8; EARLY_DIVISIONS],
    /// `earlyN`.
    pub counts: [u8; EARLY_DIVISIONS],
    /// `earlyRow`.
    pub rows: Box<[[EarlyRowSetup; EARLY_ROWS]; EARLY_DIVISIONS]>,
}

/// A row of a final table (`TableRow`): its club's global number, its figures (team, played,
/// won, drawn, lost, gf, ga, pts).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TableRowSetup {
    /// `glob`.
    pub global: u16,
    /// `r` (`team` its team word).
    pub row: EarlyRowSetup,
}

/// A division's season simulated early (`simulate_early`): the competition the stub of
/// `Career_AutoAdvanceInternationalCompetitionFixtures` writes, its teams and their team words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlySeason {
    /// The division simulated.
    pub division: u16,
    /// The competition after.
    pub image: Box<[u8; IMAGE_LEN]>,
    /// Its teams (their global numbers).
    pub teams: Teams,
    /// Their team words.
    pub words: Vec<u16>,
}

/// The contest built (`world_playoff.c`'s static builders).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Builder {
    /// `group_tie`.
    GroupTie,
    /// `group_placement`.
    Placement,
    /// `c_playoff`.
    LowerPlayOff,
}

/// What a builder is given: the league's rules (`LeaguePlayoffs`' `country`, `italy` 1,
/// `serieB`, `groupFirst`, `groups`, `spec`; the rest none), the division
/// (`_currentDivisionIndex`, the builders' `d`), its final table, the career club's place, the
/// test's hold (`LeaguePlayoffs_TestHeld`), the other divisions' seasons, the league cup's
/// winner before and after it is played early.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildSetup {
    /// `country`.
    pub country: u8,
    /// `serieB`, `groupFirst`, `groups`.
    pub tiers: [u8; 3],
    /// `spec`, its closing 0 included.
    pub spec: Vec<u8>,
    /// The division.
    pub division: u16,
    /// Its final table, by place (`team`, `pts`; `c_playoff`'s `own`).
    pub table: Vec<TableRowSetup>,
    /// `mine`.
    pub mine: i32,
    /// `LeaguePlayoffs_TestHeld`.
    pub test_held: bool,
    /// The other divisions' seasons.
    pub seasons: Vec<EarlySeason>,
    /// `WorldCups_LeagueCupWinner` before the cup is played early.
    pub cup_winner: u16,
    /// After (`WorldCups_PlayLeagueCupEarly`, the stub's: when none before).
    pub early_cup_winner: u16,
}

/// The state a builder leaves (`g_worldPlayoff`'s fields the builders write) and the names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Built {
    /// The builder's return.
    pub result: i32,
    /// `kind`.
    pub kind: u8,
    /// `n`.
    pub count: u8,
    /// `etp`.
    pub penalties: u8,
    /// `rules`.
    pub rules: u8,
    /// `rules2`.
    pub final_rules: u8,
    /// `cup`.
    pub cup: u8,
    /// Each entrant's `team`, `prio`, `pts`, `won`, `gf`, `place`, `group`.
    pub entrants: Vec<(u16, u8, u16, u16, u16, u8, u8)>,
    /// `early`, `earlyDiv`, `earlyN`, `earlyRow`.
    pub early: EarlySetup,
    /// `s_tieName` after, to its 0.
    pub tie_name: Vec<u8>,
    /// `s_pName` after, to its 0.
    pub placement_name: Vec<u8>,
}

/// A play-off of the spec's contest as its knockout's functions read it (`g_worldPlayoff`'s
/// fields, the rest zero; `_selTeamNumber`; `s_pendStage`: its table kept or not, its play-off;
/// a test league's spec or World 2026-27's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnockoutSetup {
    /// `country`.
    pub country: u8,
    /// A test league's spec, its closing 0 included (`World_LeaguePlayoffs` answering it alone,
    /// the country's); none, World 2026-27's.
    pub spec: Option<Vec<u8>>,
    /// `pidx`.
    pub play_off: u8,
    /// `n`.
    pub count: u8,
    /// `stage`.
    pub stage: u8,
    /// `season`.
    pub season: u8,
    /// `team`.
    pub teams: [u16; ENTRANTS],
    /// `glob`.
    pub globals: [u16; ENTRANTS],
    /// `prio`.
    pub priorities: [u8; ENTRANTS],
    /// `pts`.
    pub points: [u16; ENTRANTS],
    /// `tw`.
    pub winners: [u8; ENTRANTS],
    /// `tl`.
    pub losers: [u8; ENTRANTS],
    /// `ties`.
    pub ties: u8,
    /// `tieA`, `tieB`, `tieT`.
    pub round: [[u8; 3]; 16],
    /// `_selTeamNumber`.
    pub club: u16,
    /// `s_pendStage`'s play-off when its table is kept (`n` not 0), none else.
    pub kept: Option<u8>,
}

/// A knockout function called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnockoutOp {
    /// `k_games(k_spec(), ...)`.
    Games,
    /// `k_members(k_spec(), r, ...)`.
    Members(i32),
    /// `k_build(k_spec(), g, 0)`.
    Build(i32),
    /// `k_waiting(k_spec(), sr, ...)`.
    Waiting(i32),
    /// `k_club_res()`.
    ClubResult,
    /// `k_done()`.
    Done,
}

/// A stage title after (`WorldStageTitle`): season, done, teams, globals, club result, play-off
/// + 1.
pub type TitleAfter = (u8, u8, [u16; 2], [u16; 2], i8, u8);

/// What a knockout function left: its return, the list it wrote (`k_games`' rounds then games;
/// `k_members`' members; `k_waiting`'s byes), the ties' results and the round under way, the
/// stage titles, `s_pendStage`'s `on` and play-off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnockoutAfter {
    /// The return.
    pub result: i32,
    /// The list written.
    pub list: Vec<i32>,
    /// `tw`.
    pub winners: [u8; ENTRANTS],
    /// `tl`.
    pub losers: [u8; ENTRANTS],
    /// `ties`.
    pub ties: u8,
    /// `tieA`, `tieB`, `tieT`.
    pub round: [[u8; 3]; 16],
    /// `g_worldStageTitle`.
    pub titles: [TitleAfter; 3],
    /// `s_pendStage.on`, `.pidx`.
    pub pending: (u8, u8),
}

/// A contest's build (M8 #6i5b): `k_make_ex` over its tables, or `spec_playoff` over the career
/// club's division's final table, the other divisions' seasons simulated early its tables.
#[derive(Debug, Clone)]
pub enum MakeOp {
    /// `k_make_ex`: each table's division and rows (`team`, `glob`, `won`, `gf`, `ga`, `pts`),
    /// the play-off, the stage.
    Make {
        /// The tables.
        tables: Vec<(i32, Vec<[u16; 6]>)>,
        /// `pidx`.
        play_off: i32,
        /// `stage`.
        stage: i32,
    },
    /// `spec_playoff`: the division, its final table, the seasons simulated early.
    Club {
        /// `d`.
        division: i32,
        /// `own`.
        own: Vec<TableRowSetup>,
        /// The early seasons, by division.
        seasons: Vec<EarlySeason>,
    },
}

/// A contest's build's setup: World 2026-27's league of `country` (its rules, groups and
/// promedio the tables'), the stage banks, promedio and winners reset, the career club, the
/// world's seasons ended.
#[derive(Debug, Clone)]
pub struct MakeSetup {
    /// The league's country.
    pub country: u8,
    /// `_selTeamNumber`.
    pub club: u16,
    /// `g_worldCups.seasons`.
    pub seasons: u8,
    /// The build.
    pub op: MakeOp,
}

/// What a contest's build left: its return, the state, the contest's names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    /// The return.
    pub result: i32,
    /// `kind`.
    pub kind: u8,
    /// `n`.
    pub count: u8,
    /// `country`, `pidx`, `stage`, `season`.
    pub contest: [u8; 4],
    /// The entrants' `team`, `glob`, `prio`, `pts`.
    pub entrants: Vec<(u16, u16, u8, u16)>,
    /// `tw`.
    pub winners: [u8; ENTRANTS],
    /// `tl`.
    pub losers: [u8; ENTRANTS],
    /// `ties`.
    pub ties: u8,
    /// `tieA`, `tieB`, `tieT`.
    pub round: [[u8; 3]; 16],
    /// `g0`, `skip`, `gend`, `more`, `week`.
    pub parts: [u8; 5],
    /// The early tables.
    pub early: EarlySetup,
    /// `s_kName`, `s_kShort`.
    pub names: (Vec<u8>, Vec<u8>),
}

impl Oracle {
    /// `queries` asked of `state`, in a row: upstream's answers.
    #[must_use]
    pub fn world_playoff_queries(&mut self, state: &QueryState, queries: &[Query]) -> Vec<Answer> {
        ffi::world_playoff::queries(state, queries)
    }

    /// `WorldPlayoff_RestoreEarlyTable(division)` of `early` over the competition `image`, its
    /// teams `teams` (their team words `words`): the image after.
    #[must_use]
    pub fn world_playoff_restore(
        &mut self,
        early: &EarlySetup,
        image: &[u8; IMAGE_LEN],
        teams: &Teams,
        words: &[u16],
        division: u16,
    ) -> Box<[u8; IMAGE_LEN]> {
        ffi::world_playoff::restore(early, image, teams, words, division)
    }

    /// `builder` of `setup` over a reset state: the state after and the names.
    #[must_use]
    pub fn world_playoff_build(&mut self, builder: Builder, setup: &BuildSetup) -> Built {
        ffi::world_playoff::build(builder, setup)
    }

    /// `op` over `setup`, World 2026-27's tables answering the play-offs' specs: what it left.
    #[must_use]
    pub fn world_playoff_knockout(
        &mut self,
        setup: &KnockoutSetup,
        op: KnockoutOp,
    ) -> KnockoutAfter {
        ffi::world_playoff::knockout(setup, op)
    }

    /// The build of `setup` over a reset state: what it left, the names as they were before
    /// put back after.
    #[must_use]
    pub fn world_playoff_make(&mut self, setup: &MakeSetup) -> Made {
        ffi::world_playoff::make(setup)
    }
}
