//! A round's draw (upstream src/world_conti.c `sort_by_pts`, `shuffle`, `conflict`, `draw_ko`,
//! `clash`, `draw_groups`): a knockout round's pairs, a group stage's groups, into the drawn
//! places.

use openswos_world_rules_resource::{AssociationRule, ContinentalCups, ContinentalRound, Draw};

use super::access::RANK_MASK;
use super::{Conti, ENTRANTS, Input, Slot, points, record};
use crate::competition::rules_library::below;
use crate::world::continental_cups::GROUP_TABLE;

/// A slot's side bit: another cup's club (`D_CROSS`).
const OTHER_SIDE: u8 = 0x80;

/// The draws of a seeded half against the other while two clubs of one association meet
/// (`draw_ko`'s 50).
const PAIRING_DRAWS: usize = 50;

/// A group stage's draws while two clubs of one association meet, under the ranked rules
/// (`draw_groups`' 16).
const GROUP_DRAWS: usize = 16;

/// The groups a by-place draw counts (`D_PLACE`'s 32).
const PLACE_GROUPS: u8 = 32;

/// The region of an association of none (`0xFF`).
const NO_REGION: usize = 0xFF;

/// `slots` sorted by seeding points, the most first, stable (`sort_by_pts`).
pub(super) fn sort_by_points(slots: &mut [Slot], input: &Input, rules: u8) {
    for index in 1..slots.len() {
        let moving = slots[index];
        let key = points(input, rules, moving.club);
        let mut at = index;
        while at > 0 && key > points(input, rules, slots[at - 1].club) {
            slots[at] = slots[at - 1];
            at -= 1;
        }
        slots[at] = moving;
    }
}

/// `slots` sorted by rank key, the lowest first, stable.
fn sort_by_rank(slots: &mut [Slot]) {
    for index in 1..slots.len() {
        let moving = slots[index];
        let mut at = index;
        while at > 0 && slots[at - 1].side & RANK_MASK > moving.side & RANK_MASK {
            slots[at] = slots[at - 1];
            at -= 1;
        }
        slots[at] = moving;
    }
}

/// `slots` shuffled, from the last (`shuffle`).
fn shuffle(slots: &mut [Slot], rng: &mut u32) {
    for index in (1..slots.len()).rev() {
        let other = below(rng, u32::try_from(index + 1).unwrap_or(u32::MAX));
        slots.swap(index, usize::try_from(other).unwrap_or_default());
    }
}

/// Whether `a` and `b` may not meet under `rule` (`conflict`): one association's clubs, unless
/// either came through an earlier round under [`AssociationRule::NoVia`].
fn conflict(input: &Input, a: Slot, b: Slot, rule: AssociationRule) -> bool {
    match rule {
        AssociationRule::Any => false,
        AssociationRule::No | AssociationRule::NoVia => {
            record(input, a.club).association == record(input, b.club).association
                && !(rule == AssociationRule::NoVia && (a.via != 0 || b.via != 0))
        }
    }
}

impl Conti {
    /// Round `round` of cup `cup`'s pairs into the drawn places (`draw_ko`): `2i` against
    /// `2i + 1`, the second at home in the second leg.
    pub(super) fn draw_knockout(&mut self, (cup, round): (usize, usize), spec: &ContinentalRound) {
        let count = usize::from(self.work.counts[cup][round]);
        let mut slots = self.work.entrants[cup][round];
        let slots = &mut slots[..count];
        match spec.draw {
            Draw::Place => {
                if self.draw_by_place(slots) {
                    return;
                }
            }
            Draw::Slot => {
                sort_by_rank(slots);
                self.work.drawn[..count].copy_from_slice(slots);
                return;
            }
            Draw::Order | Draw::Bracket => {
                self.work.drawn[..count].copy_from_slice(slots);
                return;
            }
            Draw::SamePairs => {
                self.draw_same_pairs(slots);
                return;
            }
            Draw::Cross => {
                self.draw_cross(slots);
                return;
            }
            Draw::Pots2 | Draw::Seed12 | Draw::Groups => {}
        }
        // D_POTS2 / D_SEED12: the seeded half (D_SEED12: this cup's group winners, rank keys
        // 1..; else by ranking) against the other half, drawn; the seeded club at home in the
        // second leg (listed second).
        if spec.draw == Draw::Seed12 {
            sort_by_rank(slots);
        } else {
            sort_by_points(slots, &self.input, self.edition.rules);
        }
        let half = count / 2;
        for draw in 0..PAIRING_DRAWS {
            let mut low = [Slot::default(); ENTRANTS];
            low[..count - half].copy_from_slice(&slots[half..]);
            shuffle(&mut low[..count - half], &mut self.work.rng);
            let clashing =
                (0..half).any(|index| conflict(&self.input, slots[index], low[index], spec.rule));
            if !clashing || draw == PAIRING_DRAWS - 1 {
                // Faithful to the original: of an odd count the last drawn place keeps an
                // earlier draw's club.
                for index in 0..half {
                    self.work.drawn[2 * index] = low[index];
                    self.work.drawn[2 * index + 1] = slots[index];
                }
                return;
            }
        }
    }

    /// A by-place draw (`D_PLACE`: ACLE's round of 16): in each group (region) 1 against the
    /// last, 2 against the last but one..., the better placed at home in the second leg; the
    /// group in the via byte. Whether it placed every club (else the pots' draw follows).
    fn draw_by_place(&mut self, slots: &[Slot]) -> bool {
        let count = slots.len();
        let mut placed = 0;
        let mut group = 1;
        while group < PLACE_GROUPS && placed < count {
            let in_group = slots.iter().filter(|slot| slot.via >> 1 == group).count();
            for place in 1..=in_group / 2 {
                let mut high = None;
                let mut low = None;
                for (index, slot) in slots.iter().enumerate() {
                    if slot.via >> 1 == group {
                        let rank = usize::from(slot.side & RANK_MASK);
                        if rank == place {
                            high = Some(index);
                        }
                        if rank == in_group + 1 - place {
                            low = Some(index);
                        }
                    }
                }
                let (Some(high), Some(low)) = (high, low) else {
                    continue;
                };
                self.work.drawn[placed] = slots[low];
                self.work.drawn[placed + 1] = slots[high];
                placed += 2;
            }
            group += 1;
        }
        placed == count
    }

    /// A same-association draw (`D_SAMEPAIRS`): shuffled, each club against the next of its
    /// association, the first drawn at home (listed second); one with no partner alone.
    fn draw_same_pairs(&mut self, slots: &mut [Slot]) {
        let count = slots.len();
        shuffle(slots, &mut self.work.rng);
        let mut used = [false; ENTRANTS];
        let mut placed = 0;
        for index in 0..count {
            if used[index] {
                continue;
            }
            used[index] = true;
            let association = record(&self.input, slots[index].club).association;
            let partner = (index + 1..count).find(|&other| {
                !used[other] && record(&self.input, slots[other].club).association == association
            });
            if let Some(partner) = partner {
                used[partner] = true;
                self.work.drawn[placed] = slots[partner];
                placed += 1;
            }
            self.work.drawn[placed] = slots[index];
            placed += 1;
        }
    }

    /// A fixed cross draw (`D_CROSS`): this cup's side ranked best to worst against the other
    /// cup's worst to best, the other's club at home first; of one cup's group places (OFC) a
    /// group's first against the next group's second.
    fn draw_cross(&mut self, slots: &[Slot]) {
        let (mut own, mut other): (Vec<Slot>, Vec<Slot>) =
            slots.iter().partition(|slot| slot.side & OTHER_SIDE == 0);
        sort_by_rank(&mut own);
        sort_by_rank(&mut other);
        let mut placed = 0;
        if other.is_empty() {
            let groups = own.len() / 2;
            for first in &own {
                if usize::from(first.side & RANK_MASK) > groups {
                    continue;
                }
                let group = i32::from(first.via >> 1) - 1;
                // Faithful to the original but for a division by no groups (upstream's
                // crash): no partner then.
                let next = (group + 1).checked_rem(i32::try_from(groups).unwrap_or(i32::MAX));
                for second in &own {
                    // (upstream writes past its table: ours stops at its end)
                    if usize::from(second.side & RANK_MASK) > groups
                        && Some(i32::from(second.via >> 1) - 1) == next
                        && placed + 2 <= ENTRANTS
                    {
                        self.work.drawn[placed] = *second;
                        self.work.drawn[placed + 1] = *first;
                        placed += 2;
                    }
                }
            }
            return;
        }
        for (own, other) in own.iter().zip(other.iter().rev()) {
            self.work.drawn[placed] = *other;
            self.work.drawn[placed + 1] = *own;
            placed += 2;
        }
    }

    /// Whether two clubs of one group of the drawn places may not meet (`clash`).
    fn clash(&self, groups: usize, size: usize, rule: AssociationRule) -> bool {
        let drawn = &self.work.drawn;
        (0..groups).any(|group| {
            (1..size).any(|place| {
                (0..place).any(|earlier| {
                    let (a, b) = (drawn[group * size + place], drawn[group * size + earlier]);
                    a.club != 0 && b.club != 0 && conflict(&self.input, b, a, rule)
                })
            })
        })
    }

    /// Round `round` of cup `cup`'s groups into the drawn places (`draw_groups`): group `g` the
    /// places from `g × size`. Its clubs direct first, those come through after; the weakest
    /// out past its places, the best ranked clubs in no cup in to fill them (unless the round
    /// says none); a league stage by region, else pots of a group each by ranking, the holder
    /// first in group A.
    pub(super) fn draw_groups(
        &mut self,
        cups: &ContinentalCups,
        (cup, round): (usize, usize),
        spec: &ContinentalRound,
    ) {
        let count = usize::from(self.work.counts[cup][round]);
        let (groups, size) = (usize::from(spec.groups), usize::from(spec.group_size));
        let entrants = &self.work.entrants[cup][round][..count];
        let mut slots: Vec<Slot> = entrants
            .iter()
            .filter(|slot| slot.via == 0)
            .chain(entrants.iter().filter(|slot| slot.via != 0))
            .copied()
            .collect();
        let places = groups * size;
        while slots.len() > places {
            // (more clubs than places, a forced test place: the weakest out)
            let mut weakest: Option<usize> = None;
            for (index, slot) in slots.iter().enumerate() {
                if slot.club != self.input.manager
                    && weakest.is_none_or(|weakest| {
                        points(&self.input, self.edition.rules, slot.club)
                            < points(&self.input, self.edition.rules, slots[weakest].club)
                    })
                {
                    weakest = Some(index);
                }
            }
            let Some(weakest) = weakest else {
                break;
            };
            slots.remove(weakest);
        }
        while slots.len() < places && !spec.no_fill {
            // (fewer, the world could not fill the rounds before: the best ranked club in no
            // cup, so the game's contest is full)
            let best = self.best_free(cups, cup, |_| true);
            if best == 0 {
                break;
            }
            self.work.taken[usize::from(best)] = true;
            self.reached(best, (cup, round));
            slots.push(Slot {
                club: best,
                via: 0,
                side: 0,
            });
        }
        if spec.league_stage != 0 {
            self.draw_regions(cups, &mut slots, groups, size);
            return;
        }
        let direct = slots.iter().take_while(|slot| slot.via == 0).count();
        sort_by_points(&mut slots[..direct], &self.input, self.edition.rules);
        let holder = self.holders.hold[cup].id;
        let holder_first = spec.holder_first && holder != 0;
        if holder_first
            && let Some(index) = slots[..direct]
                .iter()
                .position(|slot| record(&self.input, slot.club).id == holder)
        {
            let moving = slots.remove(index);
            slots.insert(0, moving);
        }
        let draws = if self.edition.rules & super::RULES_RANKED != 0 {
            GROUP_DRAWS
        } else {
            1
        };
        for _ in 0..draws {
            self.draw_pots(&slots, (groups, size), holder_first, spec.rule);
            if !self.clash(groups, size, spec.rule) {
                break;
            }
        }
    }

    /// A league stage's groups by region (`draw_groups`' `R[19]`): by ranking, each club into
    /// its association's region while it has room, the rest into the first group with room.
    fn draw_regions(
        &mut self,
        cups: &ContinentalCups,
        slots: &mut [Slot],
        groups: usize,
        size: usize,
    ) {
        sort_by_points(slots, &self.input, self.edition.rules);
        let mut fill = [0usize; GROUP_TABLE];
        for drawn in &mut self.work.drawn {
            drawn.club = 0;
        }
        for pass in 0..2 {
            for slot in slots.iter_mut() {
                if slot.club == 0 {
                    continue;
                }
                let association = usize::from(record(&self.input, slot.club).association);
                let mut group = cups
                    .associations
                    .get(association)
                    .map_or(NO_REGION, |association| {
                        association.region.map_or(NO_REGION, usize::from)
                    });
                if pass == 0 && (group >= groups || fill[group] >= size) {
                    continue;
                }
                if pass == 1 {
                    let Some(free) = (0..groups).find(|&group| fill[group] < size) else {
                        break;
                    };
                    group = free;
                }
                self.work.drawn[group * size + fill[group]] = *slot;
                fill[group] += 1;
                slot.club = 0;
            }
        }
    }

    /// One draw of the pots (`draw_groups`' tries): pot `p` the clubs from `p × groups`, the
    /// holder first into group A; each club of a pot, shuffled, into the first group from a
    /// drawn one with its place free and none of its association, else the last such place
    /// free, else any free.
    fn draw_pots(
        &mut self,
        slots: &[Slot],
        (groups, size): (usize, usize),
        holder_first: bool,
        rule: AssociationRule,
    ) {
        for drawn in &mut self.work.drawn {
            drawn.club = 0;
        }
        let groups_bound = u32::try_from(groups).unwrap_or(u32::MAX);
        for pot in 0..size {
            let base = pot * groups;
            let mut drawn_pot: Vec<Slot> = slots.iter().skip(base).take(groups).copied().collect();
            if pot == 0 && holder_first {
                self.work.drawn[0] = drawn_pot.first().copied().unwrap_or_default();
                if !drawn_pot.is_empty() {
                    drawn_pot.remove(0);
                }
            }
            shuffle(&mut drawn_pot, &mut self.work.rng);
            for club in drawn_pot {
                let first =
                    usize::try_from(below(&mut self.work.rng, groups_bound)).unwrap_or_default();
                let mut free = None;
                let mut fallback = None;
                for turn in 0..groups {
                    let group = (turn + first) % groups;
                    let place = group * size + pot;
                    if self.work.drawn[place].club != 0 {
                        continue;
                    }
                    let clashing = (0..pot).any(|earlier| {
                        let other = self.work.drawn[group * size + earlier];
                        other.club != 0 && conflict(&self.input, other, club, rule)
                    });
                    if !clashing {
                        free = Some(place);
                        break;
                    }
                    // Faithful to the original: the last place with a conflict is the last
                    // resort.
                    fallback = Some(place);
                }
                let place = free.or(fallback).or_else(|| {
                    (0..groups)
                        .map(|group| group * size + pot)
                        .find(|&place| self.work.drawn[place].club == 0)
                });
                if let Some(place) = place {
                    self.work.drawn[place] = club;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{ContinentalRound, Route};

    use super::*;
    use crate::competition::conti::tests::{cups, engine, group_stage, knockout};

    /// A slot of club `club`, its via and side.
    const fn slot(club: u16, via: u8, side: u8) -> Slot {
        Slot { club, via, side }
    }

    /// The drawn places' clubs, the first `count`.
    fn drawn(conti: &Conti, count: usize) -> Vec<u16> {
        conti.work.drawn[..count]
            .iter()
            .map(|slot| slot.club)
            .collect()
    }

    /// Round `round` of cup `cup` entered by `clubs`.
    fn entered(conti: &mut Conti, (cup, round): (usize, usize), clubs: &[Slot]) {
        conti.work.entrants[cup][round][..clubs.len()].copy_from_slice(clubs);
        conti.work.counts[cup][round] = u8::try_from(clubs.len()).expect("64 clubs");
    }

    #[test]
    fn slots_sort_by_points_the_most_first_stably() {
        let conti = engine();
        let mut slots = [slot(2, 0, 0), slot(5, 0, 0), slot(1, 0, 0), slot(3, 0, 0)];
        sort_by_points(&mut slots, &conti.input, 0);
        assert_eq!(
            slots.map(|slot| slot.club),
            [5, 1, 2, 3],
            "5 and 1 tie: as they were"
        );
    }

    #[test]
    fn slots_sort_by_rank_the_lowest_first_stably() {
        let mut slots = [
            slot(1, 0, 3),
            slot(2, 0, 1),
            slot(3, 0, 0x82),
            slot(4, 0, 1),
        ];
        sort_by_rank(&mut slots);
        assert_eq!(slots.map(|slot| slot.club), [2, 4, 3, 1]);
    }

    #[test]
    fn a_shuffle_permutes_from_the_last() {
        let mut slots = [1, 2, 3, 4, 5].map(|club| slot(club, 0, 0));
        let mut rng = 7;
        shuffle(&mut slots, &mut rng);
        let mut clubs = slots.map(|slot| slot.club);
        let mut expected_rng = 7;
        for bound in (2..=5).rev() {
            below(&mut expected_rng, bound);
        }
        assert_eq!(rng, expected_rng, "a draw per place but the first");
        clubs.sort_unstable();
        assert_eq!(clubs, [1, 2, 3, 4, 5]);
        let mut one = [slot(1, 0, 0)];
        shuffle(&mut one, &mut rng);
        assert_eq!(rng, expected_rng, "none for one");
    }

    #[test]
    fn two_clubs_of_one_association_conflict_unless_the_rule_allows() {
        let input = engine().input;
        let (a, b, other) = (slot(1, 0, 0), slot(2, 1, 0), slot(5, 0, 0));
        assert!(conflict(&input, a, b, AssociationRule::No));
        assert!(!conflict(&input, a, b, AssociationRule::Any));
        assert!(
            !conflict(&input, a, b, AssociationRule::NoVia),
            "b came through"
        );
        assert!(conflict(&input, a, slot(2, 0, 0), AssociationRule::NoVia));
        assert!(!conflict(&input, a, other, AssociationRule::No));
    }

    #[test]
    fn an_ordered_draw_keeps_the_entrants_order_a_slot_draw_their_slots() {
        let mut conti = engine();
        entered(
            &mut conti,
            (0, 0),
            &[slot(3, 0, 2), slot(1, 0, 1), slot(6, 0, 0)],
        );
        conti.draw_knockout((0, 0), &knockout(9, Draw::Order, 0, Route::Out));
        assert_eq!(drawn(&conti, 3), vec![3, 1, 6]);
        conti.draw_knockout((0, 0), &knockout(9, Draw::Slot, 0, Route::Out));
        assert_eq!(drawn(&conti, 3), vec![6, 1, 3]);
    }

    #[test]
    fn a_pots_draw_puts_the_seeded_half_at_home_second() {
        let mut conti = engine();
        entered(
            &mut conti,
            (0, 0),
            &[slot(10, 0, 0), slot(1, 0, 0), slot(6, 0, 0), slot(9, 0, 0)],
        );
        conti.draw_knockout((0, 0), &knockout(9, Draw::Pots2, 0, Route::Out));
        let clubs = drawn(&conti, 4);
        assert!(
            [1, 9].contains(&clubs[1]) && [1, 9].contains(&clubs[3]),
            "{clubs:?}"
        );
        assert!(
            [10, 6].contains(&clubs[0]) && [10, 6].contains(&clubs[2]),
            "{clubs:?}"
        );
    }

    #[test]
    fn a_pots_draw_of_an_odd_count_keeps_an_earlier_club_last() {
        let mut conti = engine();
        conti.work.drawn[2] = slot(12, 0, 0);
        entered(
            &mut conti,
            (0, 0),
            &[slot(1, 0, 0), slot(5, 0, 0), slot(9, 0, 0)],
        );
        conti.draw_knockout((0, 0), &knockout(9, Draw::Pots2, 0, Route::Out));
        assert_eq!(drawn(&conti, 3)[2], 12, "Faithful: the stale last place");
    }

    #[test]
    fn a_by_place_draw_pairs_a_region_s_first_with_its_last() {
        let mut conti = engine();
        let region = 1 | 1 << 1;
        let slots =
            [1, 2, 3, 4].map(|rank| slot(rank, region, u8::try_from(rank).expect("a rank")));
        assert!(conti.draw_by_place(&slots));
        assert_eq!(drawn(&conti, 4), vec![4, 1, 3, 2]);
        assert!(
            !conti.draw_by_place(&slots[..3]),
            "of three, the second has no partner"
        );
    }

    #[test]
    fn a_same_pairs_draw_pairs_an_association_s_clubs() {
        let mut conti = engine();
        conti.work.rng = 3;
        let mut slots = [slot(1, 0, 0), slot(5, 0, 0), slot(2, 0, 0)];
        conti.draw_same_pairs(&mut slots);
        let clubs = drawn(&conti, 3);
        let at = clubs.iter().position(|&club| club == 5).expect("5 drawn");
        assert!(at == 0 || at == 2, "the pair together: {clubs:?}");
    }

    #[test]
    fn a_cross_draw_puts_one_side_s_best_against_the_other_s_worst() {
        let mut conti = engine();
        conti.draw_cross(&[
            slot(1, 0, 1),
            slot(2, 0, 2),
            slot(5, 0, 0x81),
            slot(6, 0, 0x82),
        ]);
        assert_eq!(drawn(&conti, 4), vec![6, 1, 5, 2]);
        let (group_a, group_b) = (1 | 1 << 1, 1 | 2 << 1);
        conti.draw_cross(&[
            slot(1, group_a, 1),
            slot(5, group_b, 2),
            slot(2, group_a, 3),
            slot(6, group_b, 4),
        ]);
        assert_eq!(drawn(&conti, 4), vec![6, 1, 2, 5], "A1 v B2, B1 v A2");
    }

    #[test]
    fn a_group_clashes_with_two_clubs_of_one_association() {
        let mut conti = engine();
        conti.work.drawn[..4].copy_from_slice(&[
            slot(1, 0, 0),
            slot(5, 0, 0),
            slot(2, 0, 0),
            slot(9, 0, 0),
        ]);
        assert!(!conti.clash(2, 2, AssociationRule::No));
        conti.work.drawn[1] = slot(3, 0, 0);
        assert!(conti.clash(2, 2, AssociationRule::No));
        assert!(!conti.clash(2, 2, AssociationRule::Any));
    }

    #[test]
    fn a_group_stage_is_filled_by_the_best_free_clubs() {
        let cups = cups();
        let mut conti = engine();
        entered(&mut conti, (1, 0), &[slot(9, 0, 0), slot(10, 0, 0)]);
        conti.work.taken[9] = true;
        conti.work.taken[10] = true;
        conti.draw_groups(&cups, (1, 0), &cups.cups[1].rounds[0]);
        let mut clubs = drawn(&conti, 4);
        clubs.sort_unstable();
        assert_eq!(
            clubs,
            vec![5, 6, 9, 10],
            "the best free of cup 1's associations"
        );
        assert!(conti.work.taken[5] && conti.work.taken[6]);
        assert_eq!(
            conti.output.last[4], 0x10,
            "a filled club reached the round"
        );
    }

    #[test]
    fn a_group_stage_s_weakest_go_out_past_its_places_never_the_career_club() {
        let cups = cups();
        let mut conti = engine();
        conti.input.manager = 12;
        let clubs = [9, 10, 11, 12, 1].map(|club| slot(club, 0, 0));
        entered(&mut conti, (1, 0), &clubs);
        conti.draw_groups(&cups, (1, 0), &cups.cups[1].rounds[0]);
        let mut drawn = drawn(&conti, 4);
        drawn.sort_unstable();
        assert_eq!(drawn, vec![1, 9, 10, 12], "11 out, 12 the career club's");
    }

    #[test]
    fn the_holder_is_drawn_first_into_group_a() {
        let cups = cups();
        let mut conti = engine();
        conti.holders.hold[1].id = conti.input.clubs[11].id;
        let spec = ContinentalRound {
            holder_first: true,
            ..cups.cups[1].rounds[0]
        };
        entered(
            &mut conti,
            (1, 0),
            &[9, 10, 11, 12].map(|club| slot(club, 0, 0)),
        );
        conti.draw_groups(&cups, (1, 0), &spec);
        assert_eq!(conti.work.drawn[0].club, 12);
    }

    #[test]
    fn a_league_stage_draws_each_club_into_its_region() {
        let cups = cups();
        let mut conti = engine();
        let spec = ContinentalRound {
            league_stage: 1,
            ..group_stage(9, (2, 2), Route::Out)
        };
        let mut slots = vec![slot(1, 0, 0), slot(5, 0, 0), slot(2, 0, 0), slot(9, 0, 0)];
        conti.draw_regions(
            &cups,
            &mut slots,
            usize::from(spec.groups),
            usize::from(spec.group_size),
        );
        assert_eq!(
            drawn(&conti, 4),
            vec![1, 2, 5, 9],
            "regions 0 and 1, 2's into room"
        );
    }

    #[test]
    fn a_pots_draw_of_groups_avoids_one_association_s_clubs_together() {
        let mut conti = engine();
        let slots = [1, 5, 2, 6].map(|club| slot(club, 0, 0));
        for seed in 1..20 {
            conti.work.rng = seed;
            conti.draw_pots(&slots, (2, 2), false, AssociationRule::No);
            assert!(!conti.clash(2, 2, AssociationRule::No), "seed {seed}");
            let mut clubs = drawn(&conti, 4);
            clubs.sort_unstable();
            assert_eq!(clubs, vec![1, 2, 5, 6]);
        }
    }

    #[test]
    fn a_pots_draw_with_every_group_clashing_takes_the_last_group_tried() {
        let mut conti = engine();
        // (clubs 1-4 share association 0: club 4 clashes in every group)
        let slots = [1, 2, 3, 4].map(|club| slot(club, 0, 0));
        for seed in 1..20 {
            conti.work.rng = seed;
            let mut rng = seed;
            shuffle(&mut [Slot::default(); 3], &mut rng);
            for _ in 0..3 {
                below(&mut rng, 3);
            }
            let first = usize::try_from(below(&mut rng, 3)).expect("below 3");
            conti.draw_pots(&slots, (3, 2), false, AssociationRule::No);
            let last = (first + 2) % 3;
            assert_eq!(conti.work.drawn[last * 2 + 1].club, 4, "seed {seed}");
        }
    }
}
