//! The career club's qualifying ties (docs/PLAN.md M8 #6g2b; upstream src/uefa_coef.c
//! `make_tie`, `UefaQual_SeasonTie`, `UefaQual_RestoreTie`, `UefaQual_TieDecided`,
//! `UefaQual_Daily`, `UefaQual_RoundStringIndex`; the Mod's uefaq.py `uq_daily`, MIT): each tie
//! a two-legged contest of the club and its opponent (the first leg in its round's week of
//! August, the second two weeks later), in the European cups' slot as a European cup is. When
//! one is decided the club's next tie takes the slot or, its ties over, the league phases'
//! lists are rewritten with its results ([`QualifyingState::resolve`]) and the league phase it
//! reached takes the slot.
//!
//! The tie contests' ids and names are the world's ([`World::qualifying_ties`]); their format
//! is the component's own, as the Mod's.
//!
//! [`QualifyingState::resolve`]: openswos_competition::uefa_access::QualifyingState::resolve
//! [`World::qualifying_ties`]: openswos_world::World::qualifying_ties

use openswos_world_rules_resource::TieContest;

use super::{SeasonTie, UefaQualifying, swapped};
use openswos_competition::slot_cup::{BuiltCup, SlotCup};
use openswos_competition::uefa_access::{
    ALL_CUPS, CUPS, Cup, LEAGUE_PHASE_CLUBS, MARK, Resolution, Round,
};

/// A first qualifying round's first leg's week (`tie_week`: eighths of a month from January).
const FIRST_ROUND_WEEK: u8 = 0x31;

/// A second qualifying round's (`tie_week`).
const SECOND_ROUND_WEEK: u8 = 0x35;

/// A third qualifying round's (`tie_week`).
const THIRD_ROUND_WEEK: u8 = 0x39;

/// A play-off's (`tie_week`'s default).
const PLAY_OFF_WEEK: u8 = 0x3C;

/// The weeks from a tie's first leg to its second (`endMonth = w + 2`).
const SECOND_LEG_WEEKS: u8 = 2;

/// A tie's substitutes and a win's points (`subsAndPointsForWin` 0x35).
const TIE_SUBSTITUTES: u8 = 0x35;

/// A tie's round's rules: two legs, extra time, penalties (`roundRuleFlags[0]` 0x94).
const TIE_RULES: u8 = 0x94;

/// A tie of no country (`teamNumber` -1): no adjective before its name.
const NO_COUNTRY: i8 = -1;

/// The European cups' slot's index of the Champions League's tie, the other cups' after it
/// (`4 + c`; the European cups' own 0 to 2, the Copa's 3).
const FIRST_TIE_INDEX: u16 = 4;

/// The round names a tie's round takes (`_cupRoundStringTable`'s FIRST ROUND, SECOND ROUND,
/// THIRD ROUND, FOURTH ROUND: Q1, Q2, Q3, the play-off).
const ROUND_NAMES: [u8; 4] = [0, 1, 2, 3];

/// What the career club's day played brings its ties (`UefaQual_Daily`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TieStep {
    /// Its next tie, for the European cups' slot.
    Next(SeasonTie),
    /// No tie left (the bracket's mark cleared): each cup's first clubs, as many as its list
    /// has and 36 at most (our team numbers), into its league phase's list; the league phase
    /// the career club reached, for the European cups' slot: none, out of Europe, its last tie
    /// staying there.
    Done {
        /// The lists.
        lists: [Vec<u16>; CUPS],
        /// The league phase reached.
        destination: Option<Cup>,
    },
}

impl SeasonTie {
    /// Its cup (`COMP(r)`).
    #[must_use]
    pub const fn cup(&self) -> Cup {
        self.round.cup()
    }

    /// Its first leg's week (`tie_week`). Faithful to the original: a league phase, never a
    /// tie's round, takes the play-offs' (the switch's default).
    #[must_use]
    pub const fn week(&self) -> u8 {
        match self.round {
            Round::ClQ1 | Round::ElQ1 | Round::CoQ1 => FIRST_ROUND_WEEK,
            Round::ClQ2 | Round::ClQ2Nc | Round::ElQ2 | Round::CoQ2 | Round::CoQ2Ch => {
                SECOND_ROUND_WEEK
            }
            Round::ClQ3
            | Round::ClQ3Nc
            | Round::ElQ3
            | Round::ElQ3Ch
            | Round::CoQ3
            | Round::CoQ3Ch => THIRD_ROUND_WEEK,
            Round::ClLs
            | Round::ClPo
            | Round::ClPoNc
            | Round::ElLs
            | Round::ElPo
            | Round::CoLs
            | Round::CoPo
            | Round::CoPoCh => PLAY_OFF_WEEK,
        }
    }

    /// Its index in the European cups' slot (`4 + c`).
    #[must_use]
    pub fn slot_index(&self) -> u16 {
        let cup = u16::try_from(self.cup().index()).expect("three cups");
        FIRST_TIE_INDEX + cup
    }

    /// Its contest's record (`make_tie`), its cup's of the world's tie contests `contests`: its
    /// first leg in its week, its second two weeks later; its clubs paired as listed, the
    /// career club first; two legs, extra time and penalties, no away goals; no country's; on
    /// the continental suspensions' track (upstream `continental_record` names its id).
    #[must_use]
    pub fn record(&self, contests: &[TieContest; CUPS]) -> BuiltCup {
        let contest = &contests[self.cup().index()];
        let week = self.week();
        BuiltCup {
            cup: SlotCup {
                comp_id: contest.competition,
                team_number: NO_COUNTRY,
                weeks: [week, week + SECOND_LEG_WEEKS],
                round_rules: vec![TIE_RULES],
                names: contest.names.clone(),
                teams: vec![self.club, self.opponent],
                continental: true,
            },
            substitutes: TIE_SUBSTITUTES,
            away_goals: false,
        }
    }
}

/// The cup of the European cups' slot's index `index`, a tie's; none for another.
fn tie_cup(index: u16) -> Option<Cup> {
    let at = index.checked_sub(FIRST_TIE_INDEX)?;
    ALL_CUPS.get(usize::from(at)).copied()
}

impl UefaQualifying {
    /// The tie kept, its contest's record made of it (`s_tie`), none.
    #[must_use]
    pub fn kept_tie(&self) -> Option<SeasonTie> {
        self.tie
    }

    /// The career club `club`'s tie the season starts with (`UefaQual_SeasonTie`): the tie
    /// kept when it is `club`'s, none.
    #[must_use]
    pub fn season_tie(&self, club: u16) -> Option<SeasonTie> {
        self.tie.filter(|tie| tie.club == club)
    }

    /// A loaded career's tie under way for the European cups' slot's index `index`
    /// (`UefaQual_RestoreTie`: the record is not saved), the career club `club`: the bracket's
    /// next tie, kept, when its cup is the index's; or, the ties over and the club out of Europe
    /// (the mark cleared), the last one played, which the slot still shows. None for another
    /// index, no career club, no tie left; the tie kept unchanged when none is next.
    pub fn restore_tie(&mut self, index: u16, club: u16) -> Option<SeasonTie> {
        let cup = tie_cup(index)?;
        let state = &self.state;
        if state.manager == 0 {
            return None;
        }
        let resolution = if state.mark == MARK {
            state.resolve()
        } else {
            if state.bracket.is_empty() || state.ties_played == 0 {
                return None;
            }
            state.resolve_with(state.ties_played - 1, state.results)
        };
        let Resolution::Next { round, opponent } = resolution else {
            return None;
        };
        let tie = SeasonTie {
            club,
            round,
            opponent: swapped(opponent),
        };
        self.tie = Some(tie);
        (tie.cup() == cup).then_some(tie)
    }

    /// A two-legged tie decided (`UefaQual_TieDecided`, as the contest under way, of competition
    /// id `comp_id`, tells it): when the contest is one of the world's tie contests `contests`
    /// and the career club `club` one of its clubs (`first` against `second`, the second
    /// winning or not), its winner kept for the day's end.
    pub fn tie_decided(
        &mut self,
        (contests, comp_id): (&[TieContest; CUPS], u8),
        (first, second, second_won): (u16, u16, bool),
        club: u16,
    ) {
        if contests
            .iter()
            .any(|contest| contest.competition == comp_id)
            && (first == club || second == club)
        {
            self.tie_winner = if second_won { second } else { first };
        }
    }

    /// The day just played (`UefaQual_Daily`), the career club `club` (a national coach's,
    /// `national`, plays none): the tie decided today, once, while the bracket is the club's,
    /// its result kept and the ties played counted; then its next tie, kept, or, none left, the
    /// final lists and the league phase reached (the tie kept cleared when one is). None for no
    /// tie decided or another career's.
    pub fn daily(&mut self, club: u16, national: bool) -> Option<TieStep> {
        let winner = std::mem::take(&mut self.tie_winner);
        // Faithful to the original: a winner of team number 0 is none.
        if winner == 0 {
            return None;
        }
        let state = &mut self.state;
        if state.mark != MARK || state.manager == 0 || state.manager != swapped(club) || national {
            return None;
        }
        if winner == club {
            // Faithful to the original: past the 8th tie, the result's bit falls off the byte.
            let bit = 1u32.checked_shl(u32::from(state.ties_played)).unwrap_or(0);
            let [low, ..] = bit.to_le_bytes();
            state.results |= low;
        }
        state.ties_played = state.ties_played.wrapping_add(1);
        match state.resolve() {
            Resolution::Next { round, opponent } => {
                let tie = SeasonTie {
                    club,
                    round,
                    opponent: swapped(opponent),
                };
                self.tie = Some(tie);
                Some(TieStep::Next(tie))
            }
            Resolution::Done { destination, lists } => {
                state.mark = 0;
                let lists = std::array::from_fn(|cup| {
                    let count = usize::from(state.list_counts[cup]).min(LEAGUE_PHASE_CLUBS);
                    lists[cup][..count]
                        .iter()
                        .map(|&word| swapped(word))
                        .collect()
                });
                if destination.is_some() {
                    self.tie = None;
                }
                Some(TieStep::Done { lists, destination })
            }
        }
    }

    /// The name of a round of the contest of competition id `comp_id`
    /// (`UefaQual_RoundStringIndex`), when it is one of the world's tie contests `contests`: the
    /// first to the fourth round's, by the week of the tie kept for its cup (Q1, Q2, Q3, the
    /// play-off; the contest's name says which qualifying), the first's when none is kept;
    /// none for another contest.
    #[must_use]
    pub fn round_name_index(&self, contests: &[TieContest; CUPS], comp_id: u8) -> Option<u8> {
        let cup = contests
            .iter()
            .position(|contest| contest.competition == comp_id)?;
        let week = self
            .tie
            .filter(|tie| tie.cup().index() == cup)
            .map_or(0, |tie| tie.week());
        let [first, second, third, fourth] = ROUND_NAMES;
        Some(if week < SECOND_ROUND_WEEK {
            first
        } else if week < THIRD_ROUND_WEEK {
            second
        } else if week < PLAY_OFF_WEEK {
            third
        } else {
            fourth
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_competition::uefa_access::{ALL_ROUNDS, QualifyingState, Tie};

    /// The career club, ours (`{file, ordinal}`), and its Mod's word.
    const CLUB: u16 = 0x0805;

    /// Its opponents, the Mod's words.
    const OPPONENTS: [u16; 3] = [0x0311, 0x0412, 0x0513];

    /// The world's tie contests in the tests.
    fn contests() -> [TieContest; CUPS] {
        [(239, "CL"), (240, "EL"), (241, "UECL")].map(|(competition, short)| TieContest {
            competition,
            names: [format!("QUAL. {short} LONG"), format!("Q. {short}")],
        })
    }

    /// A bracket of the career club's three ties (each the first club, through in the
    /// simulation): the Champions League's Q2 and Q3, then its play-off; it then reaches the
    /// league phase, listed first.
    fn state() -> QualifyingState {
        let manager = swapped(CLUB);
        let tie = |round, opponent| Tie {
            round,
            first_through: true,
            first: manager,
            second: opponent,
        };
        let mut lists = [[0; LEAGUE_PHASE_CLUBS]; CUPS];
        lists[0][0] = manager;
        lists[0][1] = 0x0920;
        lists[1][0] = 0x0A21;
        QualifyingState {
            mark: MARK,
            manager,
            bracket: vec![
                tie(Round::ClQ2, OPPONENTS[0]),
                tie(Round::ClQ3, OPPONENTS[1]),
                tie(Round::ClPo, OPPONENTS[2]),
            ],
            list_counts: [2, 1, 0],
            lists,
            ..QualifyingState::default()
        }
    }

    fn qualifying() -> UefaQualifying {
        let mut qualifying = UefaQualifying::new();
        qualifying.state = state();
        qualifying
    }

    fn decided(qualifying: &mut UefaQualifying, won: bool) {
        let opponent = 0x0102;
        qualifying.tie_decided((&contests(), 239), (CLUB, opponent, !won), CLUB);
    }

    #[test]
    fn a_tie_s_record_is_its_cup_s_contest_in_its_round_s_week() {
        let tie = SeasonTie {
            club: CLUB,
            round: Round::ElQ3Ch,
            opponent: 0x1203,
        };
        assert_eq!(tie.cup(), Cup::Europa);
        assert_eq!(tie.slot_index(), 5);
        assert_eq!(
            tie.record(&contests()),
            BuiltCup {
                cup: SlotCup {
                    comp_id: 240,
                    team_number: -1,
                    weeks: [0x39, 0x3B],
                    round_rules: vec![0x94],
                    names: ["QUAL. EL LONG".to_owned(), "Q. EL".to_owned()],
                    teams: vec![CLUB, 0x1203],
                    continental: true,
                },
                substitutes: 0x35,
                away_goals: false,
            }
        );
        let week = |round| {
            SeasonTie {
                club: CLUB,
                round,
                opponent: 0,
            }
            .week()
        };
        // Upstream's `tie_week`, round by round (`ALL_ROUNDS`' order).
        let weeks: Vec<u8> = ALL_ROUNDS.into_iter().map(week).collect();
        assert_eq!(
            weeks,
            [
                0x3C, 0x3C, 0x3C, 0x39, 0x39, 0x35, 0x35, 0x31, // the Champions League's
                0x3C, 0x3C, 0x39, 0x39, 0x35, 0x31, // the Europa League's
                0x3C, 0x3C, 0x3C, 0x39, 0x39, 0x35, 0x35, 0x31, // the Conference League's
            ],
            "the league phases the switch's default"
        );
    }

    #[test]
    fn the_season_starts_with_the_career_club_s_tie_only() {
        let mut qualifying = qualifying();
        assert_eq!(qualifying.season_tie(CLUB), None);
        let tie = SeasonTie {
            club: CLUB,
            round: Round::ClQ2,
            opponent: 0x1103,
        };
        qualifying.tie = Some(tie);
        assert_eq!(qualifying.season_tie(CLUB), Some(tie));
        assert_eq!(qualifying.season_tie(0x0806), None, "another club's career");
    }

    #[test]
    fn a_won_tie_brings_the_next_and_the_last_the_lists() {
        let mut qualifying = qualifying();
        assert_eq!(qualifying.daily(CLUB, false), None, "no tie decided");
        decided(&mut qualifying, true);
        let next = qualifying.daily(CLUB, false).expect("a step");
        let tie = SeasonTie {
            club: CLUB,
            round: Round::ClQ3,
            opponent: swapped(OPPONENTS[1]),
        };
        assert_eq!(next, TieStep::Next(tie));
        assert_eq!(qualifying.tie, Some(tie));
        assert_eq!(qualifying.state.ties_played, 1);
        assert_eq!(qualifying.state.results, 0b1);
        assert_eq!(qualifying.daily(CLUB, false), None, "once");
        decided(&mut qualifying, true);
        qualifying.daily(CLUB, false).expect("the play-off");
        decided(&mut qualifying, true);
        let done = qualifying.daily(CLUB, false).expect("the end");
        assert_eq!(
            done,
            TieStep::Done {
                lists: [vec![CLUB, 0x2009], vec![0x210A], Vec::new()],
                destination: Some(Cup::Champions),
            }
        );
        assert_eq!(qualifying.state.mark, 0);
        assert_eq!(qualifying.state.results, 0b111);
        assert_eq!(qualifying.tie, None, "the league phase takes the slot");
    }

    #[test]
    fn a_lost_tie_out_of_europe_keeps_its_record() {
        let mut qualifying = qualifying();
        qualifying.state.bracket.truncate(1);
        decided(&mut qualifying, false);
        let done = qualifying.daily(CLUB, false).expect("the end");
        let TieStep::Done { lists, destination } = done else {
            panic!("no tie left");
        };
        assert_eq!(destination, None);
        assert_eq!(lists[0], [swapped(OPPONENTS[0]), 0x2009]);
        let kept = SeasonTie {
            club: CLUB,
            round: Round::ClQ2,
            opponent: 0x1103,
        };
        assert_eq!(qualifying.state.results, 0);
        qualifying.tie = Some(kept);
        decided(&mut qualifying, false);
        assert_eq!(qualifying.daily(CLUB, false), None, "the mark cleared");
        assert_eq!(qualifying.tie, Some(kept));
    }

    #[test]
    fn another_career_s_day_or_contest_counts_nothing() {
        let mut qualifying = qualifying();
        qualifying.tie_decided((&contests(), 238), (CLUB, 0x0102, false), CLUB);
        qualifying.tie_decided((&contests(), 239), (0x0101, 0x0102, false), CLUB);
        assert_eq!(qualifying.tie_winner, 0);
        decided(&mut qualifying, true);
        assert_eq!(qualifying.daily(CLUB, true), None, "a national coach's");
        assert_eq!(qualifying.tie_winner, 0, "taken all the same");
        decided(&mut qualifying, true);
        assert_eq!(qualifying.daily(0x0806, false), None, "another club's");
        assert_eq!(qualifying.state, state());
    }

    #[test]
    fn a_loaded_career_restores_the_tie_of_its_slot_s_index() {
        let mut qualifying = qualifying();
        let first = SeasonTie {
            club: CLUB,
            round: Round::ClQ2,
            opponent: swapped(OPPONENTS[0]),
        };
        assert_eq!(qualifying.restore_tie(3, CLUB), None, "the Copa's");
        assert_eq!(qualifying.restore_tie(7, CLUB), None);
        assert_eq!(qualifying.restore_tie(4, CLUB), Some(first));
        assert_eq!(qualifying.restore_tie(5, CLUB), None, "another cup's");
        assert_eq!(qualifying.tie, Some(first), "kept all the same");
        qualifying.state.mark = 0;
        assert_eq!(qualifying.restore_tie(4, CLUB), None, "none played");
        qualifying.state.ties_played = 2;
        qualifying.state.results = 0b01;
        let second = SeasonTie {
            club: CLUB,
            round: Round::ClQ3,
            opponent: swapped(OPPONENTS[1]),
        };
        assert_eq!(
            qualifying.restore_tie(4, CLUB),
            Some(second),
            "out of Europe: the last one played"
        );
        qualifying.state.mark = MARK;
        qualifying.state.ties_played = 3;
        qualifying.state.results = 0b111;
        qualifying.tie = Some(first);
        assert_eq!(qualifying.restore_tie(4, CLUB), None, "no tie left");
        assert_eq!(qualifying.tie, Some(first), "unchanged");
        qualifying.state.manager = 0;
        assert_eq!(qualifying.restore_tie(4, CLUB), None, "no career club");
    }

    #[test]
    fn a_tie_s_round_is_named_by_its_week() {
        let mut qualifying = qualifying();
        let contests = contests();
        assert_eq!(qualifying.round_name_index(&contests, 238), None);
        assert_eq!(
            qualifying.round_name_index(&contests, 240),
            Some(0),
            "none kept"
        );
        for (round, name) in [
            (Round::ElQ1, 0),
            (Round::ElQ2, 1),
            (Round::ElQ3, 2),
            (Round::ElPo, 3),
        ] {
            qualifying.tie = Some(SeasonTie {
                club: CLUB,
                round,
                opponent: 0,
            });
            assert_eq!(
                qualifying.round_name_index(&contests, 240),
                Some(name),
                "{round:?}"
            );
            assert_eq!(
                qualifying.round_name_index(&contests, 239),
                Some(0),
                "another cup's"
            );
        }
    }
}
