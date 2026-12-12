//! A round played (upstream src/world_conti.c `goals`, `match`, `tie`, `reached`, `group`,
//! `lp_size`, `forced`, `ct_round`): its draw, its contest list, the career club's next game,
//! its matches simulated by strength (its own as it played them), its clubs along their routes.

use crate::codes::TWO_LEGS;
use openswos_world_rules_resource::{
    ContinentalCups, ContinentalRound, RoundKind, Route, TieLevel,
};

use super::GROUP_TABLE;
use super::access::{NO_RANK, RANK_MASK};
use super::draw::sort_by_points;
use super::{
    CLUBS, Conti, LIST_ROOM, NO_CLUB, RULES_HALF_GOALS, SEGMENT_CLUBS, Segment, points, record,
    round_spec, rounds_of, weight,
};
use crate::round_rules::{ONE_MATCH_EXTRA_TIME, TWO_LEGS_EXTRA_TIME, TWO_LEGS_PENALTIES};
use crate::rules_library::below;

/// A goal's chances' draws: a side's goals are 8 draws' (`goals`).
const GOAL_DRAWS: usize = 8;

/// A goal draw's bound: a side's mean in eighths of a goal against it.
const GOAL_BOUND: u32 = 64;

/// A side's mean's cap, in eighths (`63`).
const MEAN_CAP: u32 = 63;

/// The weights' ratio's scale (`r`: 0 to 64).
const RATIO_SCALE: u32 = 64;

/// A side's least mean, in eighths (`4`).
const MEAN_BASE: u32 = 4;

/// The home bonus, in eighths (`2`).
const HOME_BONUS: u32 = 2;

/// The ratio's share of a side's mean (`r / 2`).
const RATIO_SHARE: u32 = 2;

/// A side's least mean under the half-goals rules (`2`).
const HALF_MEAN_BASE: u32 = 2;

/// The ratio's share under the half-goals rules (`r / 4`).
const HALF_RATIO_SHARE: u32 = 4;

/// The home bonus under the half-goals rules (`1`).
const HALF_HOME_BONUS: u32 = 1;

/// Extra time's goals: a match's, divided (`/ 3`).
const EXTRA_TIME_SHARE: u32 = 3;

/// A shoot-out's draw bound (`below(100)`).
const SHOOT_OUT_BOUND: u32 = 100;

/// A shoot-out won by the first club below this draw (`< 50`).
const SHOOT_OUT_EVEN: u32 = 50;

/// A won game's points.
const WIN_POINTS: i32 = 3;

/// A group record key's goal difference's weight (`gd * 100`).
const DIFFERENCE_WEIGHT: i32 = 100;

/// A group record key's points' weight (`pt * 10000`).
const POINTS_WEIGHT: i32 = 10_000;

/// The group places routed at most (`R[12..15]`).
const ROUTED_PLACES: usize = 4;

/// The months of a year.
const MONTHS: u8 = 12;

/// August: the first month of a run, its last earlier one in the year after (`R[9] < 8`).
const AUGUST: u8 = 8;

/// A month's days in a contest's calendar (`* 8`).
const MONTH_STEPS: u8 = 8;

/// A side's goals: 8 draws below 64, each a goal under `mean` eighths (`goals`).
fn goals(rng: &mut u32, mean: u32) -> u32 {
    let mut count = 0;
    for _ in 0..GOAL_DRAWS {
        if below(rng, GOAL_BOUND) < mean {
            count += 1;
        }
    }
    count
}

impl Conti {
    /// A match of `home` against `away` (`match`): each side's goals by the weights' ratio, the
    /// home bonus unless `neutral`; half the goals under [`RULES_HALF_GOALS`].
    fn play_match(&mut self, home: u16, away: u16, neutral: bool) -> (u32, u32) {
        let (home_weight, away_weight) = (weight(&self.input, home), weight(&self.input, away));
        let ratio = home_weight * RATIO_SCALE / (home_weight + away_weight);
        let (home_mean, away_mean) = if self.edition.rules & RULES_HALF_GOALS != 0 {
            (
                HALF_MEAN_BASE
                    + ratio / HALF_RATIO_SHARE
                    + if neutral { 0 } else { HALF_HOME_BONUS },
                HALF_MEAN_BASE + (RATIO_SCALE - ratio) / HALF_RATIO_SHARE,
            )
        } else {
            (
                MEAN_BASE + ratio / RATIO_SHARE + if neutral { 0 } else { HOME_BONUS },
                MEAN_BASE + (RATIO_SCALE - ratio) / RATIO_SHARE,
            )
        };
        let home_goals = goals(&mut self.work.rng, home_mean.min(MEAN_CAP));
        let away_goals = goals(&mut self.work.rng, away_mean.min(MEAN_CAP));
        (home_goals, away_goals)
    }

    /// A tie of `a` against `b`, `b` at home in a second leg (`tie`): whether `a` goes through.
    /// Level: penalties; extra time then penalties; away goals then penalties; away goals, then
    /// extra time (no away goals in it), then penalties.
    fn play_tie(&mut self, (a, b): (u16, u16), spec: &ContinentalRound) -> bool {
        let (mut a_goals, mut b_goals) = (0, 0);
        let (mut a_away, mut b_away) = (0, 0);
        if spec.legs == TWO_LEGS {
            let (x, y) = self.play_match(a, b, false);
            a_goals += x;
            b_goals += y;
            b_away = y;
            let (x, y) = self.play_match(b, a, false);
            b_goals += x;
            a_goals += y;
            a_away = y;
        } else {
            let (x, y) = self.play_match(a, b, spec.neutral);
            a_goals += x;
            b_goals += y;
        }
        if a_goals != b_goals {
            return a_goals > b_goals;
        }
        let away_goals = matches!(
            spec.level,
            TieLevel::AwayGoals | TieLevel::AwayGoalsExtraTime
        );
        if away_goals && spec.legs == TWO_LEGS && a_away != b_away {
            return a_away > b_away;
        }
        if matches!(
            spec.level,
            TieLevel::ExtraTime | TieLevel::AwayGoalsExtraTime
        ) {
            let (x, y) = self.play_match(a, b, true);
            let (x, y) = (x / EXTRA_TIME_SHARE, y / EXTRA_TIME_SHARE);
            if x != y {
                return x > y;
            }
        }
        below(&mut self.work.rng, SHOOT_OUT_BOUND) < SHOOT_OUT_EVEN
    }

    /// Club `club` reached round `round` of cup `cup` (`reached`).
    pub(super) fn reached(&mut self, club: u16, (cup, round): (usize, usize)) {
        if let Some(index) = usize::from(club).checked_sub(1) {
            self.output.last[index] = round_byte(cup, round);
        }
    }

    /// Club `club` won its cup (`out_of[club - 1] = 1`). Faithful to the original: club 0's
    /// byte is the one before, the last club's last round.
    fn crowned(&mut self, club: u16) {
        match usize::from(club).checked_sub(1) {
            Some(index) => self.output.out_of[index] = 1,
            None => self.output.last[CLUBS - 1] = 1,
        }
    }

    /// A group of the drawn places from `base`, of `size` clubs, of `grounds` round robins
    /// (`group`): its places by points, goal difference, goals, weight (the drawn order
    /// last), and their record keys.
    fn play_group(
        &mut self,
        base: usize,
        size: usize,
        grounds: u8,
    ) -> ([usize; GROUP_TABLE], [i32; GROUP_TABLE]) {
        let mut won = [0i32; GROUP_TABLE];
        let mut difference = [0i32; GROUP_TABLE];
        let mut scored = [0i32; GROUP_TABLE];
        for leg in 0..grounds {
            for first in 0..size {
                for second in first + 1..size {
                    let (home, away) = if leg == 0 {
                        (first, second)
                    } else {
                        (second, first)
                    };
                    let (home_club, away_club) = (
                        self.work.drawn[base + home].club,
                        self.work.drawn[base + away].club,
                    );
                    if home_club == 0 || away_club == 0 {
                        continue;
                    }
                    let (x, y) = self.play_match(home_club, away_club, false);
                    let (x, y) = (
                        i32::try_from(x).unwrap_or_default(),
                        i32::try_from(y).unwrap_or_default(),
                    );
                    scored[home] += x;
                    scored[away] += y;
                    difference[home] += x - y;
                    difference[away] += y - x;
                    match x.cmp(&y) {
                        std::cmp::Ordering::Greater => won[home] += WIN_POINTS,
                        std::cmp::Ordering::Less => won[away] += WIN_POINTS,
                        std::cmp::Ordering::Equal => {
                            won[home] += 1;
                            won[away] += 1;
                        }
                    }
                }
            }
        }
        let mut places: [usize; GROUP_TABLE] = std::array::from_fn(|index| index);
        for index in 1..size {
            let moving = places[index];
            let mut at = index;
            while at > 0 {
                let other = places[at - 1];
                let ahead = (won[moving], difference[moving], scored[moving])
                    .cmp(&(won[other], difference[other], scored[other]))
                    .then_with(|| {
                        weight(&self.input, self.work.drawn[base + moving].club)
                            .cmp(&weight(&self.input, self.work.drawn[base + other].club))
                    });
                if ahead.is_le() {
                    break;
                }
                places[at] = other;
                at -= 1;
            }
            places[at] = moving;
        }
        let mut keys = [0i32; GROUP_TABLE];
        for (key, &place) in keys.iter_mut().zip(&places).take(size) {
            *key =
                difference[place] * DIFFERENCE_WEIGHT + scored[place] + won[place] * POINTS_WEIGHT;
        }
        (places, keys)
    }

    /// The career club's result of round `round` of cup `cup` (`forced`), none yet.
    pub(super) fn forced(&self, cup: usize, round: usize) -> Option<u8> {
        self.edition.results[..usize::from(self.edition.results_count).min(super::RESULTS)]
            .iter()
            .find(|result| usize::from(result.cup) == cup && usize::from(result.round) == round)
            .map(|result| result.value)
    }

    /// Round `round` of cup `cup` played (`ct_round`). Whether the run stops: the round is the
    /// career club's next game, its segment set (`stop`: the run stops there; `live`: the cup
    /// whose game contest the club is alive in).
    pub(super) fn play_round(
        &mut self,
        cups: &ContinentalCups,
        (cup, round): (usize, usize),
        (stop, live): (bool, Option<usize>),
    ) -> bool {
        let spec = round_spec(cups, cup, round);
        let mut count = usize::from(self.work.counts[cup][round]);
        if count == 0 {
            return false;
        }
        let field = usize::from(spec.field);
        let knockout = spec.kind == RoundKind::Knockout;
        if knockout && field != 0 && 2 * count <= field {
            // (no more than the winners' places: all go through)
            for index in 0..count {
                let slot = self.work.entrants[cup][round][index];
                self.reached(slot.club, (cup, round));
                self.route(cups, cup, spec.winners, slot.club, own_rank(slot.side));
            }
            if spec.winners == Route::Champion && count == 1 {
                // (a final with one club: the Intercontinental with no UEFA holder)
                let club = self.work.entrants[cup][round][0].club;
                self.output.winner[cup] = club;
                self.crowned(club);
            }
            self.output.entrants_count[cup][round] = u8::try_from(count).unwrap_or(u8::MAX);
            return false;
        }
        if knockout && field != 0 && count < field {
            // (fewer clubs than the round's places: the best ranked go through without
            // playing, so the next round still gets its size)
            let rules = self.edition.rules;
            sort_by_points(
                &mut self.work.entrants[cup][round][..count],
                &self.input,
                rules,
            );
            let byes = field - count;
            for index in 0..byes {
                let slot = self.work.entrants[cup][round][index];
                self.reached(slot.club, (cup, round));
                self.route(cups, cup, spec.winners, slot.club, own_rank(slot.side));
            }
            self.work.entrants[cup][round].copy_within(byes..count, 0);
            count -= byes;
            self.work.counts[cup][round] = u8::try_from(count).unwrap_or(u8::MAX);
        }
        while knockout && field != 0 && count > field {
            // (more clubs than places, a forced test place in a holders' final: the weakest
            // out, never the career club)
            let entrants = &self.work.entrants[cup][round][..count];
            let mut weakest: Option<usize> = None;
            for (index, slot) in entrants.iter().enumerate() {
                if slot.club != self.input.manager
                    && weakest.is_none_or(|weakest| {
                        points(&self.input, self.edition.rules, slot.club)
                            < points(&self.input, self.edition.rules, entrants[weakest].club)
                    })
                {
                    weakest = Some(index);
                }
            }
            let Some(weakest) = weakest else {
                break;
            };
            self.work.entrants[cup][round].copy_within(weakest + 1..count, weakest);
            count -= 1;
            self.work.counts[cup][round] = u8::try_from(count).unwrap_or(u8::MAX);
        }
        if knockout {
            self.draw_knockout((cup, round), spec);
        } else {
            self.draw_groups(cups, (cup, round), spec);
            count = usize::from(spec.groups) * usize::from(spec.group_size);
        }
        self.output.entrants_count[cup][round] = u8::try_from(count).unwrap_or(u8::MAX);
        for index in 0..count {
            let club = self.work.drawn[index].club;
            self.output.entrants[cup][round][index] = club;
            if club != 0 {
                self.reached(club, (cup, round));
            }
        }
        if spec.main {
            self.write_list(cups, cup, spec, count);
        }
        let manager = self.input.manager;
        let position = if manager == 0 {
            None
        } else {
            (0..count)
                .rev()
                .find(|&index| self.work.drawn[index].club == manager)
        };
        let mut forced = None;
        if let Some(position) = position {
            forced = self.forced(cup, round);
            if forced.is_none()
                && stop
                && (spec.main || knockout)
                && live.is_none_or(|live| live == cup)
            {
                // (a group stage before the main round: simulated. While the club is alive in a
                // cup's game contest, another cup's round is simulated here, not its next game)
                let segment = self.segment(spec, (cup, round), (position, count), live);
                self.last_segment = (segment.cup, segment.round);
                self.segment = Some(segment);
                return true;
            }
        }
        if knockout {
            self.play_ties(cups, (cup, round), spec, (count, position, forced));
        } else {
            self.play_groups(cups, (cup, round), spec, (position, forced));
        }
        false
    }

    /// Cup `cup`'s contest list from the drawn places, as far as its main round's places
    /// (`ct_round`'s `CT_LP`): each club's team word, [`NO_CLUB`] none.
    fn write_list(
        &mut self,
        cups: &ContinentalCups,
        cup: usize,
        spec: &ContinentalRound,
        count: usize,
    ) {
        let Some(list) = self.lists[cup].as_mut() else {
            return;
        };
        let places = if spec.kind == RoundKind::Groups {
            usize::from(spec.groups) * usize::from(spec.group_size)
        } else {
            count
        };
        let places = places.min(list_size(cups, cup)).min(LIST_ROOM);
        for (word, drawn) in list.iter_mut().zip(&self.work.drawn).take(places) {
            *word = if drawn.club == 0 {
                NO_CLUB
            } else {
                record(&self.input, drawn.club).id
            };
        }
    }

    /// The career club's next game, in round `round` of cup `cup` at drawn place `position` of
    /// `count` (`CT_SEG`).
    fn segment(
        &self,
        spec: &ContinentalRound,
        (cup, round): (usize, usize),
        (position, count): (usize, usize),
        live: Option<usize>,
    ) -> Segment {
        let legs = game_round_byte(spec);
        let month = game_month(spec.month);
        let id = |club: u16| record(&self.input, club).id;
        let (clubs, position) = match spec.kind {
            RoundKind::Knockout => {
                let first = position & !1;
                (
                    vec![
                        id(self.work.drawn[first].club),
                        id(self.work.drawn[first + 1].club),
                    ],
                    position & 1,
                )
            }
            RoundKind::Groups => (
                self.work.drawn[..count.min(SEGMENT_CLUBS)]
                    .iter()
                    .map(|slot| {
                        if slot.club == 0 {
                            NO_CLUB
                        } else {
                            id(slot.club)
                        }
                    })
                    .collect(),
                position,
            ),
        };
        Segment {
            cup: u8::try_from(cup).unwrap_or(u8::MAX),
            round: u8::try_from(round).unwrap_or(u8::MAX),
            kind: spec.kind,
            main: spec.main,
            live: live == Some(cup),
            legs,
            level: spec.level,
            month,
            position: u8::try_from(position).unwrap_or(u8::MAX),
            clubs,
        }
    }

    /// A knockout round's ties, `2i` against `2i + 1` (`ct_round`'s knockout): the career
    /// club's as it played it; the winners and losers along their routes, an odd one through.
    fn play_ties(
        &mut self,
        cups: &ContinentalCups,
        (cup, round): (usize, usize),
        spec: &ContinentalRound,
        (count, position, forced): (usize, Option<usize>, Option<u8>),
    ) {
        let mut index = 0;
        while index + 1 < count {
            let (a, b) = (self.work.drawn[index].club, self.work.drawn[index + 1].club);
            let mut won = u8::from(self.play_tie((a, b), spec));
            if let Some(forced) = forced
                && (position == Some(index) || position == Some(index + 1))
            {
                // (the career club's tie: as played)
                won = if position == Some(index) {
                    forced
                } else {
                    u8::from(forced == 0)
                };
            }
            self.output.results[cup][round][index] = won;
            let (winner, loser) = if won != 0 { (a, b) } else { (b, a) };
            if spec.winners == Route::Champion {
                self.output.winner[cup] = winner;
                self.output.second[cup] = loser;
                self.crowned(winner);
            } else {
                let side =
                    self.work.drawn[if won != 0 { index } else { index + 1 }].side & RANK_MASK;
                let rank = if side == 0 {
                    index / 2 + 1
                } else {
                    usize::from(side)
                };
                self.route(cups, cup, spec.winners, winner, rank);
            }
            self.route(cups, cup, spec.losers, loser, index / 2 + 1);
            index += 2;
        }
        if count % 2 == 1 {
            // (an odd one goes through)
            let club = self.work.drawn[count - 1].club;
            self.route(cups, cup, spec.winners, club, usize::from(NO_RANK));
        }
    }

    /// A group stage's groups played (`ct_round`'s groups): the career club's place as it
    /// played it; each place's clubs, ranked across the groups by record, along their routes
    /// (a league stage's top places into its round), their groups in the via byte.
    fn play_groups(
        &mut self,
        cups: &ContinentalCups,
        (cup, round): (usize, usize),
        spec: &ContinentalRound,
        (position, forced): (Option<usize>, Option<u8>),
    ) {
        let (groups, size) = (usize::from(spec.groups), usize::from(spec.group_size));
        let mut by_place = [[0u16; GROUP_TABLE]; GROUP_TABLE];
        let mut keys = [[0i32; GROUP_TABLE]; GROUP_TABLE];
        for group in 0..groups {
            let (mut places, group_keys) = self.play_group(group * size, size, spec.grounds);
            if let (Some(position), Some(forced)) = (position, forced)
                && forced > 0
                && usize::from(forced) <= size
                && position / size == group
            {
                // (the career club's place, as played)
                let local = position - group * size;
                let at = places[..size]
                    .iter()
                    .position(|&place| place == local)
                    .unwrap_or(size);
                places.swap(at, usize::from(forced) - 1);
            }
            for place in 0..size {
                by_place[place][group] = self.work.drawn[group * size + places[place]].club;
                keys[place][group] = group_keys[place];
                self.output.results[cup][round][group * size + places[place]] =
                    u8::try_from(place + 1).unwrap_or(u8::MAX);
            }
        }
        for place in 0..size {
            let to = if spec.league_stage != 0 {
                if place < usize::from(spec.league_stage) {
                    spec.league_stage_to
                } else {
                    Route::Out
                }
            } else if place < ROUTED_PLACES {
                spec.places[place]
            } else {
                Route::Out
            };
            if to == Route::Out {
                continue;
            }
            let mut order: [usize; GROUP_TABLE] = std::array::from_fn(|index| index);
            for index in 1..groups {
                let moving = order[index];
                let mut at = index;
                while at > 0 && keys[place][order[at - 1]] < keys[place][moving] {
                    order[at] = order[at - 1];
                    at -= 1;
                }
                order[at] = moving;
            }
            for (rank, &group) in order[..groups].iter().enumerate() {
                if usize::from(spec.limited_place) == place + 1
                    && rank >= usize::from(spec.limited_count)
                {
                    // (only the best of this place)
                    continue;
                }
                let key = if spec.league_stage != 0 {
                    place + 1
                } else {
                    place * groups + rank + 1
                };
                self.route(cups, cup, to, by_place[place][group], key);
                if let Route::Round {
                    cup: to_cup,
                    round: to_round,
                } = to
                {
                    let (to_cup, to_round) = (usize::from(to_cup), usize::from(to_round));
                    if let Some(last) =
                        usize::from(self.work.counts[to_cup][to_round]).checked_sub(1)
                    {
                        // (the group in the via byte: fixed ties)
                        self.work.entrants[to_cup][to_round][last].via =
                            1 | u8::try_from(group + 1).unwrap_or(u8::MAX) << 1;
                    }
                }
            }
        }
    }
}

/// The game's round byte of round `spec` (`CT_SEG.legs`, conti_season.c `round_byte`): two legs,
/// extra time after the second when its level has it ([`TWO_LEGS_EXTRA_TIME`]) or not
/// ([`TWO_LEGS_PENALTIES`]), else one game ([`ONE_MATCH_EXTRA_TIME`]).
#[must_use]
pub fn game_round_byte(spec: &ContinentalRound) -> u8 {
    if spec.legs == TWO_LEGS {
        if matches!(
            spec.level,
            TieLevel::ExtraTime | TieLevel::AwayGoalsExtraTime
        ) {
            TWO_LEGS_EXTRA_TIME
        } else {
            TWO_LEGS_PENALTIES
        }
    } else {
        ONE_MATCH_EXTRA_TIME
    }
}

/// Month `month` (1 January) as a contest's weeks: eighths of a month from January, a season's
/// January to July the next year's (`CT_SEG.month`, conti_season.c `month`).
#[must_use]
pub const fn game_month(month: u8) -> u8 {
    let carried = if month < AUGUST { MONTHS } else { 0 };
    month
        .wrapping_sub(1)
        .wrapping_add(carried)
        .wrapping_mul(MONTH_STEPS)
}

/// The byte of round `round` of cup `cup` (`cup << 4 | round`).
fn round_byte(cup: usize, round: usize) -> u8 {
    u8::try_from(cup << super::CUP_SHIFT | round).unwrap_or(u8::MAX)
}

/// A club's own rank key from its side, [`NO_RANK`] for none.
fn own_rank(side: u8) -> usize {
    match side & RANK_MASK {
        0 => usize::from(NO_RANK),
        rank => usize::from(rank),
    }
}

/// Cup `cup`'s contest list's places (`lp_size`): its first main round's, a group stage's
/// clubs else its field, at most [`LIST_ROOM`].
pub(super) fn list_size(cups: &ContinentalCups, cup: usize) -> usize {
    (0..rounds_of(cups, cup))
        .map(|round| round_spec(cups, cup, round))
        .find(|spec| spec.main)
        .map_or(0, |spec| {
            let places = match spec.kind {
                RoundKind::Groups => usize::from(spec.groups) * usize::from(spec.group_size),
                RoundKind::Knockout => usize::from(spec.field),
            };
            places.min(LIST_ROOM)
        })
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::Draw;

    use super::*;
    use crate::conti::fixture::{cups, engine, knockout};
    use crate::conti::{EditionResult, Slot};

    /// Round `round` of cup `cup` entered by `clubs`, from no route.
    fn entered(conti: &mut Conti, (cup, round): (usize, usize), clubs: &[u16]) {
        for (slot, &club) in conti.work.entrants[cup][round].iter_mut().zip(clubs) {
            *slot = Slot {
                club,
                via: 0,
                side: 0,
            };
        }
        conti.work.counts[cup][round] = u8::try_from(clubs.len()).expect("64 clubs");
    }

    /// Round `round` of cup `cup`'s entrants' clubs.
    fn entrants(conti: &Conti, cup: usize, round: usize) -> Vec<u16> {
        let count = usize::from(conti.work.counts[cup][round]);
        conti.work.entrants[cup][round][..count]
            .iter()
            .map(|slot| slot.club)
            .collect()
    }

    #[test]
    fn a_side_s_goals_are_its_draws_under_its_mean() {
        let mut rng = 5;
        assert_eq!(goals(&mut rng, 0), 0);
        let mut expected = 5;
        for _ in 0..GOAL_DRAWS {
            below(&mut expected, GOAL_BOUND);
        }
        assert_eq!(rng, expected, "8 draws");
        assert_eq!(goals(&mut rng, GOAL_BOUND), 8);
    }

    #[test]
    fn a_match_s_means_are_the_weights_ratio_s_and_the_home_bonus() {
        let mut conti = engine();
        conti.work.rng = 99;
        conti.edition.rules = RULES_HALF_GOALS;
        let result = conti.play_match(1, 5, false);
        let mut rng = 99;
        let expected = (goals(&mut rng, 2 + 32 / 4 + 1), goals(&mut rng, 2 + 32 / 4));
        assert_eq!(
            (result, conti.work.rng),
            (expected, rng),
            "equal weights, half goals"
        );
        conti.edition.rules = 0;
        conti.work.rng = 99;
        let result = conti.play_match(1, 5, true);
        let mut rng = 99;
        let expected = (goals(&mut rng, 4 + 32 / 2), goals(&mut rng, 4 + 32 / 2));
        assert_eq!(result, expected, "neutral: no bonus");
    }

    #[test]
    fn a_one_game_tie_is_its_score_else_a_shoot_out() {
        for seed in 1..40 {
            let mut conti = engine();
            conti.work.rng = seed;
            let spec = ContinentalRound {
                legs: 1,
                level: TieLevel::Penalties,
                ..knockout(9, Draw::Order, 0, Route::Out)
            };
            let mut played = conti.clone();
            let (x, y) = played.play_match(1, 5, false);
            let expected = if x == y {
                below(&mut played.work.rng, SHOOT_OUT_BOUND) < SHOOT_OUT_EVEN
            } else {
                x > y
            };
            assert_eq!(conti.play_tie((1, 5), &spec), expected, "seed {seed}");
            assert_eq!(conti.work.rng, played.work.rng);
        }
    }

    #[test]
    fn a_two_legged_tie_is_its_aggregate_then_its_away_goals() {
        for seed in 1..40 {
            let mut conti = engine();
            conti.work.rng = seed;
            let spec = knockout(9, Draw::Order, 0, Route::Out);
            let mut played = conti.clone();
            let (a_home, b_away) = played.play_match(1, 5, false);
            let (b_home, a_away) = played.play_match(5, 1, false);
            let (a, b) = (a_home + a_away, b_home + b_away);
            let expected = if a != b {
                a > b
            } else if a_away != b_away {
                a_away > b_away
            } else {
                below(&mut played.work.rng, SHOOT_OUT_BOUND) < SHOOT_OUT_EVEN
            };
            assert_eq!(conti.play_tie((1, 5), &spec), expected, "seed {seed}");
            assert_eq!(conti.work.rng, played.work.rng);
        }
    }

    #[test]
    fn a_club_reached_a_round_and_club_zero_s_crown_is_the_last_club_s_byte() {
        let mut conti = engine();
        conti.reached(3, (2, 5));
        conti.reached(0, (2, 5));
        assert_eq!(conti.output.last[2], 0x25);
        conti.crowned(3);
        conti.crowned(0);
        assert_eq!(conti.output.out_of[2], 1);
        assert_eq!(
            conti.output.last[CLUBS - 1],
            1,
            "Faithful: the byte before out_of"
        );
    }

    #[test]
    fn a_group_s_places_go_by_points_their_keys_descending() {
        let mut conti = engine();
        conti.work.rng = 21;
        for (place, club) in conti.work.drawn.iter_mut().zip([1, 5, 9, 2]) {
            place.club = club;
        }
        let (places, keys) = conti.play_group(0, 4, 2);
        let mut sorted = places[..4].to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, vec![0, 1, 2, 3]);
        assert!(
            keys[..4].windows(2).all(|pair| pair[0] >= pair[1]),
            "{keys:?}"
        );
    }

    #[test]
    fn the_career_club_s_result_of_a_round_is_its_kept_one() {
        let mut conti = engine();
        conti.edition.results[0] = EditionResult {
            cup: 1,
            round: 0,
            value: 2,
        };
        assert_eq!(conti.forced(1, 0), None, "none kept");
        conti.edition.results_count = 1;
        assert_eq!(conti.forced(1, 0), Some(2));
        assert_eq!(conti.forced(1, 1), None);
    }

    #[test]
    fn a_round_of_no_more_clubs_than_its_winners_places_puts_them_all_through() {
        let cups = cups();
        let mut conti = engine();
        conti.output.last.fill(crate::conti::NO_ROUND);
        entered(&mut conti, (0, 0), &[1, 5, 2]);
        assert!(!conti.play_round(&cups, (0, 0), (true, None)));
        assert_eq!(entrants(&conti, 0, 1), vec![1, 5, 2]);
        assert_eq!(conti.output.entrants_count[0][0], 3);
        assert_eq!(conti.output.last[0], 0x00);
    }

    #[test]
    fn a_round_short_of_its_field_gives_its_best_byes() {
        let cups = cups();
        let mut conti = engine();
        entered(&mut conti, (0, 0), &[3, 1, 5, 2, 6]);
        conti.play_round(&cups, (0, 0), (false, None));
        let through = entrants(&conti, 0, 1);
        assert_eq!(through[..3], [1, 5, 2], "8 places: 3 byes by points");
        assert_eq!(conti.output.entrants_count[0][0], 2, "the other two play");
    }

    #[test]
    fn the_career_club_s_unplayed_game_stops_a_run() {
        let cups = cups();
        let mut conti = engine();
        conti.input.manager = 2;
        entered(&mut conti, (0, 1), &[1, 2, 5, 6]);
        assert!(conti.play_round(&cups, (0, 1), (true, None)));
        let segment = conti.segment.clone().expect("a segment");
        assert_eq!(
            (segment.cup, segment.round, segment.kind),
            (0, 1, RoundKind::Knockout)
        );
        assert!(segment.main && !segment.live);
        assert_eq!(
            segment.clubs,
            vec![conti.input.clubs[0].id, conti.input.clubs[1].id]
        );
        assert_eq!(segment.position, 1);
        assert!(
            !conti.play_round(&cups, (0, 1), (false, None)),
            "not stopping: played"
        );
        assert!(
            !conti.play_round(&cups, (0, 1), (true, Some(1))),
            "another cup alive"
        );
    }

    #[test]
    fn a_main_round_writes_its_contest_list() {
        let cups = cups();
        let mut conti = engine();
        conti.lists[0] = Some([7; LIST_ROOM]);
        entered(&mut conti, (0, 1), &[1, 2, 5, 6]);
        conti.play_round(&cups, (0, 1), (false, None));
        let list = conti.lists[0].expect("a list");
        let ids: Vec<u16> = [1, 2, 5, 6]
            .iter()
            .map(|&club| conti.input.clubs[club - 1].id)
            .collect();
        assert_eq!(list[..4], ids[..]);
        assert_eq!(list[4], 7, "past its places: as it was");
    }

    #[test]
    fn a_segment_s_round_byte_and_month_are_the_game_s() {
        let conti = engine();
        let spec = ContinentalRound {
            level: TieLevel::ExtraTime,
            ..knockout(2, Draw::Order, 0, Route::Out)
        };
        let segment = conti.segment(&spec, (0, 0), (3, 4), None);
        assert_eq!(
            (segment.legs, segment.month, segment.position),
            (TWO_LEGS_EXTRA_TIME, 104, 1)
        );
        let spec = ContinentalRound {
            legs: 1,
            ..knockout(9, Draw::Order, 0, Route::Out)
        };
        assert_eq!(
            conti.segment(&spec, (0, 0), (0, 2), None).legs,
            ONE_MATCH_EXTRA_TIME
        );
        assert_eq!(conti.segment(&spec, (0, 0), (0, 2), None).month, 64);
        let spec = knockout(9, Draw::Order, 0, Route::Out);
        assert_eq!(
            conti.segment(&spec, (0, 0), (0, 2), None).legs,
            TWO_LEGS_PENALTIES
        );
    }

    #[test]
    fn a_final_s_winner_and_runner_up_and_the_career_club_s_tie_as_played() {
        let cups = cups();
        let mut conti = engine();
        conti.work.drawn[..2].copy_from_slice(&[1, 5].map(|club| Slot {
            club,
            via: 0,
            side: 0,
        }));
        conti.play_ties(
            &cups,
            (0, 1),
            &cups.cups[0].rounds[1],
            (2, Some(1), Some(1)),
        );
        assert_eq!((conti.output.winner[0], conti.output.second[0]), (5, 1));
        assert_eq!(
            conti.output.results[0][1][0], 0,
            "the second club went through"
        );
        assert_eq!(conti.output.out_of[4], 1);
    }

    #[test]
    fn a_group_s_places_go_along_their_routes_their_group_in_the_via_byte() {
        let cups = cups();
        let mut conti = engine();
        conti.work.rng = 8;
        for (place, club) in conti.work.drawn.iter_mut().zip([1, 5, 9, 2]) {
            place.club = club;
        }
        conti.play_groups(&cups, (1, 0), &cups.cups[1].rounds[0], (Some(0), Some(1)));
        let through = entrants(&conti, 1, 1);
        assert_eq!(through.len(), 2, "the two group winners");
        assert!(through.contains(&1), "the career club first, as played");
        let groups: Vec<u8> = conti.work.entrants[1][1][..2]
            .iter()
            .map(|slot| slot.via >> 1)
            .collect();
        assert!(groups.contains(&1) && groups.contains(&2), "{groups:?}");
        assert_eq!(conti.output.results[1][0][0], 1);
    }

    #[test]
    fn a_round_s_byte_and_a_club_s_own_rank() {
        assert_eq!(round_byte(3, 2), 0x32);
        assert_eq!(own_rank(0x85), 5);
        assert_eq!(own_rank(0x80), usize::from(NO_RANK));
    }

    #[test]
    fn a_contest_list_s_places_are_its_first_main_round_s() {
        let cups = cups();
        assert_eq!(list_size(&cups, 0), 4, "a knockout's field");
        assert_eq!(list_size(&cups, 1), 4, "a group stage's clubs");
        assert_eq!(list_size(&cups, 5), 0);
    }
}
