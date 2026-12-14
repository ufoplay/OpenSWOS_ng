//! Which of the original game's bugs are fixed.
//!
//! Each bug is a flag of its own: the code a bug lives in asks for its flag alone, and plays
//! the original's way without it. All are fixed by default ([`BugFixes::default`]).

use bitflags::bitflags;

bitflags! {
    /// The original game's bugs that are fixed, one flag each: set, the bug is fixed; clear,
    /// the game plays as the original does.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct BugFixes: u16 {
        /// The goalkeeper's duel with the man in front of him reads the attacker's own
        /// finishing. The original reads that of the goalkeeper's team-mate at the attacker's
        /// place, and rates the last man of his team to head or tackle.
        const KEEPER_DUEL = 1 << 0;
        /// The computer's man on the ball kicks on with the goal a step to either side of his
        /// facing. The original takes only the clockwise step, its other test never met.
        const AI_KICK_ON = 1 << 1;
        /// Each own goal in the scorers' list is marked "(OG)". The original marks it only when
        /// it is the scorer's last goal.
        const OWN_GOAL_MARK = 1 << 2;
        /// The DOS release shows a second yellow card as long as the Amiga's. The original's
        /// table there has no end, and the bytes behind it end the card sooner.
        const SECOND_YELLOW = 1 << 3;
        /// A contested ball rates each side's own man at it. The original rates one side by the
        /// player at the opponent's place in its record.
        const CONTEST_RATINGS = 1 << 4;
        /// The computer's header or tackle leaves the first player's fire button alone. The
        /// original spends his hold.
        const FIRE_HOLD = 1 << 5;
        /// The four preset formations whose players cross over (4-4-2, 4-3-3, 3-4-3 and the
        /// sweeper) keep their sides.
        const FORMATIONS = 1 << 6;
        /// A trophy in the career's second competition counts unless that competition is a
        /// tour. The original tests the first competition for being one.
        const TOUR_TROPHIES = 1 << 7;
        /// The world's corrections of its leagues are played (its `rules/corrections.json`).
        const LEAGUES = 1 << 8;
        /// A goalkeeper's skill for a match is 7 at most in every match. The original caps it
        /// only with a player and his coach against him or on his side against the computer:
        /// elsewhere the best goalkeepers' reaches 8 or 9, of which the skill tables' lookup
        /// keeps three bits, and they play as the worst, at 0 or 1.
        const KEEPER_SKILL = 1 << 9;
        /// A tie decided counts for a contest of groups, or for another confederation's cup's
        /// main round, when it is played in it. The original counts any tie while that contest
        /// is the last tournament played: two of its clubs meeting in a domestic cup after its
        /// final changed its champion, and the career club losing a domestic cup's tie was out
        /// of its continental cup.
        const CONTEST_TIES = 1 << 10;
        /// The first tie of a play-off's round is won by the club that wins it. The original
        /// fills the places of a round's bracket past its ties and byes with the first tie's
        /// first club against itself, then takes that club for the tie's winner, as it is among
        /// the round's: it went through whatever the result, and won each game of a best of
        /// three it was first in.
        const PLAY_OFF_WINNERS = 1 << 11;
        /// A league of fewer than nine clubs sends its own to the European cups. The original
        /// leaves the rest of the season's end's nine places to the clubs of the country before
        /// it, which the qualifying rounds take for its own: a foreign club ranked among them,
        /// and each club drawn by it. The career's own country comes first, after the last one
        /// of the season before: none after a load, and the cups' draws were others.
        const SHORT_LEAGUES = 1 << 12;
    }
}

impl BugFixes {
    /// The fixes upstream's test rigs and its autopilot play with: they turn every tweak off
    /// (upstream src/tweaks.c `Tweaks_On`), which leaves the fire button's fix
    /// (`_gOriginalFireHoldLockout`, off) and the formations shipped with the game. What our
    /// port is compared with upstream under.
    pub const UPSTREAM_RIGS: Self = Self::FIRE_HOLD.union(Self::FORMATIONS);
}

impl Default for BugFixes {
    /// Every bug fixed.
    fn default() -> Self {
        Self::all()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bug_is_fixed_by_default() {
        assert_eq!(BugFixes::default(), BugFixes::all());
        for (name, fix) in BugFixes::all().iter_names() {
            assert!(BugFixes::default().contains(fix), "{name}");
        }
    }

    #[test]
    fn each_bug_has_a_switch_of_its_own() {
        for (name, fix) in BugFixes::all().iter_names() {
            assert_eq!(fix.bits().count_ones(), 1, "{name}");
            let others = BugFixes::all().difference(fix);
            assert!(!others.contains(fix), "{name}");
            assert_eq!(others.union(fix), BugFixes::all(), "{name}");
        }
    }

    #[test]
    fn upstream_s_rigs_fix_the_fire_button_and_the_formations_only() {
        let fixed: Vec<&str> = BugFixes::UPSTREAM_RIGS
            .iter_names()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(fixed, ["FIRE_HOLD", "FORMATIONS"]);
    }
}
