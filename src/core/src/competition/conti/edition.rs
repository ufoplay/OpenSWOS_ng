//! An edition (upstream src/world_conti.c `lp_clear`, `clear_run`, `ed_add`, `assoc_of`,
//! `snapshot`, `mainr`, `live_cup`, `run`, `ct_finish`, `ct_season`, `ct_result`,
//! `ct_resume`): built from the access, kept, played again from its start at every step.

use openswos_world_rules_resource::{ContinentalCups, RoundKind, Route};

use super::round::list_size;
use super::{
    CLUBS, CUPS, Conti, EDITION_ENTRANTS, EDITION_MARK, EditionEntrant, EditionResult,
    EntrantPlace, HOLDERS_MARK, NO_ASSOCIATION, NO_CLUB, NO_ROUND, RESULTS, RULES_HALF_GOALS,
    RULES_RANKED, SeenClub, record, round_spec, rounds_of, team_word,
};

/// An entrant's scaled strength's bits (12).
const STRENGTH_BITS: u16 = 0x0FFF;

/// A club's strength's scale to an entrant's (`str / 16`).
const STRENGTH_SCALE: u32 = 16;

/// An entrant's slot's bits (4).
const SLOT_MASK: u8 = 0x0F;

/// The reserves an edition keeps per cup (`snapshot`'s 4).
const RESERVES: usize = 4;

/// The group places a main round's result routes (`v >= 1 && v <= 4`).
const ROUTED_PLACES: u8 = 4;

/// The months of a year.
const MONTHS: u8 = 12;

/// A run's first month's offset: August first (`(mo + 7) % 12 + 1`).
const FIRST_MONTH_OFFSET: u8 = 7;

/// The cup nibble a route of no round reads as (`0xFF >> 4`, `0xFE >> 4`).
const NO_ROUTE_CUP: usize = 0x0F;

impl Conti {
    /// Cup `cup`'s contest list cleared, as far as its main round's places (`lp_clear`).
    fn clear_list(&mut self, cups: &ContinentalCups, cup: usize) {
        let size = list_size(cups, cup);
        if let Some(list) = self.lists[cup].as_mut() {
            list[..size].fill(NO_CLUB);
        }
    }

    /// The rounds' entrants and the output cleared for a run (`clear_run`).
    fn clear_run(&mut self, cups: &ContinentalCups) {
        self.work.counts = [[0; super::ROUNDS]; CUPS];
        self.output.cups_count = u8::try_from(cups.cups.len()).unwrap_or(u8::MAX);
        self.output.last.fill(NO_ROUND);
        self.output.out_of.fill(0);
        self.output.winner = [0; CUPS];
        self.output.second = [0; CUPS];
        self.output.entrants_count = [[0; super::ROUNDS]; CUPS];
        for cup in self.output.entrants.iter_mut() {
            for round in cup.iter_mut() {
                round.fill(0);
            }
        }
        for cup in self.output.results.iter_mut() {
            for round in cup.iter_mut() {
                round.fill(0);
            }
        }
    }

    /// Club `club` into the edition's entrants at `place`, of slot `side`'s low nibble, while
    /// there is room (`ed_add`).
    fn add_entrant(&mut self, club: u16, place: EntrantPlace, side: u8) {
        if self.edition.entrants.len() >= EDITION_ENTRANTS {
            return;
        }
        let record = record(&self.input, club);
        let scaled = record.strength / STRENGTH_SCALE;
        let strength =
            u16::try_from(scaled).map_or(STRENGTH_BITS, |scaled| scaled.min(STRENGTH_BITS));
        self.edition.entrants.push(EditionEntrant {
            id: record.id,
            place,
            strength,
            slot: side & SLOT_MASK,
        });
    }

    /// The edition kept (`snapshot`): its entrants after the access, then up to 4 reserves per
    /// cup (its associations' best clubs in no cup) for the group stages' fills; its rules, the
    /// generator's state its seed, the career club.
    fn snapshot(&mut self, cups: &ContinentalCups) {
        let mut seen = vec![false; CLUBS + 1];
        self.edition.entrants.clear();
        self.edition.results_count = 0;
        self.edition.rules = RULES_HALF_GOALS | RULES_RANKED;
        self.edition.seed = self.work.rng;
        self.edition.manager = if self.input.manager == 0 {
            0
        } else {
            record(&self.input, self.input.manager).id
        };
        for cup in 0..cups.cups.len() {
            for round in 0..rounds_of(cups, cup) {
                let count = usize::from(self.work.counts[cup][round]);
                for index in 0..count {
                    let slot = self.work.entrants[cup][round][index];
                    seen[usize::from(slot.club)] = true;
                    let place = EntrantPlace::Round {
                        cup: u8::try_from(cup).unwrap_or(u8::MAX),
                        round: u8::try_from(round).unwrap_or(u8::MAX),
                    };
                    self.add_entrant(slot.club, place, slot.side);
                }
            }
        }
        for cup in 0..cups.cups.len() {
            for _ in 0..RESERVES {
                let best = self.best_free(cups, cup, |club| !seen[usize::from(club)]);
                if best == 0 {
                    break;
                }
                seen[usize::from(best)] = true;
                self.add_entrant(best, EntrantPlace::Reserve, 0);
            }
        }
        self.edition.mark = EDITION_MARK;
    }

    /// The cup whose game contest the career club is alive in, from its results (`live_cup`):
    /// its main round's result goes on in the same cup, no later round lost or leaving it, the
    /// final not won.
    fn live_cup(&self, cups: &ContinentalCups) -> Option<usize> {
        (0..cups.cups.len()).find(|&cup| {
            let Some(main) = main_round(cups, cup) else {
                return false;
            };
            let Some(value) = self.forced(cup, main) else {
                return false;
            };
            let spec = round_spec(cups, cup, main);
            let to = match spec.kind {
                RoundKind::Groups if (1..=ROUTED_PLACES).contains(&value) => {
                    spec.places[usize::from(value) - 1]
                }
                RoundKind::Knockout if value == 1 => spec.winners,
                RoundKind::Groups | RoundKind::Knockout => Route::Out,
            };
            let mut on =
                matches!(to, Route::Round { cup: to_cup, .. } if usize::from(to_cup) == cup);
            for round in main + 1..rounds_of(cups, cup) {
                if !on {
                    break;
                }
                match self.forced(cup, round) {
                    Some(0) => on = false,
                    Some(_) if leaves(round_spec(cups, cup, round).winners, cup) => on = false,
                    Some(_) | None => {}
                }
            }
            on
        })
    }

    /// The edition played from its entrants, the career club's results as it played them
    /// (`run`): `stop`, up to its next unplayed game (the segment), whether it stopped there.
    pub(super) fn run(&mut self, cups: &ContinentalCups, stop: bool) -> bool {
        self.input.clubs_count = 0;
        self.input.manager = 0;
        let entrants = std::mem::take(&mut self.edition.entrants);
        let entrants_kept = entrants.len().min(EDITION_ENTRANTS);
        let mut numbers = Vec::with_capacity(entrants_kept);
        for entrant in &entrants[..entrants_kept] {
            let count = usize::from(self.input.clubs_count);
            let mut number = self.input.clubs[..count]
                .iter()
                .position(|club| club.id == entrant.id)
                .map_or(0, |index| index + 1);
            if number == 0 {
                number = count + 1;
                self.input.clubs_count += 1;
                self.input.clubs[count] = SeenClub {
                    id: entrant.id,
                    association: association_of(cups, entrant.id),
                    strength: u32::from(entrant.strength & STRENGTH_BITS) * STRENGTH_SCALE,
                    points: ranking_points(cups, entrant.id),
                };
                self.work.taken[number] = false;
                if self.edition.manager != 0 && entrant.id == self.edition.manager {
                    self.input.manager = self.input.clubs_count;
                }
            }
            numbers.push(u16::try_from(number).unwrap_or(u16::MAX));
            if entrant.place != EntrantPlace::Reserve {
                self.work.taken[number] = true;
            }
        }
        self.work.rng = if self.edition.seed == 0 {
            1
        } else {
            self.edition.seed
        };
        self.clear_run(cups);
        for (entrant, &number) in entrants.iter().zip(&numbers) {
            if let EntrantPlace::Round { cup, round } = entrant.place {
                self.enter(
                    cups,
                    (usize::from(cup), usize::from(round)),
                    number,
                    0,
                    entrant.slot,
                );
            }
        }
        self.edition.entrants = entrants;
        let live = if stop { self.live_cup(cups) } else { None };
        self.segment = None;
        for offset in 0..MONTHS {
            let month = (offset + FIRST_MONTH_OFFSET) % MONTHS + 1;
            for cup in 0..cups.cups.len() {
                for round in 0..rounds_of(cups, cup) {
                    if round_spec(cups, cup, round).month == month
                        && self.play_round(cups, (cup, round), (stop, live))
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// This season's edition finished as played, its winners the next one's holders
    /// (`ct_finish`): before the season end's tables fill the input. The first season end,
    /// with no edition yet, takes the cups' first holders.
    pub fn finish(&mut self, cups: &ContinentalCups) {
        if self.edition.mark != EDITION_MARK && self.holders.mark != HOLDERS_MARK {
            for (cup, spec) in cups.cups.iter().enumerate() {
                self.take_first_holder(cup, spec.first_holder);
            }
            return;
        }
        if self.edition.mark != EDITION_MARK {
            return;
        }
        self.run(cups, false);
        for (cup, spec) in cups.cups.iter().enumerate() {
            let winner = self.output.winner[cup];
            if winner == 0 {
                if self.holders.mark != HOLDERS_MARK {
                    // (the first season end: a cup season 1 did not play keeps its first
                    // holder)
                    self.take_first_holder(cup, spec.first_holder);
                }
                continue;
            }
            self.holders.hold[cup] = record(&self.input, winner);
        }
        self.edition.mark = 0;
    }

    /// Cup `cup`'s first holder `holder` taken, none for none.
    fn take_first_holder(
        &mut self,
        cup: usize,
        holder: Option<openswos_world_rules_resource::ContinentalClub>,
    ) {
        let Some(holder) = holder else {
            return;
        };
        let id = team_word(holder.club);
        if id == 0 || id == NO_CLUB {
            return;
        }
        let held = &mut self.holders.hold[cup];
        held.id = id;
        held.association = holder.association;
        held.strength = holder.strength;
        held.points = 0;
    }

    /// The next edition built and played up to the career club's next game (`ct_season`):
    /// after [`Conti::finish`] and the tables; the world's first year gives the editions'
    /// years.
    pub fn season(&mut self, cups: &ContinentalCups, first_year: u16) {
        self.edition.mark = 0;
        self.edition.rules = RULES_HALF_GOALS | RULES_RANKED;
        self.work.rng = if self.input.seed == 0 {
            1
        } else {
            self.input.seed
        };
        self.work.counts = [[0; super::ROUNDS]; CUPS];
        for cup in 0..cups.cups.len() {
            self.clear_list(cups, cup);
        }
        self.access(cups, first_year);
        self.snapshot(cups);
        self.holders.mark = HOLDERS_MARK;
        self.holders.season = self.holders.season.wrapping_add(1);
        self.run(cups, true);
    }

    /// The career club's game of the segment ended (`ct_result`): a tie's 1 won / 0 lost, a
    /// group stage's place; the edition played again up to its next.
    pub fn result(&mut self, cups: &ContinentalCups, value: u32) {
        if self.edition.mark != EDITION_MARK {
            return;
        }
        let Some(segment) = &self.segment else {
            return;
        };
        let count = usize::from(self.edition.results_count);
        if count < RESULTS {
            self.edition.results[count] = EditionResult {
                cup: segment.cup,
                round: segment.round,
                value: value.to_le_bytes()[0],
            };
            self.edition.results_count += 1;
        }
        self.run(cups, true);
    }

    /// The segment again from the kept edition, after a load (`ct_resume`).
    pub fn resume(&mut self, cups: &ContinentalCups) {
        if self.edition.mark != EDITION_MARK {
            self.segment = None;
            return;
        }
        self.run(cups, true);
    }
}

/// Cup `cup`'s main round, its last (`mainr`), none.
#[must_use]
pub fn main_round(cups: &ContinentalCups, cup: usize) -> Option<usize> {
    (0..rounds_of(cups, cup))
        .rev()
        .find(|&round| round_spec(cups, cup, round).main)
}

/// Whether a round's winners' route leaves cup `cup` (the cup won, another cup's round).
/// Faithful to the original: a route out reads as cup 15's.
fn leaves(route: Route, cup: usize) -> bool {
    match route {
        Route::Champion => true,
        Route::Round { cup: to, .. } => usize::from(to) != cup,
        Route::Out => cup != NO_ROUTE_CUP,
    }
}

/// A team word's association (`assoc_of`): its file's, else a guest's, else
/// [`NO_ASSOCIATION`].
fn association_of(cups: &ContinentalCups, id: u16) -> u8 {
    let [file, _] = id.to_le_bytes();
    if let Some(index) = cups
        .associations
        .iter()
        .position(|association| association.file != 0 && association.file == file)
    {
        return u8::try_from(index).unwrap_or(NO_ASSOCIATION);
    }
    cups.guests
        .iter()
        .find(|guest| team_word(guest.club) == id)
        .map_or(NO_ASSOCIATION, |guest| guest.association)
}

/// A team word's ranking points (`rpts`), 0 unranked.
pub(super) fn ranking_points(cups: &ContinentalCups, id: u16) -> u32 {
    cups.ranking
        .iter()
        .find(|ranked| team_word(ranked.club) == id)
        .map_or(0, |ranked| u32::from(ranked.points))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::competition::conti::LIST_ROOM;
    use crate::competition::conti::tests::{club, cups, engine};

    /// An engine whose edition is built, the career club association 1's champion.
    fn built() -> (ContinentalCups, Conti) {
        let cups = cups();
        let mut conti = engine();
        conti.input.manager = 5;
        conti.season(&cups, 2026);
        (cups, conti)
    }

    #[test]
    fn a_contest_list_is_cleared_as_far_as_its_places() {
        let cups = cups();
        let mut conti = engine();
        conti.lists[0] = Some([7; LIST_ROOM]);
        conti.clear_list(&cups, 0);
        conti.clear_list(&cups, 1);
        let list = conti.lists[0].expect("a list");
        assert_eq!(list[..4], [NO_CLUB; 4]);
        assert_eq!(list[4], 7);
        assert_eq!(conti.lists[1], None);
    }

    #[test]
    fn a_run_starts_from_a_cleared_output() {
        let cups = cups();
        let mut conti = engine();
        conti.work.counts[0][0] = 3;
        conti.output.winner[1] = 4;
        conti.output.entrants[1][1][3] = 9;
        conti.output.results[0][1][2] = 1;
        conti.output.out_of[8] = 1;
        conti.clear_run(&cups);
        assert_eq!(conti.work.counts[0][0], 0);
        assert_eq!(conti.output.cups_count, 2);
        assert!(conti.output.last.iter().all(|&last| last == NO_ROUND));
        assert_eq!(
            (
                conti.output.winner[1],
                conti.output.entrants[1][1][3],
                conti.output.results[0][1][2],
                conti.output.out_of[8]
            ),
            (0, 0, 0, 0)
        );
    }

    #[test]
    fn an_entrant_keeps_its_strength_in_12_bits_and_its_slot_in_4() {
        let mut conti = engine();
        conti.input.clubs[1].strength = u32::MAX;
        conti.add_entrant(1, EntrantPlace::Round { cup: 1, round: 0 }, 0x13);
        conti.add_entrant(2, EntrantPlace::Reserve, 0);
        assert_eq!(
            conti.edition.entrants,
            vec![
                EditionEntrant {
                    id: conti.input.clubs[0].id,
                    place: EntrantPlace::Round { cup: 1, round: 0 },
                    strength: 62,
                    slot: 3,
                },
                EditionEntrant {
                    id: conti.input.clubs[1].id,
                    place: EntrantPlace::Reserve,
                    strength: STRENGTH_BITS,
                    slot: 0,
                },
            ]
        );
        conti.edition.entrants = vec![conti.edition.entrants[0]; EDITION_ENTRANTS];
        conti.add_entrant(3, EntrantPlace::Reserve, 0);
        assert_eq!(conti.edition.entrants.len(), EDITION_ENTRANTS, "no room");
    }

    #[test]
    fn an_edition_keeps_its_entrants_then_each_cup_s_reserves() {
        let cups = cups();
        let mut conti = engine();
        conti.input.manager = 5;
        conti.work.rng = 77;
        conti.access(&cups, 2026);
        conti.snapshot(&cups);
        let edition = &conti.edition;
        assert_eq!(edition.mark, EDITION_MARK);
        assert_eq!(
            (edition.seed, edition.rules),
            (77, RULES_HALF_GOALS | RULES_RANKED)
        );
        assert_eq!(edition.manager, conti.input.clubs[4].id);
        let entered = edition
            .entrants
            .iter()
            .filter(|entrant| entrant.place != EntrantPlace::Reserve)
            .count();
        assert_eq!(entered, 9, "4 + 4 + the vacant holder's place");
        let reserves: Vec<u16> = edition
            .entrants
            .iter()
            .filter(|entrant| entrant.place == EntrantPlace::Reserve)
            .map(|entrant| entrant.id)
            .collect();
        assert_eq!(reserves.len(), 4, "each cup's free clubs: two each");
        assert_eq!(reserves[0], conti.input.clubs[3].id, "cup 0's best free");
    }

    #[test]
    fn the_career_club_is_alive_in_a_cup_its_main_round_s_result_goes_on_in() {
        let cups = cups();
        let mut conti = engine();
        conti.edition.results[0] = EditionResult {
            cup: 1,
            round: 0,
            value: 1,
        };
        conti.edition.results_count = 1;
        assert_eq!(
            conti.live_cup(&cups),
            Some(1),
            "its group's first: the final"
        );
        conti.edition.results[1] = EditionResult {
            cup: 1,
            round: 1,
            value: 0,
        };
        conti.edition.results_count = 2;
        assert_eq!(conti.live_cup(&cups), None, "the final lost");
        conti.edition.results[0].value = 2;
        conti.edition.results_count = 1;
        assert_eq!(conti.live_cup(&cups), None, "second: out");
        conti.edition.results[0] = EditionResult {
            cup: 0,
            round: 1,
            value: 1,
        };
        assert_eq!(
            conti.live_cup(&cups),
            None,
            "cup 0's final won: no contest on"
        );
    }

    #[test]
    fn a_run_rebuilds_the_clubs_from_the_edition_and_plays_every_cup() {
        let (cups, mut conti) = built();
        let entrants = conti.edition.entrants.clone();
        conti.input.clubs_count = 0;
        assert!(!conti.run(&cups, false));
        assert_eq!(conti.edition.entrants, entrants, "kept");
        assert_eq!(conti.input.clubs[0].id, entrants[0].id);
        assert_eq!(
            conti.input.manager,
            1 + u16::try_from(
                entrants
                    .iter()
                    .position(|entrant| entrant.id == conti.edition.manager)
                    .expect("in"),
            )
            .expect("an index")
        );
        assert!(conti.output.winner[0] != 0 && conti.output.winner[1] != 0);
        assert_eq!(conti.segment, None);
    }

    #[test]
    fn the_first_season_end_takes_the_first_holders_then_the_winners_hold() {
        let cups = cups();
        let mut conti = engine();
        conti.finish(&cups);
        assert_eq!(conti.holders.hold[0].id, team_word(club(10, 5)));
        assert_eq!(conti.holders.hold[0].strength, 900);
        assert_eq!(conti.holders.hold[1].id, 0);
        let (cups, mut conti) = built();
        conti.finish(&cups);
        assert_eq!(conti.edition.mark, 0);
        for cup in 0..2 {
            let winner = conti.output.winner[cup];
            assert_eq!(conti.holders.hold[cup], record(&conti.input, winner));
        }
        let before = conti.holders;
        conti.finish(&cups);
        assert_eq!(conti.holders, before, "no edition under way: none");
    }

    #[test]
    fn a_first_holder_of_no_club_is_none() {
        let mut conti = engine();
        conti.take_first_holder(0, None);
        conti.take_first_holder(
            0,
            Some(openswos_world_rules_resource::ContinentalClub {
                club: club(0xFF, 0xFF),
                association: 1,
                strength: 5,
            }),
        );
        assert_eq!(conti.holders.hold[0], SeenClub::default());
    }

    #[test]
    fn a_season_builds_the_next_edition() {
        let (_, conti) = built();
        assert_eq!(conti.holders.mark, HOLDERS_MARK);
        assert_eq!(conti.holders.season, 1);
        assert_eq!(conti.edition.mark, EDITION_MARK);
        assert!(!conti.edition.entrants.is_empty());
        let segment = conti.segment.expect("the career club's first game");
        assert_eq!(segment.cup, 0);
    }

    #[test]
    fn a_result_is_kept_and_the_edition_played_again() {
        let (cups, mut conti) = built();
        let segment = conti.segment.clone().expect("a game");
        conti.result(&cups, 0x101);
        assert_eq!(conti.edition.results_count, 1);
        assert_eq!(
            conti.edition.results[0],
            EditionResult {
                cup: segment.cup,
                round: segment.round,
                value: 1,
            }
        );
        assert_ne!(conti.segment.as_ref(), Some(&segment), "past that game");
        let mut none = engine();
        none.result(&cups, 1);
        assert_eq!(none.edition.results_count, 0, "no edition: none");
    }

    #[test]
    fn a_resume_plays_the_kept_edition_again() {
        let (cups, mut conti) = built();
        let segment = conti.segment.clone();
        conti.segment = None;
        conti.resume(&cups);
        assert_eq!(conti.segment, segment);
        conti.edition.mark = 0;
        conti.resume(&cups);
        assert_eq!(conti.segment, None);
    }

    #[test]
    fn a_cup_s_main_round_is_its_last_marked() {
        let cups = cups();
        assert_eq!(main_round(&cups, 0), Some(1));
        assert_eq!(main_round(&cups, 1), Some(0));
        assert_eq!(main_round(&cups, 4), None);
    }

    #[test]
    fn a_route_leaves_its_cup_but_out_reads_as_cup_15() {
        assert!(leaves(Route::Champion, 0));
        assert!(!leaves(Route::Round { cup: 2, round: 1 }, 2));
        assert!(leaves(Route::Round { cup: 3, round: 1 }, 2));
        assert!(leaves(Route::Out, 2));
        assert!(!leaves(Route::Out, NO_ROUTE_CUP));
    }

    #[test]
    fn a_team_word_s_association_is_its_file_s_or_a_guest_s() {
        let mut cups = cups();
        assert_eq!(association_of(&cups, team_word(club(11, 7))), 1);
        assert_eq!(association_of(&cups, team_word(club(99, 1))), 7);
        assert_eq!(
            association_of(&cups, team_word(club(99, 2))),
            NO_ASSOCIATION
        );
        cups.associations[0].file = 0;
        assert_eq!(
            association_of(&cups, team_word(club(0, 1))),
            NO_ASSOCIATION,
            "no file 0"
        );
    }

    #[test]
    fn a_team_word_s_ranking_points_are_the_spec_s() {
        let cups = cups();
        assert_eq!(ranking_points(&cups, team_word(club(10, 0))), 500);
        assert_eq!(ranking_points(&cups, team_word(club(10, 1))), 0);
    }
}
