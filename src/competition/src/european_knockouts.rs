//! A classic world's European cups played as knockouts (docs/PLAN.md M8 #7c; upstream
//! src/world_europe.c `WorldEurope_DrawMade`, `WorldEurope_RoundPlayed`, `fix_pairs`): in a
//! career, a knockout cup's first round as drawn, and its second as its first round's winners
//! make it, hold no tie of two clubs of one country where a swap of away clubs can avoid it
//! (the UEFA rule of the time: the SWOS 96/97 Mod 3.0's `w_fixpairs`).

use crate::codes::GameKind;
use openswos_world_rules_resource::KNOCKOUT_CUPS;

use super::running::RunningCompetition;

/// The passes a round's ties are mended in at most (`fix_pairs`' 4).
const PASSES: usize = 4;

/// A classic world's knockout cups, as their hooks read the world.
#[derive(Debug, Clone, Copy)]
pub struct KnockoutCups<F> {
    /// The cups' competition ids. Faithful to the original: upstream takes every competition
    /// of id 2 and under for one of them (`euro_knockout`), the three's ids.
    pub comp_ids: [u8; KNOCKOUT_CUPS],
    /// The country of a team file (`World_FileCountry`: a second file's its country's).
    pub file_country: F,
}

impl<F: Fn(u8) -> u8> KnockoutCups<F> {
    /// Whether `competition` is one of the cups played in a career (`euro_knockout`).
    fn plays(&self, competition: &RunningCompetition, game_type: GameKind) -> bool {
        game_type == GameKind::Career && self.comp_ids.contains(&competition.comp_id())
    }

    /// A cup's draw made (`WorldEurope_DrawMade`, after `InitDIYCupFromRecord`'s draw): a
    /// knockout cup's first round's ties mended, in a game of type `game_type`.
    pub fn draw_made(&self, competition: &mut RunningCompetition, game_type: GameKind) {
        if self.plays(competition, game_type) {
            let ties = i32::from(competition.match_pairs_per_round());
            fix_pairs(competition, ties, &self.file_country);
        }
    }

    /// A cup's next round arranged (`WorldEurope_RoundPlayed`, after `CupD_ArrangeNextRound`):
    /// after a knockout cup's first round, its winners' ties, two by two the second round's
    /// (half the first round's ties), mended, in a game of type `game_type`.
    pub fn round_played(&self, competition: &mut RunningCompetition, game_type: GameKind) {
        if self.plays(competition, game_type) && competition.current_round_index() == 0 {
            let ties = i32::from(competition.match_pairs_per_round()) / 2;
            fix_pairs(competition, ties, &self.file_country);
        }
    }
}

/// The country of the club the grid's place `place` names (`COUNTRY(i)`: the team file of its
/// entry in the cup's teams, a place past the grid's or the teams' read on as upstream reads
/// on).
fn country(competition: &RunningCompetition, place: usize, file_country: impl Fn(u8) -> u8) -> u8 {
    let [file, _] = competition.cup_team(usize::from(competition.grid_pairing(place)));
    file_country(file)
}

/// The first `ties` ties of the cup's grid (each two places, home then away) mended
/// (`fix_pairs`): in each pass, each tie of two clubs of one country swaps its away club with
/// the first other tie's whose home club is not of its away club's country and whose away club
/// is not of its home club's; passes until one swaps none, four at most.
fn fix_pairs(competition: &mut RunningCompetition, ties: i32, file_country: impl Fn(u8) -> u8) {
    let ties = usize::try_from(ties).unwrap_or(0);
    let country =
        |competition: &RunningCompetition, place| country(competition, place, &file_country);
    for _ in 0..PASSES {
        let mut changed = false;
        for tie in 0..ties {
            let (home, away) = (
                country(competition, 2 * tie),
                country(competition, 2 * tie + 1),
            );
            if home != away {
                continue;
            }
            let other = (0..ties).find(|&other| {
                other != tie
                    && country(competition, 2 * other) != away
                    && country(competition, 2 * other + 1) != home
            });
            if let Some(other) = other {
                let mine = competition.grid_pairing(2 * tie + 1);
                let theirs = competition.grid_pairing(2 * other + 1);
                competition.set_grid_pairing(2 * tie + 1, theirs);
                competition.set_grid_pairing(2 * other + 1, mine);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A competition of a cup of id `comp_id` whose grid pairs `teams` (each its team file's
    /// first byte), each its own place, in `ties` ties, at round `round`.
    fn cup(comp_id: u8, files: &[u8], round: i16) -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        competition.set_comp_id(comp_id);
        competition.set_current_round_index(round);
        let ties = i16::try_from(files.len() / 2).expect("a few ties");
        competition.set_match_pairs_per_round(ties);
        for (place, &file) in files.iter().enumerate() {
            competition.set_cup_team(place, [file, u8::try_from(place).expect("a place")]);
            competition.set_grid_pairing(place, u8::try_from(place).expect("a place"));
        }
        competition
    }

    /// The files of the grid's clubs, in its order.
    fn grid_files(competition: &RunningCompetition, places: usize) -> Vec<u8> {
        (0..places)
            .map(|place| competition.cup_team(usize::from(competition.grid_pairing(place)))[0])
            .collect()
    }

    /// The knockouts of ids 0 to 2, each file its own country.
    fn knockouts() -> KnockoutCups<fn(u8) -> u8> {
        KnockoutCups {
            comp_ids: [0, 1, 2],
            file_country: |file| file,
        }
    }

    #[test]
    fn a_same_country_tie_swaps_its_away_club_with_another_tie_s() {
        let mut competition = cup(1, &[8, 8, 14, 20], 0);
        knockouts().draw_made(&mut competition, GameKind::Career);
        assert_eq!(grid_files(&competition, 4), [8, 20, 14, 8]);
    }

    #[test]
    fn a_tie_whose_swap_would_make_another_keeps_looking() {
        // The second tie's home club is English: swapping with it would pair two English clubs.
        let mut competition = cup(0, &[8, 8, 8, 14, 20, 21], 0);
        knockouts().draw_made(&mut competition, GameKind::Career);
        assert_eq!(grid_files(&competition, 6), [8, 21, 8, 14, 20, 8]);
    }

    #[test]
    fn a_second_file_is_its_country_s() {
        let mut competition = cup(2, &[8, 108, 14, 20], 0);
        let knockouts = KnockoutCups {
            comp_ids: [0, 1, 2],
            file_country: |file| if file == 108 { 8 } else { file },
        };
        knockouts.draw_made(&mut competition, GameKind::Career);
        assert_eq!(grid_files(&competition, 4), [8, 20, 14, 108]);
    }

    #[test]
    fn only_a_career_s_knockout_cup_is_mended() {
        for (comp_id, game_type) in [(3, GameKind::Career), (0, GameKind::None)] {
            let mut competition = cup(comp_id, &[8, 8, 14, 20], 0);
            knockouts().draw_made(&mut competition, game_type);
            assert_eq!(grid_files(&competition, 4), [8, 8, 14, 20]);
        }
    }

    #[test]
    fn the_second_round_is_mended_after_the_first_only() {
        // The first round's 4 ties: the second's 2, its winners two by two in the grid.
        let mut competition = cup(1, &[8, 8, 14, 20, 0, 0, 0, 0], 0);
        knockouts().round_played(&mut competition, GameKind::Career);
        assert_eq!(grid_files(&competition, 4), [8, 20, 14, 8]);
        let mut later = cup(1, &[8, 8, 14, 20, 0, 0, 0, 0], 1);
        knockouts().round_played(&mut later, GameKind::Career);
        assert_eq!(grid_files(&later, 4), [8, 8, 14, 20]);
    }

    #[test]
    fn ties_that_cannot_be_mended_stay_after_four_passes() {
        let mut competition = cup(0, &[8, 8, 8, 8], 0);
        knockouts().draw_made(&mut competition, GameKind::Career);
        assert_eq!(grid_files(&competition, 4), [8, 8, 8, 8]);
    }
}
