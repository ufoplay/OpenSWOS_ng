//! An edition's entrants (upstream src/world_conti.c `enter`, `route`, `next_club`, `in_cup`,
//! `access`): the guest clubs, the holders' places, the career club's forced places (test
//! builds' data), each association's places by its tables, the vacant holders' places filled.

use openswos_world_rules_resource::{
    AccessClub, AccessEntrant, ContinentalCups, HolderOf, HolderPlace, RoundKind, Route,
};

use super::{
    CLUBS, CUPS, Conti, EDITION_YEAR_OFFSET, ENTRANTS, LEAGUE_PLACES, NO_ASSOCIATION, Slot, points,
    record, round_spec, rounds_of, team_word,
};

/// The guests a season numbers at most (`GI[256]`).
const GUEST_SLOTS: usize = 256;

/// An access place's association byte for a guest's place (`0xFE`): an association of that
/// index is in the cup.
const GUEST_ASSOCIATION: u8 = 0xFE;

/// No team word (a holder's id).
const NO_WORD: u16 = 0xFFFF;

/// A team word's file's bits (its low byte).
const FILE_MASK: u16 = 0xFF;

/// A route's side for another cup's club (`0x80`).
const OTHER_CUP: u8 = 0x80;

/// A side's rank key's bits.
pub(super) const RANK_MASK: u8 = 0x7F;

/// The rank key of a club with none of its own (`0x7F`).
pub(super) const NO_RANK: u8 = 0x7F;

/// The holders' places left vacant at most (`vac[NCUP * 2]`).
const VACANT_PLACES: usize = CUPS * 2;

impl Conti {
    /// Club `club` into round `round` of cup `cup` (`enter`): once, while the round has room;
    /// none for club 0 or a round past the cup's.
    pub(super) fn enter(
        &mut self,
        cups: &ContinentalCups,
        (cup, round): (usize, usize),
        club: u16,
        via: u8,
        side: u8,
    ) {
        if club == 0 || round >= rounds_of(cups, cup) {
            return;
        }
        let count = usize::from(self.work.counts[cup][round]);
        if count >= ENTRANTS {
            return;
        }
        let entrants = &mut self.work.entrants[cup][round];
        if entrants[..count].iter().any(|slot| slot.club == club) {
            return;
        }
        entrants[count] = Slot { club, via, side };
        self.work.counts[cup][round] += 1;
    }

    /// Club `club` of cup `from` along `route` (`route`): into its round as come through, its
    /// side another cup's when it is, its rank key `rank`'s low 7 bits.
    pub(super) fn route(
        &mut self,
        cups: &ContinentalCups,
        from: usize,
        route: Route,
        club: u16,
        rank: usize,
    ) {
        let Route::Round { cup, round } = route else {
            return;
        };
        if club == 0 {
            return;
        }
        let other = if usize::from(cup) == from {
            0
        } else {
            OTHER_CUP
        };
        let rank = u8::try_from(rank & usize::from(RANK_MASK)).unwrap_or(NO_RANK);
        self.enter(
            cups,
            (usize::from(cup), usize::from(round)),
            club,
            1,
            other | rank,
        );
    }

    /// The best league club of association `association` with no place yet (`next_club`).
    fn next_club(&self, association: usize) -> u16 {
        self.input.league[association]
            .iter()
            .copied()
            .find(|&club| club != 0 && !self.work.taken[usize::from(club)])
            .unwrap_or(0)
    }

    /// The edition's entrants (`access`).
    pub(super) fn access(&mut self, cups: &ContinentalCups, first_year: u16) {
        self.work.taken.fill(false);
        let mut own = vec![0u8; CLUBS + 1];
        let guests = self.add_guests(cups);
        let mut vacant = Vec::with_capacity(VACANT_PLACES);
        for (index, place) in cups.holders.iter().enumerate() {
            self.enter_holder(cups, first_year, place, &mut own, || {
                if vacant.len() < VACANT_PLACES {
                    vacant.push(index);
                }
            });
        }
        self.force_manager(cups);
        for place in &cups.access {
            let (cup, round) = (usize::from(place.cup), usize::from(place.round));
            match place.entrant {
                AccessEntrant::Guest(guest) => {
                    let club = if usize::from(guest) < cups.guests.len() {
                        guests[usize::from(guest)]
                    } else {
                        0
                    };
                    if club != 0 {
                        self.enter(cups, (cup, round), club, 0, 0);
                        self.work.taken[usize::from(club)] = true;
                    }
                }
                AccessEntrant::Association { association, club } => {
                    let association = usize::from(association);
                    let mut entrant = match club {
                        AccessClub::Champion => self.input.league[association][0],
                        AccessClub::CupWinner => self.input.cup[association],
                        AccessClub::Apertura => self.input.apertura[association],
                        AccessClub::Clausura => self.input.clausura[association],
                        AccessClub::Place(place) => {
                            let place = usize::from(place);
                            if (2..=LEAGUE_PLACES).contains(&place) {
                                self.input.league[association][place - 1]
                            } else {
                                0
                            }
                        }
                        AccessClub::Next => 0,
                    };
                    let taken = self.work.taken[usize::from(entrant)];
                    if entrant != 0 && taken && usize::from(own[usize::from(entrant)]) == cup + 1 {
                        // (the holder's own place)
                        own[usize::from(entrant)] = 0;
                        continue;
                    }
                    if entrant != 0 && taken {
                        entrant = 0;
                    }
                    if entrant == 0 {
                        entrant = self.next_club(association);
                    }
                    if entrant != 0 {
                        self.enter(cups, (cup, round), entrant, 0, 0);
                        self.work.taken[usize::from(entrant)] = true;
                    }
                }
            }
        }
        for index in vacant {
            self.fill_vacant(cups, &cups.holders[index]);
        }
    }

    /// The guest clubs appended to the clubs seen, while there is room: each one's number
    /// (`GI`).
    fn add_guests(&mut self, cups: &ContinentalCups) -> [u16; GUEST_SLOTS] {
        let mut numbers = [0; GUEST_SLOTS];
        for (number, guest) in numbers.iter_mut().zip(&cups.guests) {
            if usize::from(self.input.clubs_count) >= CLUBS {
                continue;
            }
            self.input.clubs_count += 1;
            let club = &mut self.input.clubs[usize::from(self.input.clubs_count) - 1];
            club.id = team_word(guest.club);
            club.association = guest.association;
            club.strength = guest.strength;
            club.points = 0;
            *number = self.input.clubs_count;
        }
        numbers
    }

    /// A holder's place `place` (`access`'s holders): its holder into it, appended to the
    /// clubs seen when not one of them (the UEFA holder as strong as the strongest club seen,
    /// else as kept); `vacant` called when the cup has no holder yet.
    fn enter_holder(
        &mut self,
        cups: &ContinentalCups,
        first_year: u16,
        place: &HolderPlace,
        own: &mut [u8],
        vacant: impl FnOnce(),
    ) {
        let year =
            u32::from(first_year) + u32::from(EDITION_YEAR_OFFSET) + u32::from(self.holders.season);
        let odd = year & 1 != 0;
        if (place.even_only && odd) || (place.odd_only && !odd) {
            return;
        }
        let mut id = match place.of {
            HolderOf::Uefa => self.uefa_holder,
            HolderOf::Cup(cup) => self.holders.hold[usize::from(cup)].id,
        };
        if place.of == HolderOf::Uefa
            && id != 0
            && id != NO_WORD
            && !cups
                .world_files
                .iter()
                .any(|&file| u16::from(file) == id & FILE_MASK)
        {
            // (a UEFA holder of no world file: the game's own, not a club of this world)
            id = 0;
        }
        if id == 0 || id == NO_WORD {
            if place.of != HolderOf::Uefa {
                vacant();
            }
            return;
        }
        let count = usize::from(self.input.clubs_count);
        let mut number = self.input.clubs[..count]
            .iter()
            .position(|club| club.id == id)
            .map_or(0, |index| index + 1);
        if number == 0 && count < CLUBS {
            self.input.clubs_count += 1;
            number = count + 1;
            let held = match place.of {
                HolderOf::Uefa => super::SeenClub {
                    id,
                    association: NO_ASSOCIATION,
                    strength: self.input.clubs[..count]
                        .iter()
                        .map(|club| club.strength)
                        .max()
                        .unwrap_or(0),
                    points: 0,
                },
                HolderOf::Cup(cup) => super::SeenClub {
                    id,
                    ..self.holders.hold[usize::from(cup)]
                },
            };
            self.input.clubs[count] = held;
        }
        if number != 0 {
            let club = u16::try_from(number).unwrap_or_default();
            self.enter(
                cups,
                (usize::from(place.cup), usize::from(place.round)),
                club,
                0,
                place.slot,
            );
            self.work.taken[number] = true;
            if place.own {
                own[number] = place.cup + 1;
            }
        }
    }

    /// The career club's forced places (test builds' data, `CONTI_FORCE`, `CONTI_FORCE2`): into
    /// the entry's round, in the place of the entrant sharing the most cups with its
    /// association when replacing; into the second cup's round when in none of its rounds yet.
    fn force_manager(&mut self, cups: &ContinentalCups) {
        let Some(forced) = &cups.forced else {
            return;
        };
        let manager = self.input.manager;
        if let Some(entry) = forced.entry
            && manager != 0
            && !self.work.taken[usize::from(manager)]
        {
            let (cup, round) = (usize::from(entry.at.cup), usize::from(entry.at.round));
            let count = usize::from(self.work.counts[cup][round]);
            if entry.replacing && count != 0 {
                let manager_association = record(&self.input, manager).association;
                let mut best = 0;
                let mut best_shared = None;
                for index in 0..count {
                    let association =
                        record(&self.input, self.work.entrants[cup][round][index].club).association;
                    let shared = (0..cups.cups.len())
                        .filter(|&other| {
                            in_cup(cups, other, association)
                                == in_cup(cups, other, manager_association)
                        })
                        .count();
                    if best_shared.is_none_or(|best| shared > best) {
                        best_shared = Some(shared);
                        best = index;
                    }
                }
                let slot = &mut self.work.entrants[cup][round][best];
                self.work.taken[usize::from(slot.club)] = false;
                slot.club = manager;
                slot.via = 0;
            } else {
                self.enter(cups, (cup, round), manager, 0, 0);
            }
            self.work.taken[usize::from(manager)] = true;
        }
        if let Some(second) = forced.second
            && manager != 0
        {
            let cup = usize::from(second.cup);
            let entered = (0..rounds_of(cups, cup)).any(|round| {
                let count = usize::from(self.work.counts[cup][round]);
                self.work.entrants[cup][round][..count]
                    .iter()
                    .any(|slot| slot.club == manager)
            });
            if !entered {
                self.enter(cups, (cup, usize::from(second.round)), manager, 0, 0);
            }
            self.work.taken[usize::from(manager)] = true;
        }
    }

    /// A vacant holder's place `place` (no holder yet): the best ranked club of the cup's
    /// associations with no place yet. None for a place of the UEFA holder's, of even or odd
    /// editions, a holders' own match in another cup, or a holder's own place (CAF's).
    fn fill_vacant(&mut self, cups: &ContinentalCups, place: &HolderPlace) {
        let HolderOf::Cup(of) = place.of else {
            return;
        };
        if place.even_only || place.odd_only {
            return;
        }
        let (cup, round) = (usize::from(place.cup), usize::from(place.round));
        if place.cup != of
            && round_spec(cups, cup, round).kind == RoundKind::Knockout
            && rounds_of(cups, cup) == 1
        {
            return;
        }
        if place.own {
            return;
        }
        let best = self.best_free(cups, cup, |_| true);
        if best != 0 {
            self.enter(cups, (cup, round), best, 0, 0);
            self.work.taken[usize::from(best)] = true;
        }
    }

    /// The best ranked club seen of cup `cup`'s associations with no place yet, and `also`, 0
    /// none: the first of the most points.
    pub(super) fn best_free(
        &self,
        cups: &ContinentalCups,
        cup: usize,
        also: impl Fn(u16) -> bool,
    ) -> u16 {
        let mut best = 0;
        for club in 1..=self.input.clubs_count {
            if !self.work.taken[usize::from(club)]
                && also(club)
                && in_cup(cups, cup, record(&self.input, club).association)
                && (best == 0
                    || points(&self.input, self.edition.rules, club)
                        > points(&self.input, self.edition.rules, best))
            {
                best = club;
            }
        }
        best
    }
}

/// Whether association `association` has a place in cup `cup` (`in_cup`): an access place of
/// its own, or of a guest of it.
pub(super) fn in_cup(cups: &ContinentalCups, cup: usize, association: u8) -> bool {
    cups.access
        .iter()
        .filter(|place| usize::from(place.cup) == cup)
        .any(|place| match place.entrant {
            AccessEntrant::Association {
                association: own, ..
            } => own == association,
            AccessEntrant::Guest(guest) => {
                association == GUEST_ASSOCIATION
                    || cups
                        .guests
                        .get(usize::from(guest))
                        .is_some_and(|guest| guest.association == association)
            }
        })
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{
        ForcedEntry, ForcedPlaces, ForcedRound, HolderOf, HolderPlace,
    };

    use super::*;
    use crate::competition::conti::SeenClub;
    use crate::competition::conti::tests::{club, cups, engine};

    /// Round `round` of cup `cup`'s entrants' clubs.
    fn entrants(conti: &Conti, cup: usize, round: usize) -> Vec<u16> {
        let count = usize::from(conti.work.counts[cup][round]);
        conti.work.entrants[cup][round][..count]
            .iter()
            .map(|slot| slot.club)
            .collect()
    }

    #[test]
    fn a_club_enters_a_round_once_while_it_has_room() {
        let cups = cups();
        let mut conti = engine();
        conti.enter(&cups, (0, 0), 3, 1, 0x85);
        conti.enter(&cups, (0, 0), 3, 0, 0);
        conti.enter(&cups, (0, 0), 0, 0, 0);
        conti.enter(&cups, (0, 2), 4, 0, 0);
        conti.enter(&cups, (5, 0), 4, 0, 0);
        assert_eq!(entrants(&conti, 0, 0), vec![3]);
        assert_eq!(
            conti.work.entrants[0][0][0],
            Slot {
                club: 3,
                via: 1,
                side: 0x85
            }
        );
        for club in 1..=u16::try_from(ENTRANTS + 1).expect("65") {
            conti.enter(&cups, (1, 0), club, 0, 0);
        }
        assert_eq!(
            usize::from(conti.work.counts[1][0]),
            ENTRANTS,
            "a full round"
        );
    }

    #[test]
    fn a_route_enters_its_round_as_come_through_its_side_another_cup_s() {
        let cups = cups();
        let mut conti = engine();
        conti.route(&cups, 0, Route::Round { cup: 0, round: 1 }, 2, 0x83);
        conti.route(&cups, 0, Route::Round { cup: 1, round: 1 }, 5, 4);
        conti.route(&cups, 0, Route::Champion, 6, 1);
        conti.route(&cups, 0, Route::Out, 6, 1);
        conti.route(&cups, 0, Route::Round { cup: 1, round: 1 }, 0, 1);
        assert_eq!(
            conti.work.entrants[0][1][0],
            Slot {
                club: 2,
                via: 1,
                side: 3
            }
        );
        assert_eq!(
            conti.work.entrants[1][1][0],
            Slot {
                club: 5,
                via: 1,
                side: 0x84
            }
        );
        assert_eq!(entrants(&conti, 1, 1), vec![5]);
    }

    #[test]
    fn the_next_club_is_the_best_placed_with_no_place() {
        let mut conti = engine();
        conti.work.taken[1] = true;
        assert_eq!(conti.next_club(0), 2);
        conti.work.taken[1..=4].fill(true);
        assert_eq!(conti.next_club(0), 0);
    }

    #[test]
    fn an_association_is_in_a_cup_by_its_places_or_a_guest_s() {
        let cups = cups();
        assert!(in_cup(&cups, 0, 1));
        assert!(!in_cup(&cups, 0, 2));
        assert!(in_cup(&cups, 1, 7), "the guest's association");
        assert!(
            in_cup(&cups, 1, GUEST_ASSOCIATION),
            "Faithful: a guest's place's byte"
        );
        assert!(!in_cup(&cups, 1, 0));
    }

    #[test]
    fn the_access_enters_each_place_s_club_or_the_next_one() {
        let cups = cups();
        let mut conti = engine();
        conti.input.cup[1] = 5;
        conti.access(&cups, 2026);
        assert_eq!(
            entrants(&conti, 0, 0),
            vec![1, 2, 5, 6],
            "1's cup winner its champion"
        );
        assert_eq!(
            entrants(&conti, 1, 0),
            vec![9, 10, 13, 7],
            "the guest, 1's next"
        );
        assert_eq!(conti.input.clubs_count, 13, "the guest appended");
        assert_eq!(conti.input.clubs[12].id, team_word(club(99, 1)));
        assert!(conti.work.taken[7]);
        assert!(!conti.work.taken[8]);
    }

    #[test]
    fn a_guest_is_appended_while_there_is_room() {
        let cups = cups();
        let mut conti = engine();
        assert_eq!(conti.add_guests(&cups)[..2], [13, 0]);
        assert_eq!(conti.input.clubs[12].association, 7);
        assert_eq!(conti.input.clubs[12].strength, 1600);
        conti.input.clubs_count = u16::try_from(CLUBS).expect("1024");
        assert_eq!(conti.add_guests(&cups)[0], 0, "no room");
    }

    #[test]
    fn a_holder_enters_its_place_appended_when_unseen() {
        let cups = cups();
        let mut conti = engine();
        let mut own = vec![0; CLUBS + 1];
        let place = HolderPlace {
            own: true,
            ..cups.holders[0]
        };
        conti.holders.hold[0] = SeenClub {
            id: team_word(club(10, 9)),
            association: 0,
            strength: 1500,
            points: 7,
        };
        let mut vacant = false;
        conti.enter_holder(&cups, 2026, &place, &mut own, || vacant = true);
        assert!(!vacant);
        assert_eq!(conti.input.clubs[12], conti.holders.hold[0]);
        assert_eq!(entrants(&conti, 0, 1), vec![13]);
        assert_eq!(own[13], 1, "its own place in cup 0");
        conti.holders.hold[0].id = 0;
        conti.enter_holder(&cups, 2026, &place, &mut own, || vacant = true);
        assert!(vacant, "no holder: its place vacant");
    }

    #[test]
    fn a_holder_s_place_of_one_parity_is_skipped_in_the_other() {
        let cups = cups();
        let mut conti = engine();
        let mut own = vec![0; CLUBS + 1];
        conti.holders.hold[0].id = conti.input.clubs[0].id;
        let even = HolderPlace {
            even_only: true,
            ..cups.holders[0]
        };
        conti.enter_holder(&cups, 2027, &even, &mut own, || {});
        assert!(entrants(&conti, 0, 1).is_empty(), "2029's edition is odd");
        conti.enter_holder(&cups, 2026, &even, &mut own, || {});
        assert_eq!(entrants(&conti, 0, 1), vec![1], "2028's is even");
    }

    #[test]
    fn the_uefa_holder_of_no_world_file_has_no_place() {
        let cups = cups();
        let mut conti = engine();
        let mut own = vec![0; CLUBS + 1];
        let uefa = HolderPlace {
            of: HolderOf::Uefa,
            ..cups.holders[0]
        };
        conti.uefa_holder = team_word(club(40, 1));
        conti.enter_holder(&cups, 2026, &uefa, &mut own, || panic!("no vacancy"));
        assert!(entrants(&conti, 0, 1).is_empty());
        conti.uefa_holder = team_word(club(11, 9));
        conti.enter_holder(&cups, 2026, &uefa, &mut own, || panic!("no vacancy"));
        assert_eq!(entrants(&conti, 0, 1), vec![13]);
        let appended = conti.input.clubs[12];
        assert_eq!(
            (appended.association, appended.strength),
            (NO_ASSOCIATION, 1000),
            "as strong as the strongest seen"
        );
    }

    #[test]
    fn the_career_club_is_forced_into_a_round_or_in_an_entrant_s_place() {
        let mut cups = cups();
        let mut conti = engine();
        conti.input.manager = 12;
        cups.forced = Some(ForcedPlaces {
            entry: Some(ForcedEntry {
                at: ForcedRound { cup: 0, round: 1 },
                replacing: false,
            }),
            second: Some(ForcedRound { cup: 1, round: 1 }),
            group_place: None,
        });
        conti.force_manager(&cups);
        assert_eq!(entrants(&conti, 0, 1), vec![12]);
        assert_eq!(entrants(&conti, 1, 1), vec![12]);
        let mut conti = engine();
        conti.input.manager = 12;
        conti.enter(&cups, (0, 0), 5, 1, 3);
        conti.work.taken[5] = true;
        cups.forced = Some(ForcedPlaces {
            entry: Some(ForcedEntry {
                at: ForcedRound { cup: 0, round: 0 },
                replacing: true,
            }),
            second: None,
            group_place: None,
        });
        conti.force_manager(&cups);
        assert_eq!(
            conti.work.entrants[0][0][0],
            Slot {
                club: 12,
                via: 0,
                side: 3
            }
        );
        assert!(!conti.work.taken[5] && conti.work.taken[12]);
    }

    #[test]
    fn a_vacant_holder_s_place_goes_to_the_best_ranked_club_with_none() {
        let cups = cups();
        let mut conti = engine();
        conti.work.taken[1] = true;
        conti.fill_vacant(&cups, &cups.holders[0]);
        assert_eq!(
            entrants(&conti, 0, 1),
            vec![5],
            "the strongest free of cup 0's"
        );
        let mut conti = engine();
        conti.fill_vacant(
            &cups,
            &HolderPlace {
                own: true,
                ..cups.holders[0]
            },
        );
        assert!(entrants(&conti, 0, 1).is_empty(), "a holder's own place");
    }

    #[test]
    fn the_best_free_club_is_the_first_of_the_most_points() {
        let cups = cups();
        let mut conti = engine();
        assert_eq!(conti.best_free(&cups, 0, |_| true), 1);
        assert_eq!(
            conti.best_free(&cups, 0, |club| club != 1),
            5,
            "the next strongest"
        );
        assert_eq!(conti.best_free(&cups, 1, |_| true), 5, "of 1's next place");
        conti.work.taken.fill(true);
        assert_eq!(conti.best_free(&cups, 0, |_| true), 0);
    }
}
