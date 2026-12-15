//! The season end's divisions' scratch (docs/PLAN.md M7 #8h2a; upstream src/diy_competition.c
//! `DIY_LoadLeagueScratchFromTable`, `DIY_SaveLeagueScratchToTable`,
//! `DIY_UpdatePromotionRelegationScratchCounts`, `DIY_ApplyPromotionRelegationWeightsToScratch`,
//! `DIY_CopyCompetitionTeamIndexTable`, `DIY_ValidateLeagueScratchBuffer`): each team's move of
//! division by its global number (one down a promotion, one up a relegation, a play-off's weight),
//! made from the career's divisions' table and written back to it; the career club's moves noted
//! for its animations; a league's qualified teams' indices gathered; the scratch's checks (all its
//! moves summing to none, the loaded team file's too).

use thiserror::Error;

use super::state::{CareerState, HeldTeam};
use openswos_common::TeamFileNumber;
use openswos_competition::cup::{CupPlayError, winners_first};
use openswos_competition::league::{PlayError, season_moves};
use openswos_competition::running::RunningCompetition;
use openswos_sim::MatchTeam;
use openswos_world::TeamNumbering;

/// Upstream's halts: the moves summing to something (`0x4444`), the loaded file's
/// (`0x5555`).
const SCRATCH_SUM: u16 = 0x4444;

/// See [`SCRATCH_SUM`].
const FILE_SUM: u16 = 0x5555;

/// The global team numbers the scratch keeps a move for (upstream include/swos_types.h
/// `GLOBAL_TEAM_NUMBERS`, a worlds' build's: the original's 2000 grown).
pub const GLOBAL_TEAM_NUMBERS: usize = 2560;

/// Why the scratch cannot be made as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ScratchError {
    /// Upstream halts (`PanicHaltLoop`) with this reason.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// A league's moves.
    #[error(transparent)]
    League(#[from] PlayError),
    /// A cup's winners.
    #[error(transparent)]
    Cup(#[from] CupPlayError),
    /// A team of an identity past the career's selected teams (upstream reads past them).
    #[error("no team of identity {0}")]
    NoTeam(i32),
    /// A team the career holds none of (upstream halts in `VerifyTeamLoaded`).
    #[error("team {0:#06x} is not held")]
    NotHeld(u16),
    /// A global number past the scratch (upstream writes past it).
    #[error("global number {0} past the scratch")]
    PastScratch(u16),
    /// A play-off's weights fewer than its teams' squares, or a place past its teams (upstream
    /// reads past them).
    #[error("a play-off's weights past their table")]
    Weights,
}

/// The season end's divisions' scratch: each team's move by its global number, and whether the
/// career club was promoted or relegated (`_playPromotedAnimation`, `_playRelegatedAnimation`,
/// the career's scalars).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scratch {
    /// Each team's move, by its global number.
    pub moves: Vec<u8>,
}

impl Scratch {
    /// The scratch made from the career's divisions' table (`DIY_LoadLeagueScratchFromTable`):
    /// its [`GLOBAL_TEAM_NUMBERS`] moves, none past a shorter one's (a save of the original's
    /// length).
    #[must_use]
    pub fn load(state: &CareerState) -> Self {
        let table = &state.scalars.diy_league_season_state_table;
        let mut moves = table[..table.len().min(GLOBAL_TEAM_NUMBERS)].to_vec();
        moves.resize(GLOBAL_TEAM_NUMBERS, 0);
        Self { moves }
    }

    /// The scratch written back to the career's divisions' table
    /// (`DIY_SaveLeagueScratchToTable`), a shorter table grown to it.
    pub fn save(&self, state: &mut CareerState) {
        let table = &mut state.scalars.diy_league_season_state_table;
        if table.len() < self.moves.len() {
            table.resize(self.moves.len(), 0);
        }
        table[..self.moves.len()].copy_from_slice(&self.moves);
    }

    /// The transfer market's teams moved to the divisions the scratch gives them, each by its
    /// global number's move past the career's table's (a byte's, wrapping): before the scratch
    /// is saved.
    ///
    /// Not the original's, nor upstream's: the season's end pools its teams with the ended
    /// season's divisions, and the season after selects its teams from the pool first, so a
    /// club gone up or down played on under its old division; a job offer looked for it in a
    /// league it had left, and the game halted. Corrected alike in the oracle's copy of the C
    /// (src/career_init.c `InitializeNewSeason`).
    ///
    /// # Errors
    ///
    /// [`ScratchError::PastScratch`] for a global number past the scratch; the state is left.
    pub(crate) fn move_pooled(&self, state: &mut CareerState) -> Result<(), ScratchError> {
        let before = Self::load(state);
        let counted = usize::from(state.scalars.tmd_team_count);
        let mut pooled = state.teams.tmd.clone();
        for record in pooled.iter_mut().take(counted) {
            let mut team = MatchTeam::selected(record);
            let global = team.global_number().cast_unsigned();
            let at = usize::from(global);
            let (Some(after), Some(before)) = (self.moves.get(at), before.moves.get(at)) else {
                return Err(ScratchError::PastScratch(global));
            };
            let moved = after.wrapping_sub(*before);
            team.set_league(team.league().wrapping_add(moved));
            *record = team.image().try_into().expect("a record");
        }
        state.teams.tmd = pooled;
        Ok(())
    }

    /// The move of the team of global number `global` by `delta` (a byte's, wrapping).
    fn moved(&mut self, global: u16, delta: u8) -> Result<(), ScratchError> {
        let slot = self
            .moves
            .get_mut(usize::from(global))
            .ok_or(ScratchError::PastScratch(global))?;
        *slot = slot.wrapping_add(delta);
        Ok(())
    }

    /// A league's season's moves counted (`DIY_UpdatePromotionRelegationScratchCounts`): its
    /// promoted ([`season_moves`]) one down, its relegated one up, each by its record's global
    /// number (a selected team's by its identity, the career club's of a negative one); the
    /// club's promotion or relegation noted. A cup or a tournament moves none.
    ///
    /// # Errors
    ///
    /// The moves' refusal, a team of no identity held, a global number past the scratch; the
    /// scratch is left part changed.
    pub fn count_moves(
        &mut self,
        state: &mut CareerState,
        competition: &RunningCompetition,
    ) -> Result<(), ScratchError> {
        let moves = season_moves(competition)?;
        for (identities, delta, promoted) in [
            (&moves.promoted, u8::MAX, true),
            (&moves.relegated, 1, false),
        ] {
            for &identity in identities {
                let held = held_of(identity);
                let global = state
                    .held_record(held)
                    .map(|record| MatchTeam::selected(record).global_number().cast_unsigned())
                    .ok_or(ScratchError::NoTeam(identity))?;
                self.moved(global, delta)?;
                if held == HeldTeam::Club {
                    if promoted {
                        state.scalars.play_promoted_animation = 1;
                    } else {
                        state.scalars.play_relegated_animation = 1;
                    }
                }
            }
        }
        Ok(())
    }

    /// A play-off's weights applied (`DIY_ApplyPromotionRelegationWeightsToScratch`): its ties'
    /// winners put first; each of its teams' places in turn (its grid's, signed), a row of
    /// `weights` a place, the place's weight (when any) added to the move of the cup's team of
    /// that place (the record the career holds: its global number); the club's moved up its
    /// relegation, down its promotion noted.
    ///
    /// # Errors
    ///
    /// The winners' refusal, weights past their table, a team not held, a global number past
    /// the scratch; left part changed.
    pub fn apply_weights(
        &mut self,
        state: &mut CareerState,
        (competition, weights): (&mut RunningCompetition, &[u8]),
        auto_advance: bool,
    ) -> Result<(), ScratchError> {
        winners_first(competition)?;
        let teams = usize::try_from(competition.num_teams()).unwrap_or_default();
        for place in 0..teams {
            if !RunningCompetition::has_grid_pairing(place) {
                return Err(ScratchError::Weights);
            }
            let index = competition.grid_pairing(place).cast_signed();
            let at = isize::try_from(place * teams).map_err(|_| ScratchError::Weights)?
                + isize::from(index);
            let weight = usize::try_from(at)
                .ok()
                .and_then(|at| weights.get(at))
                .copied()
                .ok_or(ScratchError::Weights)?;
            if weight == 0 {
                continue;
            }
            let team = competition
                .cup_team_signed(i16::from(index))
                .map(u16::from_be_bytes)
                .ok_or(ScratchError::Weights)?;
            let held = state
                .cached_team(team, auto_advance)
                .ok_or(ScratchError::NotHeld(team))?;
            let record = state.held_record(held).ok_or(ScratchError::NotHeld(team))?;
            let global = MatchTeam::selected(record).global_number().cast_unsigned();
            self.moved(global, weight)?;
            if held == HeldTeam::Club {
                if weight.cast_signed() < 0 {
                    state.scalars.play_promoted_animation = 1;
                } else {
                    state.scalars.play_relegated_animation = 1;
                }
            }
        }
        Ok(())
    }

    /// The scratch's checks (`DIY_ValidateLeagueScratchBuffer`): its moves summing to none (in
    /// a byte), else a halt; with a team file loaded, its teams' moves too (the file's first
    /// team's global number on, as many as it has; a country over two files: the country's
    /// numbers), else a halt.
    ///
    /// # Errors
    ///
    /// The halts.
    pub fn validate(
        &self,
        state: &CareerState,
        numbering: &TeamNumbering,
    ) -> Result<(), ScratchError> {
        let sum = |moves: &[u8]| moves.iter().fold(0u8, |sum, &byte| sum.wrapping_add(byte));
        if sum(&self.moves) != 0 {
            return Err(ScratchError::Halt(SCRATCH_SUM));
        }
        let Some(file) = state.teams.file.as_ref() else {
            return Ok(());
        };
        // The buffer's count word and its first record's file and global number (an empty
        // file's zeros).
        let mut count = u16::try_from(file.records.len()).unwrap_or(u16::MAX);
        let (first_file, mut offset) = file.records.first().map_or((0, 0), |record| {
            let [first_file, ..] = *record;
            let global = MatchTeam::selected(record).global_number().cast_unsigned();
            (first_file, global)
        });
        if count != 0 {
            let country = numbering.file_country(TeamFileNumber(first_file));
            if numbering.second_file(country).is_some() {
                offset = numbering.base(country);
                let next = numbering.base(TeamFileNumber(country.0.wrapping_add(1)));
                count = next.wrapping_sub(offset);
            }
        }
        let start = usize::from(offset);
        let moves = self
            .moves
            .get(start..start + looped(count))
            .ok_or(ScratchError::PastScratch(offset))?;
        if sum(moves) != 0 {
            return Err(ScratchError::Halt(FILE_SUM));
        }
        Ok(())
    }
}

/// The team of identity `identity` (`diy_resolve_team`): the selected team of its place, the
/// career club of any negative one.
fn held_of(identity: i32) -> HeldTeam {
    usize::try_from(identity).map_or(HeldTeam::Club, HeldTeam::Selected)
}

/// The times upstream's loop over `count` runs (`for (int16_t i = count - 1; i >= 0; i--)`).
/// Faithful to the original: a count past `0x8000` runs none.
pub(crate) fn looped(count: u16) -> usize {
    if count.wrapping_sub(1).cast_signed() < 0 {
        0
    } else {
        usize::from(count)
    }
}

/// A league's qualified teams' indices gathered (`DIY_CopyCompetitionTeamIndexTable`): its
/// qualified teams by division, as many as its promotions and its relegations
/// (`competitionFinished + numRounds`, a word), after `gathered`.
///
/// # Errors
///
/// [`ScratchError::Weights`] when they are past the competition's table.
pub fn gather_qualified(
    competition: &RunningCompetition,
    gathered: &mut Vec<u16>,
) -> Result<(), ScratchError> {
    let count = competition
        .competition_finished()
        .cast_unsigned()
        .wrapping_add(competition.num_rounds().cast_unsigned());
    for index in 0..looped(count) {
        if !RunningCompetition::has_qualified_team_by_division(index) {
            return Err(ScratchError::Weights);
        }
        gathered.push(competition.qualified_team_by_division(index));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::{CLUB, COUNTRY, career, numbering};
    use crate::state::TeamFile;
    use openswos_competition::cup::ResultFlags;
    use openswos_competition::running::{IMAGE_LEN, StandingsRow};
    use openswos_competitions_json_resource::CompetitionType;
    use openswos_sim::RECORD_LEN;
    use openswos_world_rules_resource::SecondFile;

    /// The selected team's global number, the club's.
    const SELECTED_GLOBAL: u16 = 100;

    /// See [`SELECTED_GLOBAL`].
    const CLUB_GLOBAL: u16 = 200;

    /// A standings row's bytes.
    const ROW_BYTES: u16 = 18;

    /// The selected team's number (the career's tests' one: its country's second).
    const SELECTED: u16 = u16::from_be_bytes([COUNTRY, 2]);

    /// A file of [`COUNTRY`]'s, its second.
    const SECOND: u8 = 0xC4;

    /// The tests' career: its selected team and its club of their global numbers.
    fn state() -> CareerState {
        let mut state = career();
        let record = state
            .held_record_mut(HeldTeam::Selected(0))
            .expect("a selected team");
        record[2..4].copy_from_slice(&SELECTED_GLOBAL.to_le_bytes());
        state.club[2..4].copy_from_slice(&CLUB_GLOBAL.to_le_bytes());
        state
    }

    /// A league of 4 its places' rows in order, the top's team `top`, the bottom's `bottom`;
    /// `promoted` up, `relegated` down.
    fn league((top, bottom): (i32, i32), (promoted, relegated): (i16, i16)) -> RunningCompetition {
        let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        competition.set_num_teams(4);
        competition.set_round_complete(promoted);
        competition.set_current_round_index(relegated);
        for place in 0..4 {
            let row = u16::try_from(place).expect("a place");
            competition.set_team_entry_offset(place, row * ROW_BYTES);
        }
        for (row, team) in [(0, top), (3, bottom)] {
            let standing = competition.row(row);
            competition.set_row(row, StandingsRow { team, ..standing });
        }
        competition
    }

    /// A cup of one tie, the club at home and the selected team away, its `result`.
    fn cup(result: u8) -> RunningCompetition {
        let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        competition.set_kind(CompetitionType::Cup);
        competition.set_num_teams(2);
        competition.set_match_pairs_per_round(1);
        competition.set_grid_pairing(0, 0);
        competition.set_grid_pairing(1, 1);
        competition.set_cup_round_result(0, result);
        competition.set_cup_team(0, CLUB.to_be_bytes());
        competition.set_cup_team(1, SELECTED.to_be_bytes());
        competition
    }

    /// An empty scratch.
    fn scratch() -> Scratch {
        Scratch {
            moves: vec![0; GLOBAL_TEAM_NUMBERS],
        }
    }

    /// The scratch's moves of the selected team and the club.
    fn moves_of(scratch: &Scratch) -> (u8, u8) {
        (
            scratch.moves[usize::from(SELECTED_GLOBAL)],
            scratch.moves[usize::from(CLUB_GLOBAL)],
        )
    }

    /// The club's animations' flags: promoted, relegated.
    fn flags(state: &CareerState) -> (u16, u16) {
        (
            state.scalars.play_promoted_animation,
            state.scalars.play_relegated_animation,
        )
    }

    #[test]
    fn the_scratch_is_the_table_padded_and_written_back_grown() {
        let mut state = state();
        state.scalars.diy_league_season_state_table = vec![1, 2, 3];
        let mut scratch = Scratch::load(&state);
        assert_eq!(scratch.moves.len(), GLOBAL_TEAM_NUMBERS);
        assert_eq!(scratch.moves[..4], [1, 2, 3, 0]);
        scratch.moves[GLOBAL_TEAM_NUMBERS - 1] = 7;
        scratch.save(&mut state);
        let table = &state.scalars.diy_league_season_state_table;
        assert_eq!(table.len(), GLOBAL_TEAM_NUMBERS);
        assert_eq!(
            (table[..3].to_vec(), table[GLOBAL_TEAM_NUMBERS - 1]),
            (vec![1, 2, 3], 7)
        );
        assert_eq!(Scratch::load(&state), scratch);
    }

    #[test]
    fn the_pooled_teams_move_as_the_scratch_past_the_table() {
        let pooled = |global: i16, league: u8| {
            let mut team = MatchTeam::selected(&[0; RECORD_LEN]);
            team.set_global_number(global);
            team.set_league(league);
            team.image().try_into().expect("a record")
        };
        let mut state = state();
        // The table: the second team down one before. The scratch: the first up one, the second
        // down one more, the third as it was.
        state.scalars.diy_league_season_state_table = vec![0, 1, 1];
        let mut scratch = Scratch::load(&state);
        scratch.moves[0] = u8::MAX;
        scratch.moves[1] = 2;
        state.teams.tmd = vec![pooled(0, 1), pooled(1, 1), pooled(2, 1), pooled(0, 1)].into();
        state.scalars.tmd_team_count = 3;
        scratch.move_pooled(&mut state).expect("moved");
        let leagues: Vec<u8> = state
            .teams
            .tmd
            .iter()
            .map(|record| MatchTeam::selected(record).league())
            .collect();
        assert_eq!(leagues, [0, 2, 1, 1], "the fourth not counted");
        let past = i16::try_from(GLOBAL_TEAM_NUMBERS).expect("small");
        state.teams.tmd = vec![pooled(0, 1), pooled(past, 1)].into();
        state.scalars.tmd_team_count = 2;
        let before = state.clone();
        assert_eq!(
            scratch.move_pooled(&mut state),
            Err(ScratchError::PastScratch(past.cast_unsigned()))
        );
        assert_eq!(state, before);
    }

    #[test]
    fn a_league_moves_its_promoted_down_and_its_relegated_up() {
        let mut state = state();
        let mut scratch = scratch();
        scratch
            .count_moves(&mut state, &league((0, -1), (1, 1)))
            .expect("counted");
        assert_eq!(moves_of(&scratch), (u8::MAX, 1));
        assert_eq!(flags(&state), (0, 1));
        let mut state = self::state();
        // Any negative identity is the club's.
        scratch
            .count_moves(&mut state, &league((-5, 0), (1, 1)))
            .expect("counted");
        assert_eq!(moves_of(&scratch), (0, 0));
        assert_eq!(flags(&state), (1, 0));
    }

    #[test]
    fn a_league_of_no_moves_and_a_cup_move_none() {
        let mut state = state();
        let mut scratch = scratch();
        scratch
            .count_moves(&mut state, &league((0, -1), (0, 0)))
            .expect("counted");
        let mut cup = league((0, -1), (1, 1));
        cup.set_kind(CompetitionType::Cup);
        scratch.count_moves(&mut state, &cup).expect("counted");
        assert_eq!((scratch, flags(&state)), (self::scratch(), (0, 0)));
    }

    #[test]
    fn a_team_past_the_selected_or_a_number_past_the_scratch_is_refused() {
        let mut state = state();
        let mut scratch = scratch();
        assert_eq!(
            scratch.count_moves(&mut state, &league((1, -1), (1, 0))),
            Err(ScratchError::NoTeam(1))
        );
        let past = u16::try_from(GLOBAL_TEAM_NUMBERS).expect("a word");
        state.club[2..4].copy_from_slice(&past.to_le_bytes());
        assert_eq!(
            scratch.count_moves(&mut state, &league((0, -1), (0, 1))),
            Err(ScratchError::PastScratch(past))
        );
        let mut competition = league((0, 0), (1, 0));
        competition.set_team_entry_offset(0, 1);
        assert!(matches!(
            scratch.count_moves(&mut state, &competition),
            Err(ScratchError::League(PlayError::EntryNotRow(1)))
        ));
    }

    #[test]
    fn a_play_off_weights_its_teams_by_their_places() {
        // The club at home wins: it is first, its row's first weight; the selected team
        // second, its row's second.
        let weights = [u8::MAX, 0, 0, 1];
        let mut state = state();
        let mut scratch = scratch();
        let mut competition = cup(0);
        scratch
            .apply_weights(&mut state, (&mut competition, &weights), false)
            .expect("applied");
        assert_eq!(moves_of(&scratch), (1, u8::MAX));
        assert_eq!(flags(&state), (1, 0));
        // The selected team away wins: first now, the club second.
        let mut state = self::state();
        let mut scratch = self::scratch();
        let mut competition = cup(ResultFlags::AWAY_WON);
        let weights = [0, 2, 1, 0];
        scratch
            .apply_weights(&mut state, (&mut competition, &weights), false)
            .expect("applied");
        assert_eq!(
            (competition.grid_pairing(0), competition.grid_pairing(1)),
            (1, 0)
        );
        assert_eq!(moves_of(&scratch), (2, 1));
        assert_eq!(flags(&state), (0, 1));
    }

    #[test]
    fn a_play_off_past_its_weights_or_of_a_team_not_held_is_refused() {
        let mut state = state();
        let mut scratch = scratch();
        assert_eq!(
            scratch.apply_weights(&mut state, (&mut cup(0), &[1, 0, 0]), false),
            Err(ScratchError::Weights)
        );
        let mut competition = cup(0);
        competition.set_grid_pairing(0, u8::MAX);
        assert_eq!(
            scratch.apply_weights(&mut state, (&mut competition, &[1; 4]), false),
            Err(ScratchError::Weights)
        );
        let mut competition = cup(0);
        competition.set_cup_team(0, [COUNTRY, 9]);
        assert_eq!(
            scratch.apply_weights(&mut state, (&mut competition, &[1, 0, 0, 0]), false),
            Err(ScratchError::NotHeld(u16::from_be_bytes([COUNTRY, 9])))
        );
        let mut competition = cup(0);
        competition.set_match_pairs_per_round(i16::MAX);
        assert!(matches!(
            scratch.apply_weights(&mut state, (&mut competition, &[0; 4]), false),
            Err(ScratchError::Cup(CupPlayError::TiesPastGrid(i16::MAX)))
        ));
    }

    #[test]
    fn the_scratch_must_balance_and_the_loaded_file_too() {
        let mut state = state();
        let mut numbering = numbering(false);
        let mut scratch = scratch();
        scratch.moves[usize::from(SELECTED_GLOBAL)] = 1;
        assert_eq!(
            scratch.validate(&state, &numbering),
            Err(ScratchError::Halt(SCRATCH_SUM))
        );
        scratch.moves[usize::from(CLUB_GLOBAL)] = u8::MAX;
        assert_eq!(scratch.validate(&state, &numbering), Ok(()));
        // A file of 2 from the selected team's number: its move unbalanced.
        let mut record = *state.held_record(HeldTeam::Selected(0)).expect("a team");
        state.teams.file = Some(TeamFile {
            number: COUNTRY,
            records: vec![record; 2].into(),
        });
        assert_eq!(
            scratch.validate(&state, &numbering),
            Err(ScratchError::Halt(FILE_SUM))
        );
        // Its first number past the moves of the two: none of them in it.
        record[2..4].copy_from_slice(&(SELECTED_GLOBAL + 1).to_le_bytes());
        state.teams.file = Some(TeamFile {
            number: COUNTRY,
            records: vec![record; 2].into(),
        });
        assert_eq!(scratch.validate(&state, &numbering), Ok(()));
        // An empty file: none, even of the country of file 0 over two files (its buffer's
        // first record none).
        state.teams.file = Some(TeamFile {
            number: COUNTRY,
            records: Vec::new().into(),
        });
        let mut of_file_0 = numbering.clone();
        of_file_0.second_files.push(SecondFile {
            country: TeamFileNumber(0),
            file: TeamFileNumber(SECOND),
        });
        of_file_0.set_base(TeamFileNumber(1), CLUB_GLOBAL);
        assert_eq!(scratch.validate(&state, &of_file_0), Ok(()));
        // The country over two files: its whole range, the second's first record telling.
        record[0] = SECOND;
        state.teams.file = Some(TeamFile {
            number: SECOND,
            records: vec![record].into(),
        });
        numbering.second_files.push(SecondFile {
            country: TeamFileNumber(COUNTRY),
            file: TeamFileNumber(SECOND),
        });
        numbering.set_base(TeamFileNumber(COUNTRY), SELECTED_GLOBAL);
        numbering.set_base(TeamFileNumber(COUNTRY + 1), CLUB_GLOBAL);
        assert_eq!(
            scratch.validate(&state, &numbering),
            Err(ScratchError::Halt(FILE_SUM))
        );
        numbering.set_base(TeamFileNumber(COUNTRY + 1), CLUB_GLOBAL + 1);
        assert_eq!(scratch.validate(&state, &numbering), Ok(()));
        // A range going down: past 0x8000 as a count, none.
        numbering.set_base(TeamFileNumber(COUNTRY + 1), 0);
        assert_eq!(scratch.validate(&state, &numbering), Ok(()));
        // A range past the scratch: refused.
        let past = u16::try_from(GLOBAL_TEAM_NUMBERS).expect("a word") + SELECTED_GLOBAL;
        numbering.set_base(TeamFileNumber(COUNTRY + 1), past);
        assert_eq!(
            scratch.validate(&state, &numbering),
            Err(ScratchError::PastScratch(SELECTED_GLOBAL))
        );
    }

    #[test]
    fn a_league_gathers_its_promotions_and_relegations_qualified() {
        let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        for index in 0..3 {
            competition
                .set_qualified_team_by_division(index, u16::try_from(index + 7).expect("a word"));
        }
        competition.set_competition_finished(2);
        competition.set_num_rounds(1);
        let mut gathered = vec![1];
        gather_qualified(&competition, &mut gathered).expect("gathered");
        assert_eq!(gathered, [1, 7, 8, 9]);
        // A count past 0x8000: none.
        competition.set_competition_finished(i16::MIN);
        gather_qualified(&competition, &mut gathered).expect("gathered");
        assert_eq!(gathered.len(), 4);
        // Past the competition: refused.
        competition.set_competition_finished(i16::MAX);
        competition.set_num_rounds(1);
        assert_eq!(
            gather_qualified(&competition, &mut gathered),
            Err(ScratchError::Weights)
        );
    }

    #[test]
    fn a_signed_word_loop_runs_its_count_to_0x8000() {
        assert_eq!(
            [0, 1, 0x8000, 0x8001, u16::MAX].map(looped),
            [0, 1, 0x8000, 0, 0]
        );
        assert_eq!(held_of(-1), HeldTeam::Club);
        assert_eq!(held_of(i32::MIN), HeldTeam::Club);
        assert_eq!(held_of(3), HeldTeam::Selected(3));
    }
}
