//! The career club's play-off's state, kept with the career (upstream include/world_playoff.h
//! `WorldPlayoffState`, `g_worldPlayoff`; `WorldStageTitle`, `g_worldStageTitle`): a new
//! season's or career's is none ([`Default`]: `WorldPlayoff_Reset`,
//! `WorldPlayoff_ResetStageTitles`).

use thiserror::Error;

/// A contest's entrants at most (`WORLD_PLAYOFF_MAX`).
pub const ENTRANTS: usize = 32;

/// A contest's ties at most, every round's (`tw`, `tl`, `sw`: `WORLD_PLAYOFF_MAX`).
pub const TIES: usize = 32;

/// The round under way's real ties at most (`tieA`, `tieB`, `tieT`).
pub const ROUND_TIES: usize = 16;

/// The other divisions simulated early at most (`WORLD_PLAYOFF_EARLY`).
pub const EARLY_DIVISIONS: usize = 9;

/// An early table's rows at most (`WORLD_PLAYOFF_EARLY_ROWS`).
pub const EARLY_ROWS: usize = 24;

/// The stage titles a league decides mid-season (`g_worldStageTitle[3]`).
pub const STAGES: usize = 3;

/// No entrant: a tie not decided (`NOC`).
pub const NO_ENTRANT: u8 = 0xFF;

/// The stage of a season-end play-off (`stage` `0xFF`).
pub const SEASON_END: u8 = 0xFF;

/// A contest the career club plays (`WORLD_PLAYOFF_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContestKind {
    /// The fixed tiers' upper tier's play-out (`WORLD_PLAYOFF_B_PLAYOUT`).
    UpperPlayOut = 1,
    /// Its play-off (`WORLD_PLAYOFF_B_PLAYOFF`).
    UpperPlayOff = 2,
    /// A group's play-out tie (`WORLD_PLAYOFF_GROUP_TIE`).
    GroupTie = 3,
    /// The lower tier's play-off (`WORLD_PLAYOFF_C_PLAYOFF`).
    LowerPlayOff = 4,
    /// A group's placement play-off (`WORLD_PLAYOFF_PLACEMENT`).
    Placement = 5,
    /// A play-off of the league's spec (`WORLD_PLAYOFF_SPEC`).
    Spec = 6,
    /// A contest of groups (`WORLD_PLAYOFF_GROUPS`).
    Groups = 7,
}

/// A contest's kind byte that is none of [`ContestKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("contest kind {0} is none of the play-offs'")]
pub struct UnknownKind(pub u8);

impl TryFrom<u8> for ContestKind {
    type Error = UnknownKind;

    fn try_from(byte: u8) -> Result<Self, Self::Error> {
        Ok(match byte {
            1 => Self::UpperPlayOut,
            2 => Self::UpperPlayOff,
            3 => Self::GroupTie,
            4 => Self::LowerPlayOff,
            5 => Self::Placement,
            6 => Self::Spec,
            7 => Self::Groups,
            other => return Err(UnknownKind(other)),
        })
    }
}

impl ContestKind {
    /// The kind of byte `byte`, none for 0 (`WORLD_PLAYOFF_NONE`).
    ///
    /// # Errors
    ///
    /// [`UnknownKind`] for a byte of no kind.
    pub fn of_byte(byte: u8) -> Result<Option<Self>, UnknownKind> {
        if byte == 0 {
            return Ok(None);
        }
        Self::try_from(byte).map(Some)
    }

    /// The byte of `kind`, 0 for none.
    #[must_use]
    pub fn byte(kind: Option<Self>) -> u8 {
        kind.map_or(0, |kind| kind as u8)
    }
}

/// An entrant of the contest (`team`, `prio`, `pts`, `won`, `gf`, `place`, `group`, `glob` at
/// its index).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Entrant {
    /// Its team word `{country, ordinal}` (`team`).
    pub team: u16,
    /// Its priority: a level tie goes to the lower, the place or the seed (`prio`).
    pub priority: u8,
    /// Its points (`pts`).
    pub points: u16,
    /// Its wins (`won`).
    pub won: u16,
    /// Its goals scored (`gf`).
    pub scored: u16,
    /// Its table place (`place`).
    pub place: u8,
    /// Its group (`group`).
    pub group: u8,
    /// Its global number (`glob`).
    pub global: u16,
}

/// A tie's result (`tw`, `tl`, `sw` at its index): its winner's and loser's entrants
/// ([`NO_ENTRANT`] not decided), its series' wins (the better placed's in the low nibble).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TieResult {
    /// Its winner (`tw`).
    pub winner: u8,
    /// Its loser (`tl`).
    pub loser: u8,
    /// Its series' wins (`sw`).
    pub series: u8,
}

/// A real tie of the round under way (`tieA`, `tieB`, `tieT` at its index): its entrants, the
/// first at home, and its tie's index.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct RoundTie {
    /// The first entrant (`tieA`).
    pub first: u8,
    /// The second (`tieB`).
    pub second: u8,
    /// Its tie (`tieT`).
    pub tie: u8,
}

/// A row of a division's final table simulated early (`WorldPlayoffRow`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct EarlyRow {
    /// Its team word (`team`).
    pub team: u16,
    /// Its matches played (`played`).
    pub played: u16,
    /// Its wins (`won`).
    pub won: u16,
    /// Its draws (`drawn`).
    pub drawn: u16,
    /// Its losses (`lost`).
    pub lost: u16,
    /// Its goals scored (`gf`).
    pub scored: u16,
    /// Its goals conceded (`ga`).
    pub conceded: u16,
    /// Its points (`pts`).
    pub points: u16,
}

/// A row of a division's final table as the contests read it (`TableRow`): its club's global
/// number and its figures, its team word among them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TableRow {
    /// Its club's global number (`glob`).
    pub global: u16,
    /// Its figures (`r`; `team` its team word).
    pub row: EarlyRow,
}

/// A division's final table simulated early, kept for the season end (`earlyDiv`, `earlyN`,
/// `earlyRow` at its index).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct EarlyTable {
    /// Its division (`earlyDiv`).
    pub division: u8,
    /// Its rows kept (`earlyN`).
    pub count: u8,
    /// Its rows, by place (`earlyRow`).
    pub rows: [EarlyRow; EARLY_ROWS],
}

/// The contest under way or played this season (`WorldPlayoffState`, `g_worldPlayoff`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct PlayoffState {
    /// Its kind, none for no contest (`kind`).
    pub kind: Option<ContestKind>,
    /// Its entrants (`n`).
    pub count: u8,
    /// A level tie decided by extra time and penalties, not by the better placed (`etp`;
    /// kept as read, a round's extra time and penalties).
    pub penalties: u8,
    /// A group's tie's round flags (legs, extra time, penalties; `rules`).
    pub rules: u8,
    /// A group's placement play-off's final's (`rules2`).
    pub final_rules: u8,
    /// Its entrants, in entrant order.
    pub entrants: [Entrant; ENTRANTS],
    /// The league cup winner's entrant, its stand-in (`cup`).
    pub cup: u8,
    /// The round under way's real ties (`ties`; the byes after them).
    pub ties: u8,
    /// Those ties.
    pub round: [RoundTie; ROUND_TIES],
    /// The other divisions simulated early (`early`).
    pub early: u8,
    /// Their tables.
    pub early_tables: [EarlyTable; EARLY_DIVISIONS],
    /// Its last tie's winner, 0 not decided (`winner`).
    pub winner: u16,
    /// A spec's contest: the league's country (`country`).
    pub country: u8,
    /// Its play-off's index (`pidx`).
    pub play_off: u8,
    /// A stage title's stage (0 to 2), [`SEASON_END`] a season-end play-off (`stage`).
    pub stage: u8,
    /// The season it was built in, the world's seasons ended + 1 (`season`).
    pub season: u8,
    /// Its first week, mid-season after its stage's last; 0 after the league (`week`).
    pub week: u8,
    /// Each tie's result.
    pub results: [TieResult; TIES],
    /// The contest's first game round, the ones before decided at its build (`g0`).
    pub first_game: u8,
    /// The game rounds skipped since (`skip`).
    pub skipped: u8,
    /// A contest played in parts: this part's end game round, 0 the last (`gend`).
    pub part_end: u8,
    /// Its next part to build at the calendar's advance (`more`; kept as read).
    pub more: u8,
}

/// A stage title the career club's division decided mid-season (`WorldStageTitle`), read by
/// the season end instead of a simulation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct StageTitle {
    /// The season it was decided in, the world's seasons ended + 1 (`season`).
    pub season: u8,
    /// Decided (`done`; kept as read).
    pub done: u8,
    /// Its champion's and runner-up's team words, `0xFFFF` none (`team`).
    pub teams: [u16; 2],
    /// Their global numbers (`glob`).
    pub globals: [u16; 2],
    /// The career club's result in it, the season record's code, 0 not in it (`clubResult`).
    pub club_result: i8,
    /// Its play-off's index + 1, the record line's name (`pidx1`).
    pub play_off: u8,
}

/// The stage titles of the career club's league this season (`g_worldStageTitle`).
pub type StageTitles = [StageTitle; STAGES];

impl PlayoffState {
    /// The entrant at `index`, none past them.
    #[must_use]
    pub fn entrant(&self, index: u8) -> Option<&Entrant> {
        self.entrants.get(usize::from(index))
    }

    /// The team word of the entrant at `index`, none past the entrants.
    #[must_use]
    pub fn team(&self, index: u8) -> Option<u16> {
        self.entrant(index).map(|entrant| entrant.team)
    }

    /// The priority of `team` among the entrants (`prio_of`), none for none of them.
    #[must_use]
    pub(crate) fn priority_of(&self, team: u16) -> Option<u8> {
        self.entrants[..usize::from(self.count).min(ENTRANTS)]
            .iter()
            .find(|entrant| entrant.team == team)
            .map(|entrant| entrant.priority)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_its_byte_and_back() {
        for byte in 1..=7 {
            let kind = ContestKind::try_from(byte).expect("a kind");
            assert_eq!(ContestKind::byte(Some(kind)), byte);
            assert_eq!(ContestKind::of_byte(byte), Ok(Some(kind)));
        }
        assert_eq!(ContestKind::of_byte(0), Ok(None));
        assert_eq!(ContestKind::byte(None), 0);
        assert_eq!(ContestKind::try_from(0), Err(UnknownKind(0)));
        assert_eq!(ContestKind::of_byte(8), Err(UnknownKind(8)));
    }

    #[test]
    fn a_reset_state_is_all_none() {
        let state = PlayoffState::default();
        assert_eq!(state.kind, None);
        assert_eq!(
            state.results[0].winner, 0,
            "upstream's reset zeroes, not NOC"
        );
        assert_eq!(StageTitles::default()[2], StageTitle::default());
    }

    #[test]
    fn a_team_s_priority_is_its_first_entrant_s_among_the_count() {
        let mut state = PlayoffState {
            count: 2,
            ..PlayoffState::default()
        };
        state.entrants[0] = Entrant {
            team: 7,
            priority: 3,
            ..Entrant::default()
        };
        state.entrants[1] = Entrant {
            team: 7,
            priority: 1,
            ..Entrant::default()
        };
        state.entrants[2] = Entrant {
            team: 9,
            priority: 5,
            ..Entrant::default()
        };
        assert_eq!(state.priority_of(7), Some(3));
        assert_eq!(state.priority_of(9), None, "past the count");
        assert_eq!(state.team(1), Some(7));
        assert_eq!(state.team(32), None);
    }
}
