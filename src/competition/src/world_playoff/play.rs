//! The career club's contest played as the game's cup (upstream src/world_playoff.c
//! `WorldPlayoff_LevelWinner`, `WorldPlayoff_TieDecided`, `WorldPlayoff_RoundStringIndex`,
//! `WorldPlayoff_ArrangeNextRound`, `WorldPlayoff_RoundName`, `WorldPlayoff_RoundSize`,
//! `first_round`, `lay_out`, `c_next_round`, `k_lay_out`, the calendar's entries' `retire_entries`
//! and `relabel_entries` as what they change; the Mod's dplay.c `dp_perm_c`, gplay.c
//! `gp_perm_c`): the engine plays the cup, the contest says who wins a level tie, follows its
//! decided ties and lays each next round's grid out (its real ties, the byes, the fillers).

use crate::codes::TWO_LEGS;
use crate::round_rules::RoundWords;
use openswos_common::BugFixes;
use openswos_world_rules_resource::PlayoffContests;

use super::StageKnockout;
use super::knockout::{SERIES, game_rule, games, header};
use super::spec::{first_tie, round_ties, rounds};
use super::state::{
    ContestKind, ENTRANTS, Entrant, NO_ENTRANT, PlayoffState, RoundTie, StageTitles,
};
use crate::cup::{TieSide, round_name};
use crate::league_playoffs::PlayoffRules;
use crate::rules_library::codes::SERIES_WINS;
use crate::rules_library::{RulesError, SEED_MULTIPLIER, below, spec_at};
use crate::running::RunningCompetition;

/// A team not among the entrants (`prio_of`'s 0xFF): an entrant of that priority neither.
const NOT_ENTRANT: u8 = 0xFF;

/// A lower tier's entrant out of the play-off, waiting no more (`prio` 0xFE).
const OUT: u8 = 0xFE;

/// The level tie's rules that let the better placed through (`LV_BETTER`, `LV_ET_BETTER`, the
/// play-out's): a round's level byte.
const BETTER_THROUGH: [u8; 3] = [0, 2, 5];

/// The level byte of a play-off of no spec (`level` 1: none through).
const NO_SPEC_LEVEL: u8 = 1;

/// A game round's name past the pack's (`nm[g]`, 12 of them).
pub(super) const ROUND_NAMES: usize = 12;

/// A series' wins of the better placed (low nibble) and the worse (high): one each.
const BETTER_WIN: u8 = 0x01;
/// See [`BETTER_WIN`].
const WORSE_WIN: u8 = 0x10;

/// A series' wins' nibble.
const NIBBLE: u8 = 0x0F;

/// A nibble's bits.
const NIBBLE_BITS: u32 = 4;

/// The engine's grid's ties at most (`teamGridPairings[64]`, the halving bracket's widest).
const GRID_TIES: i32 = 32;

/// The byes a round lays out at most (`wait[16]`).
const BYES: usize = 16;

/// The lower tier's play-off: its group rounds' first entrants (the 5ths to 10ths of its three
/// groups), then the 4ths, the 3rds, the cup place, the 2nds.
const LOWER_FIRST_TIES: u8 = 9;
/// See [`LOWER_FIRST_TIES`].
const LOWER_WAITING: u8 = 18;
/// See [`LOWER_FIRST_TIES`].
const LOWER_THIRDS: [u8; 3] = [21, 22, 23];
/// See [`LOWER_FIRST_TIES`].
const LOWER_SECONDS: [u8; 3] = [25, 26, 27];
/// See [`LOWER_FIRST_TIES`]: the entrants from the 2nds on (`i < 25`: the 3rds and the cup
/// place drawn by the national rounds).
const LOWER_SECONDS_FIRST: u8 = 25;

/// The lower tier's rounds: its group rounds' second, the national rounds', the Final Four (the
/// final after them; `DP_PR`).
const LOWER_GROUP_SECOND: i32 = 1;
/// See [`LOWER_GROUP_SECOND`].
const LOWER_NATIONAL_FIRST: i32 = 2;
/// See [`LOWER_GROUP_SECOND`].
const LOWER_NATIONAL_SECOND: i32 = 3;
/// See [`LOWER_GROUP_SECOND`].
const LOWER_FINAL_FOUR: i32 = 4;

/// The lower tier's groups.
const LOWER_GROUPS: u8 = 3;

/// A group round's clubs in the second (its three winners and its 4th).
const GROUP_ROUND_CLUBS: usize = 4;

/// The national rounds' winners drawn: the first's, the second's.
const NATIONAL_FIRST_WINNERS: usize = 6;
/// See [`NATIONAL_FIRST_WINNERS`].
const NATIONAL_SECOND_WINNERS: usize = 5;

/// The lot's multiplier of a team word (`sbetter`).
const LOT: u16 = 37;

/// The upper tier's play-off: its first round's winners (entrants 0 or 1 W(5v8), 2 or 3 W(6v7)),
/// the 3rd and the 4th.
const UPPER_FIVE_EIGHT_LAST: u8 = 1;
/// See [`UPPER_FIVE_EIGHT_LAST`].
const UPPER_SIX_SEVEN_LAST: u8 = 3;
/// See [`UPPER_FIVE_EIGHT_LAST`].
const UPPER_THIRD: u8 = 4;
/// See [`UPPER_FIVE_EIGHT_LAST`].
const UPPER_FOURTH: u8 = 6;
/// See [`UPPER_FIVE_EIGHT_LAST`]: the first round's winners gathered.
const UPPER_WINNERS: usize = 4;
/// The upper tier's play-off's final's round, its rules there.
const UPPER_FINAL: usize = 2;

/// The upper tier's play-off's first round's real ties (the 3rd's and 4th's byes not played).
const UPPER_FIRST_TIES: i16 = 2;

/// What the contest's play reads besides its state: the world's contests' competition ids and
/// the upper tier's first round's name, the contest's play-off (its bytes `k_spec`, its game
/// rounds' names `k_round_names`, the play-off its end builds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayOff<'a> {
    /// A knockout's competition id (`COMPID_worldPlayoff`).
    pub knockout_id: u8,
    /// A contest of groups' (`COMPID_worldGroups`).
    pub groups_id: u8,
    /// The upper tier's play-off's first round's name (`s_prelim`).
    pub preliminary: &'a str,
    /// The contest's play-off's bytes, none for none.
    pub spec: Option<&'a [u8]>,
    /// Its game rounds' names (indices among the cup rounds' names, none the game's), none for
    /// none.
    pub round_names: Option<&'a [Option<u8>]>,
    /// The play-off its end builds, none for none.
    pub then: Option<u8>,
}

impl<'a> PlayOff<'a> {
    /// The play-off of `state`'s contest in `rules` (its country's league's: none for none),
    /// the world's `contests`.
    ///
    /// # Errors
    ///
    /// [`RulesError`] where the library reads the spec past its memory.
    pub fn of(
        contests: &'a PlayoffContests,
        rules: Option<&'a PlayoffRules>,
        state: &PlayoffState,
    ) -> Result<Self, RulesError> {
        let spec = match rules {
            Some(rules) => spec_at(rules.league(), i32::from(state.play_off))?,
            None => None,
        };
        let texts = rules.and_then(|rules| rules.data().play_offs.get(usize::from(state.play_off)));
        Ok(Self {
            knockout_id: contests.knockout_id,
            groups_id: contests.groups_id,
            preliminary: &contests.preliminary_round,
            spec,
            round_names: texts.map(|texts| texts.rounds.as_slice()),
            then: texts.and_then(|texts| texts.then),
        })
    }
}

/// What a decided stage title writes (`k_done`): the career club (its result), the stage
/// titles, the stage knockout kept (its `then_build` due).
#[derive(Debug)]
pub struct TitleDecided<'a> {
    /// The career club's team word.
    pub club: u16,
    /// The stage titles.
    pub titles: &'a mut StageTitles,
    /// The stage knockout kept, none for none (`s_pendStage.n` 0).
    pub pending: Option<&'a mut StageKnockout>,
}

/// A calendar entry's round renamed (`relabel_entries`): its name's index among the cup rounds'
/// names, its round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EntryLabel {
    /// The name's index (`cupRoundStringIdx`).
    pub name: u8,
    /// The round (`roundIdx`).
    pub round: u8,
}

/// What the next round's arrangement changes of the contest's calendar entries after the one
/// under way (of the competition's slot, not yet played): all but the first `retire` of them
/// retired (`retire_entries`), then they renamed in turn by `labels` (`relabel_entries`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntriesChanged {
    /// The competition's slot (`compSlot`'s low byte).
    pub slot: u8,
    /// The entries kept before the rest are retired, none for none retired.
    pub retire: Option<usize>,
    /// The entries' new rounds, in turn.
    pub labels: Vec<EntryLabel>,
}

/// The winner of `tie` of the round just played, the engine's winners gathered first in
/// `competition`'s grid: the one of its clubs among them. The engine gathers an unplayed place's
/// club too, the first tie's first where the round has no byes ([`write_grid`]): `fixes` without
/// [`PLAY_OFF_WINNERS`](BugFixes::PLAY_OFF_WINNERS), that club wins its tie whatever the result.
///
/// [`write_grid`]: PlayoffState::write_grid
fn gathered_winner(competition: &RunningCompetition, tie: RoundTie, fixes: BugFixes) -> u8 {
    let played = usize::try_from(competition.match_pairs_per_round()).unwrap_or(0);
    let gathered = |club: u8| (0..played).any(|place| competition.grid_pairing(place) == club);
    let RoundTie { first, second, .. } = tie;
    let first_won = if fixes.contains(BugFixes::PLAY_OFF_WINNERS) {
        !gathered(second)
    } else {
        gathered(first)
    };
    if first_won { first } else { second }
}

impl PlayoffState {
    /// The entrant at `index`, an empty one past them.
    fn entrant_or_default(&self, index: u8) -> Entrant {
        self.entrant(index).copied().unwrap_or_default()
    }

    /// `team`'s priority among the entrants (`prio_of`), [`NOT_ENTRANT`] for none.
    fn priority_or_none(&self, team: u16) -> u8 {
        self.priority_of(team).unwrap_or(NOT_ENTRANT)
    }

    /// Whether the competition under way is the contest's (`ours`): a contest and the
    /// knockout's id.
    #[must_use]
    pub fn ours(&self, competition: &RunningCompetition, play_off: &PlayOff<'_>) -> bool {
        self.kind.is_some() && competition.comp_id() == play_off.knockout_id
    }

    /// Whether `team1` v `team2` is a tie of the contest (`our_tie`): ours and both entrants (the
    /// id alone not enough: a later cup's state can keep it).
    fn our_tie(
        &self,
        competition: &RunningCompetition,
        play_off: &PlayOff<'_>,
        (team1, team2): (u16, u16),
    ) -> bool {
        self.ours(competition, play_off)
            && self.priority_or_none(team1) != NOT_ENTRANT
            && self.priority_or_none(team2) != NOT_ENTRANT
    }

    /// The game round under way (`k_cur`): the contest's first, the rounds played, the ones
    /// skipped.
    fn current_game(&self, competition: &RunningCompetition) -> i32 {
        i32::from(self.first_game)
            + i32::from(competition.current_round_index())
            + i32::from(self.skipped)
    }

    /// The side that wins the level tie `team1` v `team2` with no penalties
    /// (`WorldPlayoff_LevelWinner`): of a tie of the contest, the better placed (the lower
    /// priority, the first on a level one) where the round's level rule lets it through (a
    /// spec's round's level byte; the fixed tiers' and the groups' contests without extra time
    /// and penalties); none otherwise.
    #[must_use]
    pub fn level_winner(
        &self,
        competition: &RunningCompetition,
        play_off: &PlayOff<'_>,
        (team1, team2): (u16, u16),
    ) -> Option<TieSide> {
        if !self.our_tie(competition, play_off, (team1, team2)) {
            return None;
        }
        if self.kind == Some(ContestKind::Spec) {
            let game = self.current_game(competition);
            let level = play_off
                .spec
                .and_then(|spec| {
                    let games = games(spec)?;
                    let game = games.get(usize::try_from(game).ok()?)?;
                    let [_, _, _, level, _, _] = header(spec, i32::from(game.round))?;
                    Some(level)
                })
                .unwrap_or(NO_SPEC_LEVEL);
            if !BETTER_THROUGH.contains(&level) {
                return None;
            }
        } else if self.penalties != 0 {
            return None;
        }
        // Faithful to the original: the play-out's level tie to the better placed (the 16th
        // stays: dplay.c `dp_draw`).
        Some(
            if self.priority_or_none(team1) <= self.priority_or_none(team2) {
                TieSide::First
            } else {
                TieSide::Second
            },
        )
    }

    /// The tie `team1` v `team2` decided, the second the winner or not
    /// (`WorldPlayoff_TieDecided`): a contest of groups', its last decisive match the final
    /// (the slot's competition or the tournament's copy `copy_id` the groups' id: its winner's
    /// and loser's entrants the contest's result); else, of the contest's last round under way,
    /// a part's last round's tie (the next part due when every one is decided) or the contest's
    /// winner (a spec's final tie decided, its stage title with it: `title`).
    pub fn tie_decided(
        &mut self,
        (competition, copy_id): (&RunningCompetition, u8),
        play_off: &PlayOff<'_>,
        title: &mut TitleDecided<'_>,
        (team1, team2, second_won): (u16, u16, bool),
    ) {
        let (winner, loser) = if second_won {
            (team2, team1)
        } else {
            (team1, team2)
        };
        if self.kind == Some(ContestKind::Groups) {
            if copy_id != play_off.groups_id && competition.comp_id() != play_off.groups_id {
                return;
            }
            if self.priority_or_none(team1) == NOT_ENTRANT
                || self.priority_or_none(team2) == NOT_ENTRANT
            {
                return;
            }
            for index in 0..self.count {
                let team = self.entrant_or_default(index).team;
                if team == winner {
                    self.results[0].winner = index;
                }
                if team == loser {
                    self.results[0].loser = index;
                }
            }
            return;
        }
        if !self.our_tie(competition, play_off, (team1, team2))
            || i32::from(competition.current_round_index()) + 1
                != i32::from(competition.num_rounds())
        {
            return;
        }
        if self.kind == Some(ContestKind::Spec) && self.part_end != 0 {
            let mut open = 0;
            for at in 0..usize::from(self.ties).min(self.round.len()) {
                let tie = self.round[at];
                let (a, b) = (self.team_of(tie.first), self.team_of(tie.second));
                if (a == team1 && b == team2) || (a == team2 && b == team1) {
                    let won = if b == winner { tie.second } else { tie.first };
                    let lost = if won == tie.first {
                        tie.second
                    } else {
                        tie.first
                    };
                    self.set_result(tie.tie, won, lost);
                }
                if self.result_winner(tie.tie) == NO_ENTRANT {
                    open += 1;
                }
            }
            if open == 0 {
                self.more = 1;
            }
            return;
        }
        self.winner = winner;
        if self.kind == Some(ContestKind::Spec) && self.ties != 0 {
            let tie = self.round[0];
            let won = if self.team_of(tie.second) == winner {
                tie.second
            } else {
                tie.first
            };
            let lost = if won == tie.first {
                tie.second
            } else {
                tie.first
            };
            self.set_result(tie.tie, won, lost);
            self.title_done(play_off, title);
        }
    }

    /// Tie `tie`'s result (`tw`, `tl`): its winner and loser.
    fn set_result(&mut self, tie: u8, winner: u8, loser: u8) {
        if let Some(result) = self.results.get_mut(usize::from(tie)) {
            result.winner = winner;
            result.loser = loser;
        }
    }

    /// Tie `tie`'s winner, [`NO_ENTRANT`] past the ties.
    fn result_winner(&self, tie: u8) -> u8 {
        self.results
            .get(usize::from(tie))
            .map_or(NO_ENTRANT, |result| result.winner)
    }

    /// The decided contest's stage title (`k_done`), of a play-off of bytes.
    fn title_done(&self, play_off: &PlayOff<'_>, title: &mut TitleDecided<'_>) {
        if let Some(spec) = play_off.spec {
            self.stage_done(
                spec,
                title.club,
                title.titles,
                play_off.then,
                title.pending.as_deref_mut(),
            );
        }
    }

    /// The name's index among the cup rounds' names of contest `comp_id`'s round `round`
    /// (`WorldPlayoff_RoundStringIndex`): a spec's contest's game round's own (its first, the
    /// round, the ones skipped), none for the game's or another contest.
    #[must_use]
    pub fn round_name_index(&self, play_off: &PlayOff<'_>, comp_id: u8, round: u16) -> Option<u8> {
        if comp_id != play_off.knockout_id || self.kind != Some(ContestKind::Spec) {
            return None;
        }
        let game = usize::from(self.first_game) + usize::from(round) + usize::from(self.skipped);
        if game >= ROUND_NAMES {
            return None;
        }
        play_off
            .round_names
            .and_then(|names| names.get(game).copied().flatten())
    }

    /// The name of the contest's round `round` of `rounds` where the engine's would mislead
    /// (`WorldPlayoff_RoundName`): a single round none (empty, not FINAL), the upper tier's
    /// play-off's first its preliminary; none for the engine's, another competition, or
    /// another count of rounds.
    #[must_use]
    pub fn round_name<'a>(
        &self,
        competition: &RunningCompetition,
        play_off: &PlayOff<'a>,
        (round, rounds): (u16, u16),
    ) -> Option<&'a str> {
        if !self.ours(competition, play_off) || rounds != competition.num_rounds().cast_unsigned() {
            return None;
        }
        if rounds == 1 {
            return Some("");
        }
        (self.kind == Some(ContestKind::UpperPlayOff) && round == 0).then_some(play_off.preliminary)
    }

    /// The round's size (`WorldPlayoff_RoundSize`): a spec's contest's places those laid out
    /// (`pairs`, `s_pairs`), its and the lower tier's matches the round's real ties.
    pub fn round_size(
        &self,
        competition: &mut RunningCompetition,
        play_off: &PlayOff<'_>,
        pairs: i32,
    ) {
        if !self.ours(competition, play_off) {
            return;
        }
        if self.kind == Some(ContestKind::Spec) {
            // Faithful to the original: the places kept as a word.
            competition.set_match_pairs_per_round(i16::from_le_bytes(
                pairs.to_le_bytes()[..2].try_into().expect("two bytes"),
            ));
        }
        if matches!(
            self.kind,
            Some(ContestKind::LowerPlayOff | ContestKind::Spec)
        ) {
            competition.set_total_matches_in_round(i16::from(self.ties));
        }
    }

    /// The contest's first round, just made from its record (`first_round`): a spec's laid out
    /// (its first game round's, `pairs` its places), the upper tier's play-off's real ties
    /// (the 3rd's and the 4th's byes not played), the lower tier's group rounds' first (the
    /// 5th v the 10th, the 6th v the 9th, the 7th v the 8th of each group, everyone else
    /// waiting).
    pub fn first_round(
        &mut self,
        competition: &mut RunningCompetition,
        play_off: &PlayOff<'_>,
        pairs: &mut i32,
    ) {
        match self.kind {
            Some(ContestKind::Spec) => {
                if let Some(spec) = play_off.spec
                    && let Some(games) = games(spec)
                    && let Some(game) = games.get(usize::from(self.first_game))
                {
                    self.lay_out_game(competition, spec, 0, game.round, pairs);
                }
                competition.set_match_pairs_per_round(i16::from_le_bytes(
                    pairs.to_le_bytes()[..2].try_into().expect("two bytes"),
                ));
                competition.set_total_matches_in_round(i16::from(self.ties));
            }
            Some(ContestKind::UpperPlayOff) => {
                competition.set_total_matches_in_round(UPPER_FIRST_TIES);
            }
            Some(ContestKind::LowerPlayOff) => {
                self.ties = LOWER_FIRST_TIES;
                for tie in 0..LOWER_FIRST_TIES {
                    let slot = &mut self.round[usize::from(tie)];
                    slot.first = 2 * tie;
                    slot.second = 2 * tie + 1;
                }
                let pairs = i32::from(competition.match_pairs_per_round());
                self.lay_out_lower(competition, pairs);
                competition.set_total_matches_in_round(i16::from(LOWER_FIRST_TIES));
            }
            Some(
                ContestKind::UpperPlayOut
                | ContestKind::GroupTie
                | ContestKind::Placement
                | ContestKind::Groups,
            )
            | None => {}
        }
    }

    /// The engine's round `round`'s grid of spec round `spec_round` (`k_lay_out`): its places
    /// the halving bracket of the rounds left, wider where the round needs (`pairs`); its real
    /// ties, the byes (none in a part's last round: the next part lays its own out), fillers.
    fn lay_out_game(
        &self,
        competition: &mut RunningCompetition,
        spec: &[u8],
        round: i32,
        spec_round: u8,
        pairs: &mut i32,
    ) {
        let left = i32::from(competition.num_rounds()) - round - 1;
        let all = games(spec).map_or(0, |games| u8::try_from(games.len()).expect("12"));
        let last = i32::from(self.first_game) + round + i32::from(self.skipped) + 1
            >= i32::from(self.part_end_of(all));
        let byes = if last {
            Vec::new()
        } else {
            self.waiting(spec, i32::from(spec_round))
                .unwrap_or_default()
        };
        let needed = i32::from(self.ties) + i32::try_from(byes.len()).expect("16 byes");
        let places = grid_places(left, needed);
        *pairs = places;
        self.write_grid(competition, places, &byes);
    }

    /// The grid of `places` ties: the real ties (the home club first), a bye (a tie with
    /// itself) for each of `byes`, then fillers (the first bye again, else the first tie's
    /// first).
    fn write_grid(&self, competition: &mut RunningCompetition, places: i32, byes: &[u8]) {
        let places = usize::try_from(places).unwrap_or(0);
        let real = usize::from(self.ties).min(self.round.len());
        let filler = byes.first().copied().unwrap_or(self.round[0].first);
        let ties = self.round[..real]
            .iter()
            .map(|tie| (tie.first, tie.second))
            .chain(byes.iter().map(|&bye| (bye, bye)))
            .chain(std::iter::repeat((filler, filler)));
        for (at, (first, second)) in ties.take(places).enumerate() {
            competition.set_grid_pairing(2 * at, first);
            competition.set_grid_pairing(2 * at + 1, second);
        }
    }

    /// The lower tier's round's grid of `pairs` places (`lay_out`): its real ties, a bye for
    /// each entrant from the 4ths on not playing and not out, fillers.
    fn lay_out_lower(&self, competition: &mut RunningCompetition, pairs: i32) {
        let real = &self.round[..usize::from(self.ties).min(self.round.len())];
        let byes: Vec<u8> = (LOWER_WAITING..self.count)
            .filter(|&entrant| {
                !real
                    .iter()
                    .any(|tie| tie.first == entrant || tie.second == entrant)
                    && self.entrant_or_default(entrant).priority != OUT
            })
            .take(BYES)
            .collect();
        self.write_grid(competition, pairs, &byes);
    }

    /// Whether entrant `a` is better placed than `b` in the lower tier (`sbetter`): its place,
    /// points, wins, goals scored, then the lot of its team word.
    fn placed_better(&self, a: u8, b: u8) -> bool {
        let (x, y) = (self.entrant_or_default(a), self.entrant_or_default(b));
        if x.place != y.place {
            return x.place < y.place;
        }
        if x.points != y.points {
            return x.points > y.points;
        }
        if x.won != y.won {
            return x.won > y.won;
        }
        if x.scored != y.scored {
            return x.scored > y.scored;
        }
        let lot = |team: u16| team.wrapping_mul(LOT).to_le_bytes()[0];
        lot(x.team) < lot(y.team)
    }

    /// `clubs` sorted best placed first (`ssort`: an insertion sort).
    fn sort_placed(&self, clubs: &mut [u8]) {
        for at in 1..clubs.len() {
            let club = clubs[at];
            let mut to = at;
            while to > 0 && self.placed_better(club, clubs[to - 1]) {
                clubs[to] = clubs[to - 1];
                to -= 1;
            }
            clubs[to] = club;
        }
    }

    /// The lower tier's next round `round` (`c_next_round`, the Mod's `dp_perm_c`: 1 the group
    /// rounds' second ... 5 the final) from the last one's `winners` in tie order, laid out in
    /// `pairs` places: the group rounds' second, each group's three winners and its 4th best v
    /// worst; the national rounds, the seeds (the 3rds and the cup place, then the 2nds; the
    /// best winner with them) v the others drawn, the return at the seed's (level: the seed);
    /// the Final Four drawn; the final. Who no longer waits has played.
    fn next_lower_round(
        &mut self,
        competition: &mut RunningCompetition,
        round: i32,
        winners: &[u8],
        pairs: i32,
    ) {
        let mut rng = (0..self.count).fold(round.cast_unsigned(), |seed, entrant| {
            seed.wrapping_mul(SEED_MULTIPLIER)
                .wrapping_add(u32::from(self.entrant_or_default(entrant).team))
        });
        let mut shuffle = |clubs: &mut [u8]| {
            for at in (1..clubs.len()).rev() {
                let left = u32::try_from(at + 1).expect("a few");
                let with = usize::try_from(below(&mut rng, left)).expect("a few");
                clubs.swap(at, with);
            }
        };
        let winner = |at: usize| winners.get(at).copied().unwrap_or(0);
        let mut ties: Vec<(u8, u8)> = Vec::new();
        if round == LOWER_GROUP_SECOND {
            for group in 0..LOWER_GROUPS {
                let at = usize::from(group) * 3;
                let mut clubs = [
                    winner(at),
                    winner(at + 1),
                    winner(at + 2),
                    LOWER_WAITING + group,
                ];
                self.sort_placed(&mut clubs);
                ties.push((clubs[0], clubs[GROUP_ROUND_CLUBS - 1]));
                ties.push((clubs[1], clubs[2]));
            }
        } else if round == LOWER_NATIONAL_FIRST || round == LOWER_NATIONAL_SECOND {
            let drawn = if round == LOWER_NATIONAL_FIRST {
                NATIONAL_FIRST_WINNERS
            } else {
                NATIONAL_SECOND_WINNERS
            };
            let gathered: Vec<u8> = (0..drawn).map(winner).collect();
            let mut best = 0;
            for at in 1..drawn {
                if self.placed_better(gathered[at], gathered[best]) {
                    best = at;
                }
            }
            let mut seeds: Vec<u8> = if round == LOWER_NATIONAL_FIRST {
                let mut seeds = LOWER_THIRDS.to_vec();
                seeds.push(self.cup);
                seeds
            } else {
                LOWER_SECONDS.to_vec()
            };
            seeds.push(gathered[best]);
            let mut others: Vec<u8> = gathered
                .iter()
                .enumerate()
                .filter(|&(at, _)| at != best)
                .map(|(_, &club)| club)
                .collect();
            shuffle(&mut others[..seeds.len().min(drawn - 1)]);
            for (&seed, &other) in seeds.iter().zip(&others) {
                self.set_priority(seed, 0);
                self.set_priority(other, 1);
                ties.push((other, seed));
            }
        } else if round == LOWER_FINAL_FOUR {
            let mut clubs = [winner(0), winner(1), winner(2), winner(3)];
            shuffle(&mut clubs);
            ties.push((clubs[0], clubs[1]));
            ties.push((clubs[2], clubs[3]));
        } else {
            ties.push((winner(0), winner(1)));
        }
        for (slot, &(first, second)) in self.round.iter_mut().zip(&ties) {
            slot.first = first;
            slot.second = second;
        }
        self.ties = u8::try_from(ties.len()).expect("six ties");
        for entrant in LOWER_WAITING..self.count {
            let playing = ties
                .iter()
                .any(|&(first, second)| first == entrant || second == entrant);
            if !playing
                && ((round >= LOWER_NATIONAL_FIRST && entrant < LOWER_SECONDS_FIRST)
                    || round >= LOWER_NATIONAL_SECOND)
            {
                self.set_priority(entrant, OUT);
            }
        }
        self.lay_out_lower(competition, pairs);
    }

    /// Entrant `index`'s priority set, none past the entrants.
    fn set_priority(&mut self, index: u8, priority: u8) {
        if let Some(entrant) = self.entrants.get_mut(usize::from(index)) {
            entrant.priority = priority;
        }
    }

    /// The next round arranged, the engine's winners gathered first in the grid
    /// (`WorldPlayoff_ArrangeNextRound`): a spec's contest's game round's real ties decided (a
    /// series' by its second win), then the next game round with a match built and laid out
    /// (`pairs` its places), its rules into the round's; game rounds with no match skipped, the
    /// contest shorter (its entries changed); none left, the contest decided without its final
    /// (its title with it: `title`). The lower tier's next round drawn; the placement play-off's
    /// final at the better placed's (the return of two); the upper tier's semi-finals from its
    /// first round's winners, its final at the worse placed's first, level on points with extra
    /// time and penalties. What the contest's calendar entries change.
    pub fn arrange_next_round(
        &mut self,
        competition: &mut RunningCompetition,
        play_off: &PlayOff<'_>,
        title: &mut TitleDecided<'_>,
        pairs: &mut i32,
        fixes: BugFixes,
    ) -> EntriesChanged {
        if !self.ours(competition, play_off) {
            return EntriesChanged::default();
        }
        match self.kind {
            Some(ContestKind::Spec) => {
                self.arrange_spec(competition, play_off, title, (pairs, fixes))
            }
            Some(ContestKind::LowerPlayOff) => {
                let played = competition.match_pairs_per_round();
                let winners: Vec<u8> = self.round[..usize::from(self.ties).min(self.round.len())]
                    .iter()
                    .map(|&tie| gathered_winner(competition, tie, fixes))
                    .collect();
                let next = i32::from(competition.current_round_index()) + 1;
                if next < i32::from(competition.num_rounds()) {
                    self.next_lower_round(competition, next, &winners, i32::from(played >> 1));
                }
                EntriesChanged::default()
            }
            Some(ContestKind::Placement) => {
                let (a, b) = (competition.grid_pairing(0), competition.grid_pairing(1));
                let (better, worse) =
                    if self.entrant_or_default(a).priority < self.entrant_or_default(b).priority {
                        (a, b)
                    } else {
                        (b, a)
                    };
                let two_legs = RoundWords::from(self.final_rules).legs == u16::from(TWO_LEGS);
                let (home, away) = if two_legs {
                    (worse, better)
                } else {
                    (better, worse)
                };
                competition.set_grid_pairing(0, home);
                competition.set_grid_pairing(1, away);
                EntriesChanged::default()
            }
            Some(ContestKind::UpperPlayOff) => {
                self.arrange_upper(competition);
                EntriesChanged::default()
            }
            Some(ContestKind::UpperPlayOut | ContestKind::GroupTie | ContestKind::Groups)
            | None => EntriesChanged::default(),
        }
    }

    /// The upper tier's play-off's next round (`WorldPlayoff_ArrangeNextRound`'s).
    fn arrange_upper(&mut self, competition: &mut RunningCompetition) {
        match competition.current_round_index() {
            0 => {
                let (mut five_eight, mut six_seven) = (None, None);
                for at in 0..UPPER_WINNERS {
                    let club = competition.grid_pairing(at);
                    if club <= UPPER_FIVE_EIGHT_LAST {
                        five_eight = Some(club);
                    } else if club <= UPPER_SIX_SEVEN_LAST {
                        six_seven = Some(club);
                    }
                }
                let (Some(five_eight), Some(six_seven)) = (five_eight, six_seven) else {
                    return;
                };
                for (at, club) in [six_seven, UPPER_THIRD, five_eight, UPPER_FOURTH]
                    .into_iter()
                    .enumerate()
                {
                    competition.set_grid_pairing(at, club);
                }
            }
            1 => {
                let (a, b) = (competition.grid_pairing(0), competition.grid_pairing(1));
                let (x, y) = (self.entrant_or_default(a), self.entrant_or_default(b));
                let (home, away) = if x.priority < y.priority {
                    (b, a)
                } else {
                    (a, b)
                };
                competition.set_grid_pairing(0, home);
                competition.set_grid_pairing(1, away);
                self.penalties = u8::from(x.points == y.points);
                let level = u16::from(self.penalties);
                let rules = RoundWords {
                    legs: u16::from(TWO_LEGS),
                    extra_time: level,
                    penalties: level,
                };
                competition.set_cup_round_rules(UPPER_FINAL, rules);
            }
            _ => {}
        }
    }

    /// A spec's contest's next round (`WorldPlayoff_ArrangeNextRound`'s, the Mod's
    /// `gp_perm_c`).
    fn arrange_spec(
        &mut self,
        competition: &mut RunningCompetition,
        play_off: &PlayOff<'_>,
        title: &mut TitleDecided<'_>,
        (pairs, fixes): (&mut i32, BugFixes),
    ) -> EntriesChanged {
        let Some(spec) = play_off.spec else {
            return EntriesChanged::default();
        };
        let Some(games) = games(spec) else {
            return EntriesChanged::default();
        };
        let all = i32::try_from(games.len()).expect("12 game rounds");
        let current = i32::from(competition.current_round_index());
        let game = self.current_game(competition);
        let game_at = |game: i32| usize::try_from(game).ok().and_then(|at| games.get(at));
        let legs_of = |game: i32| {
            game_at(game)
                .and_then(|game| header(spec, i32::from(game.round)))
                .map_or(0, |header| header[1])
        };
        let series = game < all && legs_of(game) == SERIES;
        for at in 0..usize::from(self.ties).min(self.round.len()) {
            let tie = self.round[at];
            let (a, b) = (tie.first, tie.second);
            let won = gathered_winner(competition, tie, fixes);
            if series {
                let better = if self.better(a, b) { a } else { b };
                let wins = if won == better { BETTER_WIN } else { WORSE_WIN };
                if let Some(result) = self.results.get_mut(usize::from(tie.tie)) {
                    result.series = result.series.wrapping_add(wins);
                    if result.series & NIBBLE < SERIES_WINS
                        && result.series >> NIBBLE_BITS < SERIES_WINS
                    {
                        continue;
                    }
                }
            }
            self.set_result(tie.tie, won, if won == a { b } else { a });
        }
        let end = i32::from(self.part_end_of(u8::try_from(all).expect("12 game rounds")));
        if game + 1 >= end {
            return EntriesChanged::default();
        }
        let mut next = game + 1;
        let build = |state: &mut Self, next: i32| {
            u8::try_from(next)
                .ok()
                .and_then(|next| state.build_game(spec, next, None))
        };
        let mut real = build(self, next);
        while real == Some(0) && next + 1 < end {
            next += 1;
            real = build(self, next);
        }
        let mut changed = EntriesChanged {
            slot: competition.comp_slot(),
            retire: None,
            labels: Vec::new(),
        };
        match real {
            Some(real) if real > 0 => {
                if next > game + 1 {
                    let skipped = next - game - 1;
                    let keep = (next..all)
                        .map(|game| if legs_of(game) == TWO_LEGS { 2 } else { 1 })
                        .sum();
                    competition.set_num_rounds(
                        competition
                            .num_rounds()
                            .wrapping_sub(i16::try_from(skipped).expect("12")),
                    );
                    self.skipped = self
                        .skipped
                        .wrapping_add(u8::try_from(skipped).expect("12"));
                    changed.retire = Some(keep);
                    changed.labels =
                        self.labels(competition, play_off, (next, current + 1), &legs_of, all);
                }
                let Some(round) = game_at(next).map(|game| game.round) else {
                    return changed;
                };
                let Some((_, rule)) = game_rule(spec, round) else {
                    return changed;
                };
                let next = usize::try_from(current + 1).unwrap_or(0);
                competition.set_cup_round_rules(next, rule.into());
                self.lay_out_game(competition, spec, current + 1, round, pairs);
            }
            Some(_) => {
                // No game round left with a match (one club twice: Uruguay's final when the
                // semi-final's winner is the 3rd seed too): the contest decided, finished as the
                // engine finishes a cup after its final.
                let last = rounds(spec)
                    .and_then(|rounds| {
                        let round = i32::from(rounds) - 1;
                        Some(first_tie(spec, round)? + i32::from(round_ties(spec, round)?) - 1)
                    })
                    .and_then(|last| usize::try_from(last).ok())
                    .filter(|&last| last < ENTRANTS);
                let won = last.map_or(NO_ENTRANT, |last| self.results[last].winner);
                if won != NO_ENTRANT {
                    competition.set_grid_pairing(0, won);
                    competition.set_grid_pairing(1, won);
                    competition.set_cup_round_result(0, 0);
                    competition.set_competition_finished(1);
                    competition.set_result_code(
                        u16::from_be_bytes(competition.cup_team(usize::from(won))).cast_signed(),
                    );
                    self.winner = self.entrant_or_default(won).team;
                    self.title_done(play_off, title);
                    changed.retire = Some(0);
                }
            }
            None => {}
        }
        changed
    }

    /// The contest's calendar entries renamed from game round `game` (engine round `round`) on
    /// (`relabel_entries`): each game round's legs' entries its round's name (its own, else the
    /// engine's by the rounds and the base) and number, in turn to the last game round.
    fn labels(
        &self,
        competition: &RunningCompetition,
        play_off: &PlayOff<'_>,
        (game, round): (i32, i32),
        legs_of: &impl Fn(i32) -> u8,
        all: i32,
    ) -> Vec<EntryLabel> {
        let mut labels = Vec::new();
        for (round, game) in (round..).zip(game..all) {
            // Faithful to the original: the round kept as a byte, named as a word.
            let word = u16::from_le_bytes(round.to_le_bytes()[..2].try_into().expect("two"));
            let name = self
                .round_name_index(play_off, play_off.knockout_id, word)
                .unwrap_or_else(|| {
                    round_name(
                        word,
                        competition.num_rounds().cast_unsigned(),
                        competition.sub_round_counter().cast_unsigned(),
                    )
                    .to_le_bytes()[0]
                });
            let label = EntryLabel {
                name,
                round: round.to_le_bytes()[0],
            };
            let legs = if legs_of(game) == TWO_LEGS { 2 } else { 1 };
            labels.extend(std::iter::repeat_n(label, legs));
        }
        labels
    }
}

/// The places of a round's grid with `left` rounds after it and `needed` ties and byes
/// (`k_lay_out`'s `pairs`): the halving bracket's, `1 << left` (1 for no round after it), doubled
/// while short of `needed`, up to the grid's widest ([`GRID_TIES`]).
fn grid_places(left: i32, needed: i32) -> i32 {
    // Upstream's `1 << left` is undefined from 31 rounds left (a corrupt image's): ours saturates
    // there, where a shift into the sign bit would double on to 0, and stay there for ever.
    let mut places = u32::try_from(left).map_or(1, |left| {
        1i32.checked_shl(left)
            .filter(|&places| places > 0)
            .unwrap_or(i32::MAX)
    });
    while places < needed && places < GRID_TIES {
        places <<= 1;
    }
    places
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::knockout::tests::{contest, spec};
    use super::*;
    use crate::world_playoff::{StageTitle, TieResult};

    /// The knockout's competition id, the groups' (World 2026-27's).
    pub(in crate::world_playoff) const KNOCKOUT: u8 = 200;

    /// See [`KNOCKOUT`].
    const GROUPS: u8 = 248;

    /// The contest's slot.
    pub(in crate::world_playoff) const SLOT: u8 = 4;

    /// The upper tier's play-off's first round's name.
    const PRELIMINARY: &str = "PRELIMINARY ROUND";

    /// Entrant `n`'s team word in the tests' contests.
    pub(in crate::world_playoff) fn team(n: u16) -> u16 {
        0x0100 + n
    }

    /// The play-off of `spec` (none for none), its game rounds' names `names`.
    pub(in crate::world_playoff) fn play_off<'a>(
        spec: Option<&'a [u8]>,
        names: Option<&'a [Option<u8>]>,
    ) -> PlayOff<'a> {
        PlayOff {
            knockout_id: KNOCKOUT,
            groups_id: GROUPS,
            preliminary: PRELIMINARY,
            spec,
            round_names: names,
            then: None,
        }
    }

    /// A competition of id `id`, its rounds and the one under way.
    pub(in crate::world_playoff) fn running(
        id: u8,
        rounds: i16,
        current: i16,
    ) -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        competition.set_comp_id(id);
        competition.set_comp_slot(SLOT);
        competition.set_num_rounds(rounds);
        competition.set_current_round_index(current);
        competition
    }

    /// A contest of `count` entrants of `kind`.
    fn of_kind(kind: ContestKind, count: u8) -> PlayoffState {
        let mut state = contest(count);
        state.kind = Some(kind);
        state
    }

    /// The competition's first `places` grid ties.
    pub(in crate::world_playoff) fn grid(
        competition: &RunningCompetition,
        places: usize,
    ) -> Vec<u8> {
        (0..2 * places)
            .map(|at| competition.grid_pairing(at))
            .collect()
    }

    /// The competition's grid starting with `places`.
    pub(in crate::world_playoff) fn gathered(competition: &mut RunningCompetition, places: &[u8]) {
        for (at, &place) in places.iter().enumerate() {
            competition.set_grid_pairing(at, place);
        }
    }

    /// No stage title decided, none kept.
    pub(in crate::world_playoff) fn titles() -> StageTitles {
        StageTitles::default()
    }

    /// A semi-final round (0 v 3, 1 v 2: ties 0 and 1) and a final (tie 2) of single matches
    /// at the better placed's, level `level`.
    pub(in crate::world_playoff) fn semi_finals(level: u8) -> Vec<u8> {
        spec(
            4,
            &[
                (&[0, 3, 1, 2], 1, 1, level, 0, 0),
                (&[0x80, 0x81], 1, 1, level, 0, 0),
            ],
        )
    }

    #[test]
    fn ours_is_a_contest_under_the_knockouts_id() {
        let spec = semi_finals(0);
        let play_off = play_off(Some(&spec), None);
        let mut state = contest(4);
        assert!(state.ours(&running(KNOCKOUT, 2, 0), &play_off));
        assert!(!state.ours(&running(GROUPS, 2, 0), &play_off));
        state.kind = None;
        assert!(!state.ours(&running(KNOCKOUT, 2, 0), &play_off));
    }

    #[test]
    fn a_level_tie_goes_to_the_better_placed_where_its_round_lets_it() {
        for level in 0..=6 {
            let spec = semi_finals(level);
            let play_off = play_off(Some(&spec), None);
            let state = contest(4);
            let competition = running(KNOCKOUT, 2, 0);
            let through = BETTER_THROUGH.contains(&level);
            assert_eq!(
                state.level_winner(&competition, &play_off, (team(0), team(3))),
                through.then_some(TieSide::First),
                "level {level}"
            );
            assert_eq!(
                state.level_winner(&competition, &play_off, (team(2), team(1))),
                through.then_some(TieSide::Second),
                "level {level}"
            );
        }
        let spec = semi_finals(0);
        let play_off = play_off(Some(&spec), None);
        let state = contest(4);
        let competition = running(KNOCKOUT, 2, 0);
        // A stranger's tie, another competition's: none.
        assert_eq!(
            state.level_winner(&competition, &play_off, (team(0), team(9))),
            None
        );
        assert_eq!(
            state.level_winner(&running(GROUPS, 2, 0), &play_off, (team(0), team(3))),
            None
        );
        // Past the game rounds: no spec's level (1, none through).
        assert_eq!(
            state.level_winner(&running(KNOCKOUT, 3, 2), &play_off, (team(0), team(3))),
            None
        );
        // A level priority: the first.
        let mut level = contest(4);
        level.entrants[3].priority = 0;
        assert_eq!(
            level.level_winner(&competition, &play_off, (team(3), team(0))),
            Some(TieSide::First)
        );
    }

    #[test]
    fn a_level_tie_of_the_fixed_tiers_goes_to_the_better_placed_without_penalties() {
        let play_off = play_off(None, None);
        let competition = running(KNOCKOUT, 3, 0);
        let mut state = of_kind(ContestKind::UpperPlayOff, 8);
        assert_eq!(
            state.level_winner(&competition, &play_off, (team(5), team(2))),
            Some(TieSide::Second)
        );
        state.penalties = 1;
        assert_eq!(
            state.level_winner(&competition, &play_off, (team(5), team(2))),
            None
        );
    }

    #[test]
    fn a_group_contests_final_is_its_last_decided_tie_of_its_competition() {
        let play_off = play_off(None, None);
        let mut state = of_kind(ContestKind::Groups, 6);
        let mut held = titles();
        let mut title = TitleDecided {
            club: team(0),
            titles: &mut held,
            pending: None,
        };
        // Another competition and another copy: nothing.
        state.tie_decided(
            (&running(KNOCKOUT, 1, 0), KNOCKOUT),
            &play_off,
            &mut title,
            (team(1), team(4), true),
        );
        assert_eq!(state.results[0].winner, NO_ENTRANT);
        // The copy's id the groups': the winner's and loser's entrants.
        state.tie_decided(
            (&running(KNOCKOUT, 1, 0), GROUPS),
            &play_off,
            &mut title,
            (team(1), team(4), true),
        );
        assert_eq!((state.results[0].winner, state.results[0].loser), (4, 1));
        // The competition's own id; a stranger: nothing.
        state.tie_decided(
            (&running(GROUPS, 1, 0), 0),
            &play_off,
            &mut title,
            (team(2), team(3), false),
        );
        assert_eq!((state.results[0].winner, state.results[0].loser), (2, 3));
        state.tie_decided(
            (&running(GROUPS, 1, 0), 0),
            &play_off,
            &mut title,
            (team(2), team(9), false),
        );
        assert_eq!((state.results[0].winner, state.results[0].loser), (2, 3));
    }

    #[test]
    fn the_last_rounds_tie_decides_the_contest_and_its_stage_title() {
        let spec = semi_finals(0);
        let play_off = play_off(Some(&spec), None);
        let mut state = contest(4);
        state.stage = 1;
        state.season = 7;
        state.ties = 1;
        state.round[0] = RoundTie {
            first: 0,
            second: 2,
            tie: 2,
        };
        let mut held = titles();
        let mut title = TitleDecided {
            club: team(2),
            titles: &mut held,
            pending: None,
        };
        // Not the last round: nothing.
        state.tie_decided(
            (&running(KNOCKOUT, 2, 0), 0),
            &play_off,
            &mut title,
            (team(0), team(2), true),
        );
        assert_eq!(state.winner, 0);
        state.tie_decided(
            (&running(KNOCKOUT, 2, 1), 0),
            &play_off,
            &mut title,
            (team(0), team(2), true),
        );
        assert_eq!(state.winner, team(2));
        assert_eq!(
            state.results[2],
            TieResult {
                winner: 2,
                loser: 0,
                series: 0
            }
        );
        assert_eq!(held[1].done, 1);
        assert_eq!(held[1].season, 7);
        assert_eq!(held[1].teams, [team(2), team(0)]);
        assert_eq!(held[1].club_result, 1, "the career club won it");
        assert_eq!(held[0], StageTitle::default());
    }

    #[test]
    fn a_parts_last_round_wants_the_next_part_once_its_ties_are_decided() {
        let spec = semi_finals(0);
        let play_off = play_off(Some(&spec), None);
        let mut state = contest(4);
        state.part_end = 1;
        state.ties = 2;
        state.round[0] = RoundTie {
            first: 0,
            second: 3,
            tie: 0,
        };
        state.round[1] = RoundTie {
            first: 1,
            second: 2,
            tie: 1,
        };
        let mut held = titles();
        let mut title = TitleDecided {
            club: team(0),
            titles: &mut held,
            pending: None,
        };
        let competition = running(KNOCKOUT, 1, 0);
        state.tie_decided(
            (&competition, 0),
            &play_off,
            &mut title,
            (team(3), team(0), false),
        );
        assert_eq!((state.results[0].winner, state.results[0].loser), (3, 0));
        assert_eq!(state.more, 0, "a tie still open");
        state.tie_decided(
            (&competition, 0),
            &play_off,
            &mut title,
            (team(1), team(2), true),
        );
        assert_eq!((state.results[1].winner, state.results[1].loser), (2, 1));
        assert_eq!(state.more, 1);
        assert_eq!(state.winner, 0, "the contest not decided");
    }

    #[test]
    fn a_game_rounds_name_is_the_packs_own() {
        let spec = semi_finals(0);
        let mut names = [None; ROUND_NAMES];
        names[1] = Some(7);
        names[3] = Some(9);
        let play_off = play_off(Some(&spec), Some(&names));
        let mut state = contest(4);
        assert_eq!(state.round_name_index(&play_off, KNOCKOUT, 0), None);
        assert_eq!(state.round_name_index(&play_off, KNOCKOUT, 1), Some(7));
        assert_eq!(state.round_name_index(&play_off, GROUPS, 1), None);
        state.first_game = 1;
        state.skipped = 1;
        assert_eq!(state.round_name_index(&play_off, KNOCKOUT, 1), Some(9));
        assert_eq!(state.round_name_index(&play_off, KNOCKOUT, 10), None);
        state.kind = Some(ContestKind::UpperPlayOff);
        assert_eq!(state.round_name_index(&play_off, KNOCKOUT, 0), None);
    }

    #[test]
    fn a_rounds_name_is_none_for_a_single_round_and_the_preliminary_for_the_upper_tier() {
        let play_off = play_off(None, None);
        let state = of_kind(ContestKind::UpperPlayOff, 8);
        let competition = running(KNOCKOUT, 3, 0);
        assert_eq!(
            state.round_name(&competition, &play_off, (0, 3)),
            Some(PRELIMINARY)
        );
        assert_eq!(state.round_name(&competition, &play_off, (1, 3)), None);
        assert_eq!(state.round_name(&competition, &play_off, (0, 2)), None);
        let single = running(KNOCKOUT, 1, 0);
        assert_eq!(state.round_name(&single, &play_off, (0, 1)), Some(""));
        let lower = of_kind(ContestKind::LowerPlayOff, 28);
        assert_eq!(lower.round_name(&competition, &play_off, (0, 3)), None);
        assert_eq!(
            state.round_name(&running(GROUPS, 1, 0), &play_off, (0, 1)),
            None
        );
    }

    #[test]
    fn a_rounds_size_is_its_places_and_its_real_ties() {
        let play_off = play_off(None, None);
        let mut state = contest(4);
        state.ties = 3;
        let mut competition = running(KNOCKOUT, 3, 0);
        state.round_size(&mut competition, &play_off, 0x1_0008);
        assert_eq!(competition.match_pairs_per_round(), 8, "kept as a word");
        assert_eq!(competition.total_matches_in_round(), 3);
        state.kind = Some(ContestKind::LowerPlayOff);
        state.ties = 5;
        state.round_size(&mut competition, &play_off, 16);
        assert_eq!(competition.match_pairs_per_round(), 8);
        assert_eq!(competition.total_matches_in_round(), 5);
        state.kind = Some(ContestKind::Placement);
        state.ties = 1;
        state.round_size(&mut competition, &play_off, 16);
        assert_eq!(competition.total_matches_in_round(), 5);
        let mut other = running(GROUPS, 3, 0);
        state.kind = Some(ContestKind::Spec);
        state.round_size(&mut other, &play_off, 16);
        assert_eq!(other.match_pairs_per_round(), 0);
    }

    #[test]
    fn a_contests_first_round_lays_its_ties_out_then_its_byes() {
        // 1 v 2 first, 0 waiting for the winner: one tie and a bye in two places.
        let spec = spec(3, &[(&[1, 2], 1, 1, 0, 0, 0), (&[0, 0x80], 1, 1, 0, 0, 0)]);
        let play_off = play_off(Some(&spec), None);
        let mut state = contest(3);
        assert_eq!(state.build_game(&spec, 0, None), Some(1));
        let mut competition = running(KNOCKOUT, 2, 0);
        let mut pairs = 0;
        state.first_round(&mut competition, &play_off, &mut pairs);
        assert_eq!(pairs, 2);
        assert_eq!(grid(&competition, 2), [1, 2, 0, 0]);
        assert_eq!(competition.match_pairs_per_round(), 2);
        assert_eq!(competition.total_matches_in_round(), 1);
        // Three rounds left: the halving bracket's four places, the bye's filler after.
        let mut competition = running(KNOCKOUT, 3, 0);
        state.first_round(&mut competition, &play_off, &mut pairs);
        assert_eq!(pairs, 4);
        assert_eq!(grid(&competition, 4), [1, 2, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn a_parts_last_round_lays_out_no_byes() {
        let spec = spec(3, &[(&[1, 2], 1, 1, 0, 0, 0), (&[0, 0x80], 1, 1, 0, 0, 0)]);
        let play_off = play_off(Some(&spec), None);
        let mut state = contest(3);
        state.part_end = 1;
        assert_eq!(state.build_game(&spec, 0, None), Some(1));
        let mut competition = running(KNOCKOUT, 2, 0);
        let mut pairs = 0;
        state.first_round(&mut competition, &play_off, &mut pairs);
        assert_eq!(pairs, 2);
        assert_eq!(grid(&competition, 2), [1, 2, 1, 1], "the first tie's first");
    }

    #[test]
    fn the_upper_tiers_first_round_plays_two_ties() {
        let play_off = play_off(None, None);
        let mut state = of_kind(ContestKind::UpperPlayOff, 8);
        let mut competition = running(KNOCKOUT, 3, 0);
        let mut pairs = 0;
        state.first_round(&mut competition, &play_off, &mut pairs);
        assert_eq!(competition.total_matches_in_round(), 2);
        assert_eq!(pairs, 0);
    }

    /// The lower tier's play-off: 28 entrants, entrant `n` placed `n`, the cup place 24.
    fn lower() -> PlayoffState {
        let mut state = of_kind(ContestKind::LowerPlayOff, 28);
        for (place, entrant) in state.entrants.iter_mut().enumerate() {
            entrant.place = u8::try_from(place).expect("32");
        }
        state.cup = 24;
        state
    }

    #[test]
    fn the_lower_tiers_first_round_plays_its_group_rounds_first_and_lays_out_the_rest() {
        let play_off = play_off(None, None);
        let mut state = lower();
        state.entrants[20].priority = OUT;
        let mut competition = running(KNOCKOUT, 6, 0);
        competition.set_match_pairs_per_round(32);
        let mut pairs = 0;
        state.first_round(&mut competition, &play_off, &mut pairs);
        assert_eq!(state.ties, LOWER_FIRST_TIES);
        assert_eq!(competition.total_matches_in_round(), 9);
        let mut expected: Vec<u8> = (0..18).collect();
        for waiting in (18..28).filter(|&entrant| entrant != 20) {
            expected.extend([waiting, waiting]);
        }
        while expected.len() < 64 {
            expected.extend([18, 18]);
        }
        assert_eq!(grid(&competition, 32), expected);
        // Fewer places: the byes cut short.
        competition.set_match_pairs_per_round(10);
        state.first_round(&mut competition, &play_off, &mut pairs);
        assert_eq!(&grid(&competition, 10)[18..], [18, 18]);
    }

    #[test]
    fn the_better_placed_is_placed_then_points_wins_goals_and_the_lot() {
        let mut state = lower();
        state.entrants[1].place = 0;
        state.entrants[0].points = 5;
        state.entrants[1].points = 5;
        state.entrants[1].won = 2;
        assert!(state.placed_better(1, 0));
        state.entrants[0].won = 2;
        state.entrants[0].scored = 9;
        assert!(state.placed_better(0, 1));
        state.entrants[1].scored = 9;
        // The lot: 0x0100 * 37 is 0x00 low, 0x0101 * 37 is 0x25.
        assert!(state.placed_better(0, 1));
        assert!(!state.placed_better(1, 0));
        let mut clubs = [3, 1, 2, 0];
        state.sort_placed(&mut clubs);
        assert_eq!(clubs, [0, 1, 2, 3]);
    }

    #[test]
    fn the_lower_tiers_second_group_round_plays_each_groups_best_v_worst() {
        let play_off = play_off(None, None);
        let mut state = lower();
        state.entrants[18].place = 0;
        let mut competition = running(KNOCKOUT, 6, 0);
        let mut pairs = 0;
        competition.set_match_pairs_per_round(16);
        state.first_round(&mut competition, &play_off, &mut pairs);
        // The winners gathered: the real ties', then the byes' clubs.
        let winners: Vec<u8> = (0..9).map(|tie| 2 * tie + 1).chain(18..25).collect();
        gathered(&mut competition, &winners);
        let changed = state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut TitleDecided {
                club: 0,
                titles: &mut titles(),
                pending: None,
            },
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(changed, EntriesChanged::default());
        assert_eq!(state.ties, 6);
        let ties: Vec<(u8, u8)> = state.round[..6]
            .iter()
            .map(|tie| (tie.first, tie.second))
            .collect();
        assert_eq!(
            ties,
            [(18, 5), (1, 3), (7, 19), (9, 11), (13, 20), (15, 17)]
        );
        assert_eq!(
            grid(&competition, 8),
            [18, 5, 1, 3, 7, 19, 9, 11, 13, 20, 15, 17, 21, 21, 22, 22]
        );
        assert!(
            (18..28).all(|entrant| state.entrants[entrant].priority != OUT),
            "everyone still waits"
        );
    }

    #[test]
    fn the_lower_tiers_national_rounds_draw_the_others_against_the_seeds() {
        let mut state = lower();
        let mut competition = running(KNOCKOUT, 6, 1);
        let winners = [18, 3, 5, 7, 9, 11];
        state.next_lower_round(&mut competition, LOWER_NATIONAL_FIRST, &winners, 8);
        assert_eq!(state.ties, 5);
        let seeds: Vec<u8> = state.round[..5].iter().map(|tie| tie.second).collect();
        assert_eq!(
            seeds,
            [21, 22, 23, 24, 3],
            "the 3rds, the cup place, the best"
        );
        let mut others: Vec<u8> = state.round[..5].iter().map(|tie| tie.first).collect();
        others.sort_unstable();
        assert_eq!(others, [5, 7, 9, 11, 18]);
        for tie in &state.round[..5] {
            assert_eq!(state.entrants[usize::from(tie.second)].priority, 0);
            assert_eq!(state.entrants[usize::from(tie.first)].priority, 1);
        }
        // The 4ths not drawn are out; the 2nds still wait.
        assert_eq!(state.entrants[19].priority, OUT);
        assert_eq!(state.entrants[20].priority, OUT);
        assert!((21..28).all(|entrant| state.entrants[entrant].priority != OUT));
        assert_eq!(grid(&competition, 8)[10..], [25, 25, 26, 26, 27, 27]);
        // The second: the 2nds and the best winner; everyone else not drawn out.
        state.next_lower_round(&mut competition, LOWER_NATIONAL_SECOND, &winners, 8);
        assert_eq!(state.ties, 4);
        let seeds: Vec<u8> = state.round[..4].iter().map(|tie| tie.second).collect();
        assert_eq!(seeds, [25, 26, 27, 3]);
        assert!((19..25).all(|entrant| state.entrants[entrant].priority == OUT));
        assert_ne!(state.entrants[18].priority, OUT);
    }

    #[test]
    fn the_lower_tiers_final_four_is_drawn_and_its_final_the_winners() {
        let mut state = lower();
        let mut competition = running(KNOCKOUT, 6, 3);
        state.next_lower_round(&mut competition, LOWER_FINAL_FOUR, &[3, 7, 11, 19], 2);
        assert_eq!(state.ties, 2);
        let mut drawn = [
            state.round[0].first,
            state.round[0].second,
            state.round[1].first,
            state.round[1].second,
        ];
        drawn.sort_unstable();
        assert_eq!(drawn, [3, 7, 11, 19]);
        state.next_lower_round(&mut competition, LOWER_FINAL_FOUR + 1, &[7, 19], 1);
        assert_eq!(state.ties, 1);
        assert_eq!((state.round[0].first, state.round[0].second), (7, 19));
        assert_eq!(grid(&competition, 1), [7, 19]);
    }

    #[test]
    fn the_lower_tiers_last_round_draws_no_next() {
        let play_off = play_off(None, None);
        let mut state = lower();
        state.ties = 1;
        state.round[0] = RoundTie {
            first: 7,
            second: 19,
            tie: 0,
        };
        let before = state.clone();
        let mut competition = running(KNOCKOUT, 6, 5);
        let mut pairs = 0;
        state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut TitleDecided {
                club: 0,
                titles: &mut titles(),
                pending: None,
            },
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(state, before);
    }

    #[test]
    fn the_placement_final_is_at_the_better_placeds_or_its_return() {
        let play_off = play_off(None, None);
        let mut state = of_kind(ContestKind::Placement, 4);
        let mut competition = running(KNOCKOUT, 2, 0);
        let mut pairs = 0;
        let mut held = titles();
        let mut title = TitleDecided {
            club: 0,
            titles: &mut held,
            pending: None,
        };
        gathered(&mut competition, &[3, 1]);
        state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut title,
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(grid(&competition, 1), [1, 3]);
        state.final_rules = 0x80;
        state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut title,
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(grid(&competition, 1), [3, 1]);
    }

    #[test]
    fn the_upper_tiers_semi_finals_and_final() {
        let play_off = play_off(None, None);
        let mut state = of_kind(ContestKind::UpperPlayOff, 8);
        let mut competition = running(KNOCKOUT, 3, 0);
        let mut pairs = 0;
        let mut held = titles();
        let mut title = TitleDecided {
            club: 0,
            titles: &mut held,
            pending: None,
        };
        // Not both first round's winners gathered: left.
        gathered(&mut competition, &[1, 0, 4, 6]);
        state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut title,
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(grid(&competition, 2), [1, 0, 4, 6]);
        gathered(&mut competition, &[3, 0, 4, 6]);
        state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut title,
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(grid(&competition, 2), [3, 4, 0, 6]);
        // The final: at the worse placed's first; level on points, extra time and penalties.
        competition.set_current_round_index(1);
        gathered(&mut competition, &[4, 3]);
        state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut title,
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(grid(&competition, 1), [4, 3]);
        assert_eq!(state.penalties, 0);
        assert_eq!(
            (
                competition.cup_round_legs(UPPER_FINAL),
                competition.cup_round_extra_time(UPPER_FINAL),
                competition.cup_round_penalties(UPPER_FINAL)
            ),
            (2, 0, 0)
        );
        state.entrants[4].points = state.entrants[3].points;
        gathered(&mut competition, &[3, 4]);
        state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut title,
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(grid(&competition, 1), [4, 3]);
        assert_eq!(state.penalties, 1);
        assert_eq!(
            (
                competition.cup_round_extra_time(UPPER_FINAL),
                competition.cup_round_penalties(UPPER_FINAL)
            ),
            (1, 1)
        );
        // After the final, another competition: nothing.
        competition.set_current_round_index(2);
        let before = competition.clone();
        state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut title,
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(competition, before);
    }

    #[test]
    fn a_spec_round_played_builds_the_next() {
        let spec = semi_finals(1);
        let play_off = play_off(Some(&spec), None);
        let mut state = contest(4);
        assert_eq!(state.build_game(&spec, 0, None), Some(2));
        let mut competition = running(KNOCKOUT, 2, 0);
        competition.set_match_pairs_per_round(2);
        gathered(&mut competition, &[3, 1]);
        let mut pairs = 0;
        let changed = state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut TitleDecided {
                club: 0,
                titles: &mut titles(),
                pending: None,
            },
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(
            changed,
            EntriesChanged {
                slot: SLOT,
                retire: None,
                labels: Vec::new()
            }
        );
        assert_eq!((state.results[0].winner, state.results[0].loser), (3, 0));
        assert_eq!((state.results[1].winner, state.results[1].loser), (1, 2));
        assert_eq!(state.ties, 1);
        assert_eq!(pairs, 1);
        assert_eq!(grid(&competition, 1), [1, 3], "at the better placed's");
        assert_eq!(
            (
                competition.cup_round_legs(1),
                competition.cup_round_extra_time(1),
                competition.cup_round_penalties(1)
            ),
            (0, 1, 1),
            "level: extra time and penalties"
        );
        // The final played, its winner gathered: its result kept, nothing built.
        competition.set_current_round_index(1);
        competition.set_match_pairs_per_round(1);
        let before = state.clone();
        state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut TitleDecided {
                club: 0,
                titles: &mut titles(),
                pending: None,
            },
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(state.results, {
            let mut results = before.results;
            results[2] = TieResult {
                winner: 1,
                loser: 3,
                series: 0,
            };
            results
        });
    }

    /// A best of three (1 v 2), its winner then at 0's.
    pub(in crate::world_playoff) fn series() -> Vec<u8> {
        spec(3, &[(&[1, 2], 3, 1, 0, 0, 0), (&[0, 0x80], 1, 1, 0, 0, 0)])
    }

    #[test]
    fn a_grid_is_the_halving_bracket_s_widened_to_its_ties_and_saturates() {
        assert_eq!(grid_places(2, 3), 4, "the bracket's");
        assert_eq!(grid_places(1, 3), 4, "widened to the ties");
        assert_eq!(
            grid_places(0, GRID_TIES + 1),
            GRID_TIES,
            "up to the grid's widest"
        );
        assert_eq!(grid_places(-1, 1), 1, "no round after it");
        assert_eq!(grid_places(30, 1), 1 << 30);
        for left in [31, 32, i32::MAX] {
            assert_eq!(grid_places(left, GRID_TIES), i32::MAX, "{left} rounds left");
        }
    }

    #[test]
    fn a_round_s_first_tie_is_won_by_its_winner_whatever_fills_the_places() {
        let spec = semi_finals(0);
        let play_off = play_off(Some(&spec), None);
        for (fixes, winner) in [
            (BugFixes::PLAY_OFF_WINNERS, 3),
            (BugFixes::UPSTREAM_RIGS, 0),
        ] {
            let mut state = contest(4);
            let mut competition = running(KNOCKOUT, 3, 0);
            competition.set_match_pairs_per_round(4);
            assert_eq!(state.build_game(&spec, 0, None), Some(2));
            let mut pairs = 0;
            state.lay_out_game(&mut competition, &spec, 0, 0, &mut pairs);
            assert_eq!(
                grid(&competition, 4),
                [0, 3, 1, 2, 0, 0, 0, 0],
                "two fillers"
            );
            // The winners gathered: 3 and 2 of the ties, the fillers' 0.
            gathered(&mut competition, &[3, 2, 0, 0]);
            state.arrange_next_round(
                &mut competition,
                &play_off,
                &mut TitleDecided {
                    club: 0,
                    titles: &mut titles(),
                    pending: None,
                },
                &mut pairs,
                fixes,
            );
            let winners: Vec<u8> = state.results[..2].iter().map(|tie| tie.winner).collect();
            assert_eq!(winners, [winner, 2], "{fixes:?}");
            let final_tie = [winner.min(2), winner.max(2)];
            assert_eq!(
                grid(&competition, 1),
                final_tie,
                "the better placed at home"
            );
        }
    }

    #[test]
    fn a_series_won_in_two_skips_its_third_game() {
        let spec = series();
        let mut names = [None; ROUND_NAMES];
        names[3] = Some(9);
        let play_off = play_off(Some(&spec), Some(&names));
        let mut state = contest(3);
        let mut competition = running(KNOCKOUT, 4, 0);
        competition.set_match_pairs_per_round(1);
        let mut pairs = 0;
        let mut held = titles();
        let mut title = TitleDecided {
            club: 0,
            titles: &mut held,
            pending: None,
        };
        assert_eq!(state.build_game(&spec, 0, None), Some(1));
        gathered(&mut competition, &[1]);
        let changed = state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut title,
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(changed.retire, None);
        assert_eq!(state.results[0].series, BETTER_WIN);
        assert_eq!(state.results[0].winner, NO_ENTRANT, "one win of two");
        assert_eq!(
            grid(&competition, 1),
            [2, 1],
            "game 2 at the worse placed's"
        );
        competition.set_current_round_index(1);
        gathered(&mut competition, &[1]);
        let changed = state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut title,
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!((state.results[0].winner, state.results[0].loser), (1, 2));
        assert_eq!(state.skipped, 1);
        assert_eq!(competition.num_rounds(), 3);
        assert_eq!(
            changed,
            EntriesChanged {
                slot: SLOT,
                retire: Some(1),
                labels: vec![EntryLabel { name: 9, round: 2 }]
            }
        );
        assert_eq!(grid(&competition, 1), [0, 1]);
        assert_eq!(pairs, 1);
    }

    #[test]
    fn a_skip_without_the_packs_names_takes_the_games() {
        let spec = series();
        let play_off = play_off(Some(&spec), None);
        let mut state = contest(3);
        state.results[0].series = BETTER_WIN;
        assert_eq!(state.build_game(&spec, 1, None), Some(1));
        let mut competition = running(KNOCKOUT, 4, 1);
        competition.set_match_pairs_per_round(1);
        gathered(&mut competition, &[1]);
        let mut pairs = 0;
        let changed = state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut TitleDecided {
                club: 0,
                titles: &mut titles(),
                pending: None,
            },
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(
            changed.labels,
            [EntryLabel {
                name: round_name(2, 3, 0).to_le_bytes()[0],
                round: 2
            }]
        );
    }

    #[test]
    fn a_contest_with_no_match_left_is_decided_without_its_final() {
        // 0 v 1, then its winner v 0: 0 through, its final one club twice.
        let spec = spec(2, &[(&[0, 1], 1, 1, 0, 0, 0), (&[0x80, 0], 1, 1, 0, 0, 0)]);
        let play_off = play_off(Some(&spec), None);
        let mut state = contest(2);
        state.season = 3;
        assert_eq!(state.build_game(&spec, 0, None), Some(1));
        let mut competition = running(KNOCKOUT, 2, 0);
        competition.set_match_pairs_per_round(1);
        competition.set_cup_team(0, [0x12, 0x34]);
        gathered(&mut competition, &[0]);
        let mut pairs = 0;
        let mut held = titles();
        let changed = state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut TitleDecided {
                club: team(1),
                titles: &mut held,
                pending: None,
            },
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(changed.retire, Some(0));
        assert_eq!(state.winner, team(0));
        assert_eq!(grid(&competition, 1), [0, 0]);
        assert_eq!(competition.competition_finished(), 1);
        assert_eq!(competition.result_code(), 0x1234);
        assert_eq!(competition.cup_round_result(0), 0);
        assert_eq!(held[0].teams, [team(0), 0xFFFF], "no runner-up");
    }

    #[test]
    fn a_parts_last_game_round_leaves_the_next_to_its_ties() {
        let spec = semi_finals(0);
        let play_off = play_off(Some(&spec), None);
        let mut state = contest(4);
        state.part_end = 1;
        assert_eq!(state.build_game(&spec, 0, None), Some(2));
        let mut competition = running(KNOCKOUT, 1, 0);
        competition.set_match_pairs_per_round(2);
        gathered(&mut competition, &[0, 2]);
        let mut pairs = 0;
        let changed = state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut TitleDecided {
                club: 0,
                titles: &mut titles(),
                pending: None,
            },
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(changed, EntriesChanged::default());
        assert_eq!(state.ties, 2, "the round under way kept");
        assert_eq!((state.results[1].winner, state.results[1].loser), (2, 1));
    }

    #[test]
    fn another_competitions_round_is_not_arranged() {
        let spec = semi_finals(0);
        let play_off = play_off(Some(&spec), None);
        let mut state = contest(4);
        let before = state.clone();
        let mut competition = running(GROUPS, 2, 0);
        let mut pairs = 0;
        let changed = state.arrange_next_round(
            &mut competition,
            &play_off,
            &mut TitleDecided {
                club: 0,
                titles: &mut titles(),
                pending: None,
            },
            &mut pairs,
            BugFixes::default(),
        );
        assert_eq!(changed, EntriesChanged::default());
        assert_eq!(state, before);
    }
}
