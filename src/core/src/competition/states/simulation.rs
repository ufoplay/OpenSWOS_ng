//! A country's states simulated at the season end (upstream src/state_sim.c `ss_season`: the
//! SWOS 96/97 Mod's tools/statesim.c, MIT, Davide Lorigliola, as upstream keeps it). Each state's
//! first stage simulated from its match list (a match's goals by its clubs' strengths, draws
//! about one in four, the home side stronger), its order place first and merit within, its
//! relegation phase, its later stages and knockouts (its champion); the career club's own state,
//! played (its ranking given), keeps its real order and plays its relegation phase alone. The
//! rankings' blocks follow, the played state's first: each its key, its clubs, the relegated
//! last.
//!
//! Its generator is its own: the Mod's linear congruential one, seeded by the season's word and
//! the played ranking.

use openswos_world_rules_resource::{Relegation, RoundSides, SimulatedStage, State};

use super::{ENTRIES, POOLS, RANKING_BYTES};
use crate::world::state_championships::{CLUBS, STATES};

/// The generator's multiplier and increment (the Mod's `below`).
const RNG_MULTIPLIER: u32 = 1_103_515_245;

/// See [`RNG_MULTIPLIER`].
const RNG_INCREMENT: u32 = 12_345;

/// The generator's seed before the season's word (`0x9E3779B9`).
const SEED: u32 = 0x9E37_79B9;

/// What the season's word is multiplied by into the seed.
const SEASON_MIX: u32 = 2_654_435_761;

/// What the seed is multiplied by before each byte of the played ranking.
const BYTE_MIX: u32 = 31;

/// A draw's bits past the generator's state's top 16 (`below`'s product shift).
const DRAW_SHIFT: u32 = 16;

/// A club's strength read at least and at most (the squares and their sums stay in 32 bits).
const STRENGTH_MIN: u32 = 5;

/// See [`STRENGTH_MIN`].
const STRENGTH_MAX: u32 = 4000;

/// A home club's strength: eleven tenths of it.
const HOME_TENTHS: u32 = 11;

/// See [`HOME_TENTHS`].
const TENTHS: u32 = 10;

/// A tie's home club's squared strength: 121 hundredths of it.
const LEG_HOME_HUNDREDTHS: u32 = 121;

/// See [`LEG_HOME_HUNDREDTHS`].
const HUNDREDTHS: u32 = 100;

/// A match is drawn when a draw below 100 falls below 26.
const DRAW_CHANCE: u32 = 26;

/// See [`DRAW_CHANCE`].
const PERCENT: u32 = 100;

/// A drawn match's goals, each side's: a draw below 3.
const DRAWN_GOALS: u32 = 3;

/// A won match's winner's goals: 1 + a draw below 3.
const WINNER_GOALS: u32 = 3;

/// A win's points.
const WIN_POINTS: i32 = 3;

/// A level tie goes to its first club when a draw below 3 × their strengths falls below twice
/// its strength and the other's (a coin weighted 2:1 to it).
const COIN_THIRDS: u32 = 3;

/// See [`COIN_THIRDS`].
const COIN_FIRST: u32 = 2;

/// A relegation group's outside club's strength byte: a quarter of it.
const OUTSIDE_SCALE: u32 = 4;

/// The legs of a relegation group's tie against the outside club, and of a play-off's.
const RELEGATION_LEGS: u8 = 2;

/// A ranking block's bytes before its words: its key, its clubs, a zero.
const BLOCK_HEADER: usize = 4;

/// The rankings' bytes upstream keeps (`STATE_SIM_RANK` + 16): every block and the end's 0.
pub(super) const RANKINGS_BYTES: usize = STATES * RANKING_BYTES + 2 + CLUBS;

/// A state's table: its clubs' points, wins, goal difference and goals.
#[derive(Debug, Clone, Copy, Default)]
struct Club {
    /// Its points.
    points: i32,
    /// Its goal difference.
    difference: i32,
    /// Its goals.
    goals: i32,
    /// Its wins.
    wins: i32,
}

/// A table of the clubs of a state.
type Table = [Club; CLUBS];

/// The season end's simulation: the rankings' blocks (the played state's first, the end's 0),
/// each state's champion (its word, 0 none: the played one's the game's own).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Simulated {
    /// The rankings' blocks, as upstream's buffer holds them.
    pub(super) rankings: Rankings,
    /// Each state's champion (`ss_champ`).
    pub(super) champions: [u16; STATES],
}

/// The rankings' blocks as upstream's buffer holds them (`ST_RANK`): each its key, clubs, a
/// zero, its clubs' words; the list ended by a key of 0. Read past its bytes, zeros.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Rankings(pub(super) Vec<u8>);

impl Rankings {
    /// The byte at `at`, 0 past them.
    pub(super) fn byte(&self, at: usize) -> u8 {
        self.0.get(at).copied().unwrap_or_default()
    }

    /// The word at `at`.
    pub(super) fn word(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.byte(at), self.byte(at + 1)])
    }

    /// `bytes` written at `at`, the buffer grown for them.
    fn write(&mut self, at: usize, bytes: &[u8]) {
        if self.0.len() < at + bytes.len() {
            self.0.resize(at + bytes.len(), 0);
        }
        if let Some(place) = self.0.get_mut(at..at + bytes.len()) {
            place.copy_from_slice(bytes);
        }
    }
}

/// The Mod's generator (`rng`, `below`).
struct Draws(u32);

impl Draws {
    /// A draw below `n` (0 for 0), the generator stepped.
    fn below(&mut self, n: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(RNG_MULTIPLIER)
            .wrapping_add(RNG_INCREMENT);
        let scaled = (u64::from(self.0 >> DRAW_SHIFT) * u64::from(n)) >> DRAW_SHIFT;
        u32::try_from(scaled).expect("a draw below 2^16 times a u32, shifted 16")
    }
}

/// `states` simulated for the season `season` (`ss_season`, the season end's table: each
/// state's clubs' words their contest's now, `overrides`), the played state's real order
/// `played` (its ranking block; zeros for none).
pub(super) fn season(
    states: &[State],
    overrides: &[[u16; ENTRIES]; POOLS],
    played: &[u8; RANKING_BYTES],
    season: u16,
) -> Simulated {
    let mut rankings = Rankings(vec![0; RANKINGS_BYTES]);
    rankings.write(0, played);
    let key0 = rankings.word(0);
    let have0 = key0 != 0 && rankings.byte(2) != 0;
    let n0 = if have0 {
        usize::from(rankings.byte(2))
    } else {
        0
    };
    let b0: Vec<u8> = (0..(2 * n0).min(2 * CLUBS))
        .map(|at| rankings.byte(BLOCK_HEADER + at))
        .collect();
    let mut draws = Draws(SEED ^ u32::from(season).wrapping_mul(SEASON_MIX));
    for at in 0..2 * n0 {
        let byte = b0.get(at).copied().unwrap_or_default();
        draws.0 = draws.0.wrapping_mul(BYTE_MIX).wrapping_add(u32::from(byte));
    }
    let mut next = if have0 { BLOCK_HEADER + 2 * n0 } else { 0 };
    let mut champions = [0; STATES];
    for (index, state) in states.iter().enumerate() {
        let mut words: Vec<u16> = state
            .simulation
            .clubs
            .iter()
            .map(|club| club.word)
            .collect();
        if let Some(row) = overrides.get(index) {
            for (word, &over) in words.iter_mut().zip(row) {
                if over != 0 {
                    *word = over;
                }
            }
        }
        let played = have0 && state.key == key0;
        let mut run = StateRun::new(state, &mut draws);
        let played = played && run.real_order(&words, &b0, n0);
        if !played {
            run.simulate();
        }
        run.relegation(played);
        let champion = run.knockouts();
        if let Some(slot) = champions.get_mut(index) {
            *slot = champion
                .filter(|_| !played)
                .and_then(|club| words.get(club).copied())
                .unwrap_or_default();
        }
        let block = run.block(state.key, &words);
        if played {
            rankings.write(0, &block);
        } else {
            rankings.write(next, &block);
            next += block.len();
        }
    }
    rankings.write(next, &[0, 0]);
    Simulated {
        rankings,
        champions,
    }
}

/// A state's simulation under way (state_sim.c's globals: its clubs, groups, order, relegated,
/// table).
struct StateRun<'a> {
    /// The state.
    state: &'a State,
    /// The generator.
    draws: &'a mut Draws,
    /// Its clubs.
    n: usize,
    /// Its first stage's groups.
    groups: usize,
    /// Each club's group.
    group: [usize; CLUBS],
    /// Its order: club indices.
    order: [usize; CLUBS],
    /// Each club relegated.
    down: [bool; CLUBS],
    /// Its first stage's table.
    table: Table,
}

impl<'a> StateRun<'a> {
    /// `state`'s run begun: its clubs in their list's order, each in its group.
    fn new(state: &'a State, draws: &'a mut Draws) -> Self {
        let simulation = &state.simulation;
        let n = simulation.clubs.len().min(CLUBS);
        let size = usize::from(simulation.group_size);
        Self {
            state,
            draws,
            n,
            groups: usize::from(simulation.groups),
            group: std::array::from_fn(|club| club.checked_div(size).unwrap_or_default()),
            order: std::array::from_fn(|club| club),
            down: [false; CLUBS],
            table: Table::default(),
        }
    }

    /// Club `club`'s squared strength, at home or not (`str2`).
    fn strength(&self, club: usize, home: bool) -> u32 {
        let raw = self
            .state
            .simulation
            .clubs
            .get(club)
            .map_or(0, |club| u32::from(club.strength));
        let mut strength = raw.clamp(STRENGTH_MIN, STRENGTH_MAX);
        if home {
            strength = strength * HOME_TENTHS / TENTHS;
        }
        strength * strength
    }

    /// The played state's order from its ranking's words (`b0`, `n0` of them): whether each of
    /// its clubs is found (else it is simulated).
    fn real_order(&mut self, words: &[u16], b0: &[u8], n0: usize) -> bool {
        let mut k = 0;
        for at in 0..n0 {
            if k >= self.n {
                break;
            }
            let byte = |at: usize| b0.get(at).copied().unwrap_or_default();
            let word = u16::from_le_bytes([byte(2 * at), byte(2 * at + 1)]);
            if let Some(club) = words.iter().take(self.n).position(|&own| own == word) {
                self.order[k] = club;
                k += 1;
            }
        }
        k == self.n
    }

    /// Its first stage simulated: its matches played, each group sorted, the order place
    /// first and merit within, the qualifiers and the others each by the whole table.
    fn simulate(&mut self) {
        for &[home, away] in &self.state.simulation.matches {
            let mut table = self.table;
            self.play(&mut table, usize::from(home), usize::from(away));
            self.table = table;
        }
        let mut place = [0; CLUBS];
        for group in 0..self.groups {
            let mut members: Vec<usize> = (0..self.n)
                .filter(|&club| self.group[club] == group)
                .collect();
            self.sort(&self.table, &mut members);
            for (at, &club) in members.iter().enumerate() {
                place[club] = at;
            }
        }
        let mut k = 0;
        for at in 0..self.n {
            if k >= self.n {
                break;
            }
            let start = k;
            for (club, &placed) in place.iter().enumerate().take(self.n) {
                if placed == at {
                    self.order[k] = club;
                    k += 1;
                }
            }
            let mut band = self.order[start..k].to_vec();
            self.sort(&self.table, &mut band);
            self.order[start..k].copy_from_slice(&band);
        }
        let qualifiers = usize::from(self.state.simulation.qualifiers);
        if qualifiers > 0 && qualifiers < self.n {
            for range in [0..qualifiers, qualifiers..self.n] {
                let mut band = self.order[range.clone()].to_vec();
                self.sort(&self.table, &mut band);
                self.order[range].copy_from_slice(&band);
            }
        }
    }

    /// A match's goals by strength (`match`): drawn about one in four, else won by a draw
    /// weighted by the squared strengths, the home side's stronger.
    fn goals(&mut self, home: usize, away: usize) -> (i32, i32) {
        let (home_strength, away_strength) =
            (self.strength(home, true), self.strength(away, false));
        if self.draws.below(PERCENT) < DRAW_CHANCE {
            let goals = goals(self.draws.below(DRAWN_GOALS));
            return (goals, goals);
        }
        let won = self.draws.below(home_strength.wrapping_add(away_strength)) < home_strength;
        let (winner, loser) = self.scores();
        if won {
            (winner, loser)
        } else {
            (loser, winner)
        }
    }

    /// A won match's winner's and loser's goals.
    fn scores(&mut self) -> (i32, i32) {
        let winner = 1 + self.draws.below(WINNER_GOALS);
        let loser = self.draws.below(winner);
        (goals(winner), goals(loser))
    }

    /// A match of `home` and `away` played into `table` (`play`).
    fn play(&mut self, table: &mut Table, home: usize, away: usize) {
        let (home_goals, away_goals) = self.goals(home, away);
        let (Some(_), Some(_)) = (table.get(home), table.get(away)) else {
            return;
        };
        table[home].goals += home_goals;
        table[away].goals += away_goals;
        table[home].difference += home_goals - away_goals;
        table[away].difference += away_goals - home_goals;
        match home_goals.cmp(&away_goals) {
            std::cmp::Ordering::Greater => {
                table[home].points += WIN_POINTS;
                table[home].wins += 1;
            }
            std::cmp::Ordering::Less => {
                table[away].points += WIN_POINTS;
                table[away].wins += 1;
            }
            std::cmp::Ordering::Equal => {
                table[home].points += 1;
                table[away].points += 1;
            }
        }
    }

    /// Whether `x` goes before `y` in `table` (`before`): points, wins, goal difference, goals,
    /// strength.
    fn before(&self, table: &Table, x: usize, y: usize) -> bool {
        let (a, b) = (table[x], table[y]);
        if a.points != b.points {
            return a.points > b.points;
        }
        if a.wins != b.wins {
            return a.wins > b.wins;
        }
        if a.difference != b.difference {
            return a.difference > b.difference;
        }
        if a.goals != b.goals {
            return a.goals > b.goals;
        }
        self.strength(x, false) > self.strength(y, false)
    }

    /// `clubs` sorted by `table`, stably (`sort`: an insertion sort).
    fn sort(&self, table: &Table, clubs: &mut [usize]) {
        for at in 1..clubs.len() {
            let club = clubs[at];
            let mut place = at;
            while place > 0 && self.before(table, club, clubs[place - 1]) {
                clubs[place] = clubs[place - 1];
                place -= 1;
            }
            clubs[place] = club;
        }
    }

    /// The club a code names (`code_club`): of the place `code / groups` in the group
    /// `code % groups` in the order; none past them.
    fn code_club(&self, code: u8) -> Option<usize> {
        let code = usize::from(code);
        let (mut place, group) = (code / self.groups, code % self.groups);
        for &club in self.order.iter().take(self.n) {
            if self.group[club] == group {
                if place == 0 {
                    return Some(club);
                }
                place -= 1;
            }
        }
        None
    }

    /// A tie's winner (`tie`): `a` and `b` (none: an outside club of squared strength
    /// `outside`), over `legs` legs (one: at `a`'s; two: `b` at home first), level going to the
    /// stronger by a coin weighted 2:1; none when the outside club wins.
    fn tie(&mut self, a: usize, b: Option<usize>, legs: u8, outside: u32) -> Option<usize> {
        let strength_a = self.strength(a, false);
        let strength_b = b.map_or(outside, |b| self.strength(b, false));
        let (mut goals_a, mut goals_b) = (0, 0);
        for leg in 0..legs {
            let a_home = legs == 1 || leg == 1;
            let (home, other) = if a_home {
                (
                    strength_a.wrapping_mul(LEG_HOME_HUNDREDTHS) / HUNDREDTHS,
                    strength_b,
                )
            } else {
                (
                    strength_a,
                    strength_b.wrapping_mul(LEG_HOME_HUNDREDTHS) / HUNDREDTHS,
                )
            };
            let (x, y) = if self.draws.below(PERCENT) < DRAW_CHANCE {
                let goals = goals(self.draws.below(DRAWN_GOALS));
                (goals, goals)
            } else {
                let won = self.draws.below(home.wrapping_add(other)) < home;
                let (winner, loser) = self.scores();
                if won {
                    (winner, loser)
                } else {
                    (loser, winner)
                }
            };
            goals_a += x;
            goals_b += y;
        }
        if goals_a != goals_b {
            return if goals_a > goals_b { Some(a) } else { b };
        }
        let coin = self
            .draws
            .below(COIN_THIRDS.wrapping_mul(strength_a.wrapping_add(strength_b)));
        if coin < COIN_FIRST.wrapping_mul(strength_a).wrapping_add(strength_b) {
            Some(a)
        } else {
            b
        }
    }

    /// Its relegation phase (`played`: its first stage the game's, no table of its own).
    fn relegation(&mut self, played: bool) {
        let relegated = usize::from(self.state.simulation.relegated);
        match &self.state.simulation.relegation {
            Relegation::Bottom => {
                for at in self.n.saturating_sub(relegated)..self.n {
                    self.down[self.order[at]] = true;
                }
            }
            Relegation::Ties { legs, ties } => {
                for &[a, b] in ties {
                    let (Some(a), Some(b)) = (self.code_club(a), self.code_club(b)) else {
                        continue;
                    };
                    let winner = self.tie(a, Some(b), *legs, 0);
                    self.down[if winner == Some(a) { b } else { a }] = true;
                }
            }
            Relegation::Group {
                meetings,
                members,
                bonus_to,
                bonus,
                extra,
                extra_strength,
            } => self.relegation_group(
                (*meetings, members, bonus_to),
                (*bonus, *extra, *extra_strength),
                relegated,
            ),
            Relegation::PlayOff { first, second, gap } => {
                self.play_off((*first, *second, *gap), relegated, played);
            }
        }
    }

    /// A relegation group: its members meeting `meetings` times, the first in the order of
    /// `bonus_to` starting with `bonus` points; its last `relegated` down, then its place
    /// `extra` (from 1, 0 none) down if it loses a tie against the outside club of a quarter
    /// strength `extra_strength`.
    fn relegation_group(
        &mut self,
        (meetings, members, bonus_to): (u8, &[u8], &[u8]),
        (bonus, extra, extra_strength): (u8, u8, u8),
        relegated: usize,
    ) {
        let members: Vec<Option<usize>> =
            members.iter().map(|&code| self.code_club(code)).collect();
        let mut table = Table::default();
        let bonus_club = self.order.iter().take(self.n).copied().find(|&club| {
            bonus_to
                .iter()
                .any(|&code| self.code_club(code) == Some(club))
        });
        if let Some(club) = bonus_club {
            table[club].points += i32::from(bonus);
        }
        for meeting in 0..meetings {
            for (at, &first) in members.iter().enumerate() {
                for &second in members.iter().skip(at + 1) {
                    let (Some(first), Some(second)) = (first, second) else {
                        continue;
                    };
                    if meeting & 1 == 1 {
                        self.play(&mut table, second, first);
                    } else {
                        self.play(&mut table, first, second);
                    }
                }
            }
        }
        let mut ranked: Vec<usize> = members.into_iter().flatten().collect();
        self.sort(&table, &mut ranked);
        for &club in ranked.iter().skip(ranked.len().saturating_sub(relegated)) {
            self.down[club] = true;
        }
        let extra = usize::from(extra);
        if extra != 0 && extra <= ranked.len() {
            let club = ranked[extra - 1];
            let outside = u32::from(extra_strength) * OUTSIDE_SCALE;
            if !self.down[club]
                && self.tie(club, None, RELEGATION_LEGS, outside * outside) != Some(club)
            {
                self.down[club] = true;
            }
        }
    }

    /// A play-off phase: the last `relegated - 1` below the second place down, and of the two
    /// places' clubs (from 1, `first` 0 none) the tie's loser when their points are within
    /// `gap` and the stage was simulated, else the second's.
    fn play_off(&mut self, (first, second, gap): (u8, u8, u8), relegated: usize, played: bool) {
        let (first, second) = (i32::from(first) - 1, i32::from(second) - 1);
        let n = i32::try_from(self.n).expect("16 clubs at most");
        let relegated = i32::try_from(relegated).expect("a byte");
        for at in (n - (relegated - 1)).max(0)..n {
            if at > second {
                self.down[self.order[index(at)]] = true;
            }
        }
        if first >= 0 && second < n {
            let (a, b) = (self.order[index(first)], self.order[index(second)]);
            if !played && self.table[a].points - self.table[b].points <= i32::from(gap) {
                let winner = self.tie(a, Some(b), RELEGATION_LEGS, 0);
                self.down[if winner == Some(a) { b } else { a }] = true;
            } else {
                self.down[b] = true;
            }
        }
    }

    /// Its stages after the first (`knockouts`): its champion's club, none for none.
    fn knockouts(&mut self) -> Option<usize> {
        let mut rank = [0; CLUBS];
        for (at, &club) in self.order.iter().take(self.n).enumerate() {
            rank[club] = at;
        }
        let mut order: Vec<usize> = self.order[..self.n].to_vec();
        let mut groups = self.groups;
        let mut group = self.group;
        let (mut winners, mut byes): (Vec<Option<usize>>, Vec<Option<usize>>) =
            (Vec::new(), Vec::new());
        let mut champion = None;
        for stage in &self.state.simulation.knockouts {
            match stage {
                SimulatedStage::Groups {
                    groups: stage_groups,
                    size,
                    meetings,
                    cross,
                    codes,
                } => {
                    let listed: Vec<Option<usize>> = codes
                        .iter()
                        .map(|&code| list_code(&order, groups, &group, code))
                        .collect();
                    order = self.later_groups(
                        &listed,
                        (usize::from(*stage_groups), usize::from((*size).max(1))),
                        (*meetings, *cross),
                        &mut group,
                    );
                    groups = usize::from(*stage_groups);
                }
                SimulatedStage::Round {
                    byes: waiting,
                    legs,
                    sides,
                    host,
                    codes,
                } => {
                    let listed: Vec<Option<usize>> = codes
                        .iter()
                        .map(|&code| {
                            let code = usize::from(code);
                            match sides {
                                RoundSides::Labels => {
                                    list_code(&order, groups, &group, u8::try_from(code).ok()?)
                                }
                                RoundSides::Merit => order.get(code).copied(),
                                RoundSides::WinnersAndByes => match winners.get(code) {
                                    Some(&winner) => winner,
                                    None => byes.get(code - winners.len()).copied().flatten(),
                                },
                                RoundSides::Winners => winners.get(code).copied().flatten(),
                            }
                        })
                        .collect();
                    let played = listed.len().saturating_sub(usize::from(*waiting));
                    winners = listed
                        .get(..played)
                        .unwrap_or_default()
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|&pair| self.knockout_tie(pair, *legs, *host, &rank))
                        .collect();
                    byes = listed.get(played..).unwrap_or_default().to_vec();
                    if let ([winner], []) = (winners.as_slice(), byes.as_slice()) {
                        champion = *winner;
                    }
                }
            }
        }
        champion
    }

    /// A later group stage of `listed` clubs (none: no club), in `groups` groups of `size` by
    /// their place in the list, meeting `meetings` times (`cross`: the other groups' clubs, not
    /// their own): the order after it, place first and merit within; each club's `group` its
    /// new one.
    fn later_groups(
        &mut self,
        listed: &[Option<usize>],
        (groups, size): (usize, usize),
        (meetings, cross): (u8, bool),
        group: &mut [usize; CLUBS],
    ) -> Vec<usize> {
        let mut table = Table::default();
        let mut new_group = [0; CLUBS];
        for (at, club) in listed.iter().enumerate() {
            if let Some(club) = club {
                new_group[*club] = at / size;
            }
        }
        for meeting in 0..meetings {
            for (at, &first) in listed.iter().enumerate() {
                for &second in listed.iter().skip(at + 1) {
                    let (Some(first), Some(second)) = (first, second) else {
                        continue;
                    };
                    let same = new_group[first] == new_group[second];
                    if same == cross {
                        continue;
                    }
                    if meeting & 1 == 1 {
                        self.play(&mut table, second, first);
                    } else {
                        self.play(&mut table, first, second);
                    }
                }
            }
        }
        let mut place = [0; CLUBS];
        for stage_group in 0..groups {
            let mut members: Vec<usize> = listed
                .iter()
                .flatten()
                .copied()
                .filter(|&club| new_group[club] == stage_group)
                .collect();
            self.sort(&table, &mut members);
            for (at, &club) in members.iter().enumerate() {
                place[club] = at;
            }
        }
        let mut order = Vec::new();
        for at in 0..listed.len() {
            if order.len() >= listed.len() {
                break;
            }
            let start = order.len();
            order.extend(
                listed
                    .iter()
                    .flatten()
                    .copied()
                    .filter(|&club| place[club] == at),
            );
            let mut band = order.split_off(start);
            self.sort(&table, &mut band);
            order.extend(band);
        }
        for &club in &order {
            group[club] = new_group[club];
        }
        order
    }

    /// A knockout tie of `pair`'s clubs (none: no club, the other through), over `legs` legs;
    /// `host`: the better placed of the first stage hosts (a single match's first listed, two
    /// legs' second leg).
    fn knockout_tie(
        &mut self,
        pair: [Option<usize>; 2],
        legs: u8,
        host: bool,
        rank: &[usize; CLUBS],
    ) -> Option<usize> {
        let [Some(mut a), Some(mut b)] = pair else {
            return pair[0].or(pair[1]);
        };
        if host {
            let swap = if legs == 1 {
                rank[b] < rank[a]
            } else {
                rank[b] > rank[a]
            };
            if swap {
                std::mem::swap(&mut a, &mut b);
            }
        }
        if legs == 1 {
            self.tie(a, Some(b), 1, 0)
        } else {
            self.tie(b, Some(a), legs, 0)
        }
    }

    /// Its ranking block (`block`): its key, its clubs, a zero, its clubs' words in its order,
    /// the relegated last.
    fn block(&self, key: u16, words: &[u16]) -> Vec<u8> {
        let mut block = key.to_le_bytes().to_vec();
        block.extend([u8::try_from(self.n).expect("16 clubs at most"), 0]);
        for relegated in [false, true] {
            for &club in self.order.iter().take(self.n) {
                if self.down[club] == relegated {
                    let word = words.get(club).copied().unwrap_or_default();
                    block.extend(word.to_le_bytes());
                }
            }
        }
        block
    }
}

/// The club a code names in a later stage (`pcode`): of the place `code / groups` in the group
/// `code % groups` in `order`, by each club's `group`; none past them.
fn list_code(order: &[usize], groups: usize, group: &[usize; CLUBS], code: u8) -> Option<usize> {
    let code = usize::from(code);
    let (mut place, wanted) = (code / groups, code % groups);
    for &club in order {
        if group[club] == wanted {
            if place == 0 {
                return Some(club);
            }
            place -= 1;
        }
    }
    None
}

/// A draw of goals, as a table counts them.
fn goals(draw: u32) -> i32 {
    i32::try_from(draw).expect("goals below 3")
}

/// A non-negative place, as an index.
fn index(at: i32) -> usize {
    usize::try_from(at).expect("a place from 0")
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{SimulatedClub, StateContest, StateSimulation};

    use super::*;

    /// The test's states' file.
    const FILE: u16 = 0xC8;

    /// Club `club`'s word: the states' file's ordinal `club`.
    fn word(club: usize) -> u16 {
        FILE | u16::try_from(club).expect("a club") << 8
    }

    /// A state of key `key`, of clubs of `strengths` in one group meeting twice, its last
    /// `relegated` by `relegation`, then `knockouts`.
    fn state(
        key: u16,
        strengths: &[u16],
        (relegated, relegation): (u8, Relegation),
        knockouts: Vec<SimulatedStage>,
    ) -> State {
        let n = strengths.len();
        State {
            key,
            contest: StateContest {
                names: [String::new(), String::new()],
                begin_month: 0,
                end_month: 0,
                win_points: 0,
                meetings: 0,
                stages: Vec::new(),
                teams: Vec::new(),
                calendar: None,
                draws: Vec::new(),
            },
            simulation: StateSimulation {
                groups: 1,
                group_size: u8::try_from(n).expect("16 clubs"),
                relegated,
                qualifiers: 0,
                clubs: strengths
                    .iter()
                    .enumerate()
                    .map(|(club, &strength)| SimulatedClub {
                        word: word(club),
                        strength,
                    })
                    .collect(),
                matches: (0..n)
                    .flat_map(|home| (0..n).map(move |away| (home, away)))
                    .filter(|(home, away)| home != away)
                    .map(|(home, away)| {
                        [
                            u8::try_from(home).expect("a club"),
                            u8::try_from(away).expect("a club"),
                        ]
                    })
                    .collect(),
                relegation,
                knockouts,
            },
        }
    }

    /// A final of the first two by merit.
    fn final_of_two() -> Vec<SimulatedStage> {
        vec![SimulatedStage::Round {
            byes: 0,
            legs: 1,
            sides: RoundSides::Merit,
            host: false,
            codes: vec![0, 1],
        }]
    }

    /// A played ranking of `key` and `words`.
    fn ranking(key: u16, words: &[u16]) -> [u8; RANKING_BYTES] {
        let mut ranking = [0; RANKING_BYTES];
        ranking[..2].copy_from_slice(&key.to_le_bytes());
        ranking[2] = u8::try_from(words.len()).expect("16 clubs");
        for (place, word) in ranking[BLOCK_HEADER..]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(words)
        {
            place.copy_from_slice(&word.to_le_bytes());
        }
        ranking
    }

    /// The words of the block at `at` of `rankings`.
    fn block_words(rankings: &Rankings, at: usize) -> Vec<u16> {
        (0..usize::from(rankings.byte(at + 2)))
            .map(|club| rankings.word(at + BLOCK_HEADER + 2 * club))
            .collect()
    }

    /// No overrides.
    const NO_OVERRIDES: [[u16; ENTRIES]; POOLS] = [[0; ENTRIES]; POOLS];

    #[test]
    fn a_draw_falls_below_its_bound_and_steps_for_none() {
        let mut draws = Draws(SEED);
        for bound in 1..200 {
            assert!(draws.below(bound) < bound);
        }
        let (mut none, mut some) = (Draws(7), Draws(7));
        assert_eq!(none.below(0), 0);
        some.below(5);
        assert_eq!(none.0, some.0);
    }

    #[test]
    fn rankings_read_zeros_past_their_bytes_and_grow_for_a_write() {
        let mut rankings = Rankings(vec![0x34, 0x12]);
        assert_eq!(rankings.word(0), 0x1234);
        assert_eq!(rankings.byte(2), 0);
        assert_eq!(rankings.word(1), 0x12);
        rankings.write(3, &[5, 6]);
        assert_eq!(rankings.0, vec![0x34, 0x12, 0, 5, 6]);
    }

    #[test]
    fn a_season_of_no_states_ends_its_rankings_at_once() {
        let simulated = season(&[], &NO_OVERRIDES, &[0; RANKING_BYTES], 2026);
        assert_eq!(simulated.rankings.0.len(), RANKINGS_BYTES);
        assert_eq!(simulated.rankings.word(0), 0);
        assert_eq!(simulated.champions, [0; STATES]);
    }

    #[test]
    fn each_state_ranks_all_its_clubs_in_one_block_after_another() {
        let states = [
            state(
                0x0101,
                &[900, 100, 300, 500],
                (1, Relegation::Bottom),
                final_of_two(),
            ),
            state(
                0x0202,
                &[200, 200, 200],
                (0, Relegation::Bottom),
                Vec::new(),
            ),
        ];
        let simulated = season(&states, &NO_OVERRIDES, &[0; RANKING_BYTES], 2026);
        let rankings = &simulated.rankings;
        assert_eq!(rankings.word(0), 0x0101);
        let mut first = block_words(rankings, 0);
        first.sort_unstable();
        assert_eq!(first, (0..4).map(word).collect::<Vec<_>>());
        let second_at = BLOCK_HEADER + 2 * 4;
        assert_eq!(rankings.word(second_at), 0x0202);
        let mut second = block_words(rankings, second_at);
        second.sort_unstable();
        assert_eq!(second, (0..3).map(word).collect::<Vec<_>>());
        assert_eq!(rankings.word(second_at + BLOCK_HEADER + 2 * 3), 0);
        assert!((0..4).map(word).any(|club| club == simulated.champions[0]));
        assert_eq!(simulated.champions[1], 0, "no knockouts: no champion");
        assert_eq!(
            season(&states, &NO_OVERRIDES, &[0; RANKING_BYTES], 2026),
            simulated,
            "the season's word seeds it"
        );
    }

    #[test]
    fn the_seasons_word_seeds_the_draws() {
        let states = [state(
            0x0101,
            &[500; 8],
            (2, Relegation::Bottom),
            final_of_two(),
        )];
        let blocks: Vec<Vec<u16>> = (2026..2036)
            .map(|year| {
                block_words(
                    &season(&states, &NO_OVERRIDES, &[0; RANKING_BYTES], year).rankings,
                    0,
                )
            })
            .collect();
        assert!(blocks.iter().any(|block| *block != blocks[0]));
    }

    #[test]
    fn the_played_state_keeps_its_real_order_first_and_has_no_champion() {
        let states = [
            state(
                0x0202,
                &[200, 200, 200],
                (0, Relegation::Bottom),
                Vec::new(),
            ),
            state(
                0x0101,
                &[900, 100, 300, 500],
                (1, Relegation::Bottom),
                final_of_two(),
            ),
        ];
        let real = [word(2), word(0), word(3), word(1)];
        let simulated = season(&states, &NO_OVERRIDES, &ranking(0x0101, &real), 2026);
        let rankings = &simulated.rankings;
        assert_eq!(rankings.word(0), 0x0101);
        assert_eq!(block_words(rankings, 0), real);
        let next = BLOCK_HEADER + 2 * real.len();
        assert_eq!(rankings.word(next), 0x0202);
        assert_eq!(simulated.champions[1], 0);
    }

    #[test]
    fn a_played_ranking_missing_a_club_leaves_its_state_simulated() {
        let states = [state(
            0x0101,
            &[900, 100, 300, 500],
            (1, Relegation::Bottom),
            final_of_two(),
        )];
        let given = [word(2), word(0), word(3), 0x7777];
        let simulated = season(&states, &NO_OVERRIDES, &ranking(0x0101, &given), 2026);
        let rankings = &simulated.rankings;
        let next = BLOCK_HEADER + 2 * given.len();
        assert_eq!(
            block_words(rankings, 0),
            given,
            "the given block stays first"
        );
        assert_eq!(rankings.word(next), 0x0101);
        assert_ne!(simulated.champions[0], 0);
    }

    #[test]
    fn an_override_stands_for_its_entrys_club() {
        let states = [state(
            0x0101,
            &[500; 4],
            (1, Relegation::Bottom),
            Vec::new(),
        )];
        let mut overrides = NO_OVERRIDES;
        overrides[0][1] = 0x0A2B;
        let simulated = season(&states, &overrides, &[0; RANKING_BYTES], 2026);
        let words = block_words(&simulated.rankings, 0);
        assert!(words.contains(&0x0A2B));
        assert!(!words.contains(&word(1)));
    }

    /// A run of `state` begun, by `draws`.
    fn run<'a>(state: &'a State, draws: &'a mut Draws) -> StateRun<'a> {
        StateRun::new(state, draws)
    }

    #[test]
    fn a_table_sorts_by_points_wins_difference_goals_then_strength() {
        let state = state(
            1,
            &[100, 200, 300, 400, 500],
            (0, Relegation::Bottom),
            Vec::new(),
        );
        let mut draws = Draws(SEED);
        let run = run(&state, &mut draws);
        let mut table = Table::default();
        table[0] = Club {
            points: 3,
            wins: 1,
            difference: 0,
            goals: 0,
        };
        table[1] = Club {
            points: 3,
            wins: 0,
            difference: 5,
            goals: 0,
        };
        table[2] = Club {
            points: 3,
            wins: 1,
            difference: 2,
            goals: 0,
        };
        table[3] = Club {
            points: 3,
            wins: 1,
            difference: 2,
            goals: 4,
        };
        table[4] = Club {
            points: 3,
            wins: 1,
            difference: 2,
            goals: 4,
        };
        let mut clubs = vec![0, 1, 2, 3, 4];
        run.sort(&table, &mut clubs);
        assert_eq!(clubs, vec![4, 3, 2, 0, 1]);
    }

    #[test]
    fn a_match_gives_its_points_and_goals_to_both_sides() {
        let state = state(1, &[900, 100], (0, Relegation::Bottom), Vec::new());
        let mut draws = Draws(SEED);
        let mut run = run(&state, &mut draws);
        for _ in 0..50 {
            let mut table = Table::default();
            run.play(&mut table, 0, 1);
            let (home, away) = (table[0], table[1]);
            assert_eq!(home.difference, -away.difference);
            assert_eq!(home.difference, home.goals - away.goals);
            assert!(matches!(
                (home.points, away.points, home.wins + away.wins),
                (3, 0, 1) | (0, 3, 1) | (1, 1, 0)
            ));
        }
    }

    #[test]
    fn a_code_names_a_place_in_a_group_of_the_order() {
        let mut state = state(1, &[100; 4], (0, Relegation::Bottom), Vec::new());
        state.simulation.groups = 2;
        state.simulation.group_size = 2;
        let mut draws = Draws(SEED);
        let mut run = run(&state, &mut draws);
        run.order[..4].copy_from_slice(&[2, 0, 1, 3]);
        // Clubs 0 and 1 are group 0's, 2 and 3 group 1's.
        assert_eq!(
            (0..5).map(|code| run.code_club(code)).collect::<Vec<_>>(),
            vec![Some(0), Some(2), Some(1), Some(3), None]
        );
        let group = std::array::from_fn(|club| club / 2);
        assert_eq!(list_code(&[3, 1, 0, 2], 2, &group, 1), Some(3));
        assert_eq!(list_code(&[3, 1, 0, 2], 2, &group, 2), Some(0));
        assert_eq!(list_code(&[3, 1, 0, 2], 2, &group, 4), None);
    }

    #[test]
    fn a_tie_has_one_winner_and_the_outside_club_wins_some() {
        let state = state(1, &[500, 500], (0, Relegation::Bottom), Vec::new());
        let mut draws = Draws(SEED);
        let mut run = run(&state, &mut draws);
        let mut outside_won = false;
        for _ in 0..100 {
            let winner = run.tie(0, Some(1), 2, 0);
            assert!(matches!(winner, Some(0 | 1)));
            outside_won |= run.tie(0, None, 2, 500 * 500).is_none();
        }
        assert!(outside_won);
        assert_eq!(
            run.knockout_tie([None, Some(1)], 1, false, &[0; CLUBS]),
            Some(1)
        );
        assert_eq!(
            run.knockout_tie([Some(0), None], 2, true, &[0; CLUBS]),
            Some(0)
        );
        assert_eq!(run.knockout_tie([None, None], 1, false, &[0; CLUBS]), None);
    }

    #[test]
    fn the_bottom_goes_down_and_its_block_ranks_it_last() {
        let state = state(
            1,
            &[100, 200, 300, 400],
            (2, Relegation::Bottom),
            Vec::new(),
        );
        let mut draws = Draws(SEED);
        let mut run = run(&state, &mut draws);
        run.simulate();
        run.relegation(false);
        let order = run.order;
        assert_eq!(
            (0..4).filter(|&club| run.down[club]).count(),
            2,
            "the last two"
        );
        assert!(run.down[order[2]] && run.down[order[3]]);
        let words = [10, 11, 12, 13];
        let block = run.block(0x0505, &words);
        let ranked: Vec<u16> = block[BLOCK_HEADER..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&word| u16::from_le_bytes(word))
            .collect();
        assert_eq!(&block[..BLOCK_HEADER], &[5, 5, 4, 0]);
        assert_eq!(
            ranked,
            order[..4]
                .iter()
                .map(|&club| words[club])
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_tie_phase_sends_each_ties_loser_down() {
        let relegation = Relegation::Ties {
            legs: 2,
            ties: vec![[0, 3], [1, 2]],
        };
        let state = state(1, &[100, 200, 300, 400], (2, relegation), Vec::new());
        let mut draws = Draws(SEED);
        let mut run = run(&state, &mut draws);
        run.simulate();
        run.relegation(false);
        let order = run.order;
        assert!(run.down[order[0]] != run.down[order[3]]);
        assert!(run.down[order[1]] != run.down[order[2]]);
    }

    #[test]
    fn a_group_phase_sends_its_last_down() {
        let relegation = Relegation::Group {
            meetings: 2,
            members: vec![2, 3, 4, 5],
            bonus_to: vec![2],
            bonus: 3,
            extra: 0,
            extra_strength: 0,
        };
        let state = state(
            1,
            &[100, 200, 300, 400, 500, 600],
            (2, relegation),
            Vec::new(),
        );
        let mut draws = Draws(SEED);
        let mut run = run(&state, &mut draws);
        run.simulate();
        run.relegation(false);
        let order = run.order;
        assert!(!run.down[order[0]] && !run.down[order[1]]);
        assert_eq!((2..6).filter(|&at| run.down[order[at]]).count(), 2);
    }

    #[test]
    fn a_played_play_off_sends_its_second_place_down_without_a_tie() {
        let relegation = Relegation::PlayOff {
            first: 4,
            second: 5,
            gap: 3,
        };
        let state = state(
            1,
            &[100, 200, 300, 400, 500, 600],
            (2, relegation),
            Vec::new(),
        );
        let mut draws = Draws(SEED);
        let mut run = run(&state, &mut draws);
        let before = run.draws.0;
        run.relegation(true);
        assert_eq!(run.draws.0, before, "no tie played");
        let down: Vec<usize> = (0..6).filter(|&at| run.down[run.order[at]]).collect();
        assert_eq!(down, vec![4, 5]);
    }

    #[test]
    fn a_later_group_stage_orders_its_clubs_place_first() {
        let groups = SimulatedStage::Groups {
            groups: 2,
            size: 2,
            meetings: 2,
            cross: false,
            codes: vec![0, 1, 2, 3],
        };
        let final_of_winners = SimulatedStage::Round {
            byes: 0,
            legs: 2,
            sides: RoundSides::Merit,
            host: true,
            codes: vec![0, 1],
        };
        let state = state(
            1,
            &[100, 200, 300, 400],
            (0, Relegation::Bottom),
            vec![groups, final_of_winners],
        );
        let mut draws = Draws(SEED);
        let mut run = run(&state, &mut draws);
        run.simulate();
        let mut group = run.group;
        let listed: Vec<Option<usize>> = run.order[..4].iter().copied().map(Some).collect();
        let order = run.later_groups(&listed, (2, 2), (2, false), &mut group);
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, vec![0, 1, 2, 3]);
        assert_ne!(
            group[order[0]], group[order[1]],
            "the groups' winners first"
        );
        let champion = run.knockouts();
        assert!(matches!(champion, Some(0..4)));
    }
}
