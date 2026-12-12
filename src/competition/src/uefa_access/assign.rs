//! Each place's club (upstream src/uefa_access.c `assign`; the Mod's season.py `assign`): each
//! association's places in slot-key order, the champion's its league's first, the cup winner's
//! its cup's, its last Conference League place its European play-off's winner or its league
//! cup's, any other the first league club not qualified; the title holders taking their own
//! places skipped.

use super::access_list::{CHAMPION, CUP_WINNER};
use super::europe_playoff::europe_playoff;
use super::places::{Entry, slot_key};
use super::{CUPS, Club, Cup, Input, RANK_SLOTS};

/// Each place's club of `entries`, none none; `skip` the holders taking their own places.
pub(super) fn assign(
    input: &Input<'_>,
    entries: &[Entry],
    skip: &[Option<Club>; CUPS],
) -> Vec<Option<Club>> {
    let mut clubs = vec![None; entries.len()];
    let mut taken = vec![false; input.clubs.len()];
    for rank in 1..RANK_SLOTS {
        let mut order: Vec<usize> = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            if usize::from(entry.rank) == rank {
                let key = slot_key(entry);
                let at = order.partition_point(|&other| slot_key(&entries[other]) <= key);
                order.insert(at, index);
            }
        }
        if order.is_empty() {
            continue;
        }
        taken.fill(false);
        for holder in skip.iter().flatten() {
            taken[holder.index()] = true;
        }
        let association = &input.associations[rank];
        let mut last_conference: Option<usize> = None;
        if association.league_cup.is_some() || association.europe_playoffs.is_some() {
            for &index in &order {
                let entry = &entries[index];
                if entry.round.cup() == Cup::Conference
                    && last_conference.is_none_or(|last| entry.code > entries[last].code)
                {
                    last_conference = Some(index);
                }
            }
        }
        for &index in &order {
            let entry = &entries[index];
            let free = |club: Option<Club>| club.filter(|club| !taken[club.index()]);
            let last = last_conference == Some(index);
            let club = if entry.code == CHAMPION
                && let Some(club) = free(association.league[0])
            {
                Some(club)
            } else if entry.code == CUP_WINNER
                && let Some(club) = free(association.cup)
            {
                Some(club)
            } else if last
                && association.europe_playoffs.is_some()
                && let Some(club) = free(europe_playoff(input, rank, &taken))
            {
                Some(club)
            } else if last && let Some(club) = free(association.league_cup) {
                Some(club)
            } else {
                association.league.iter().copied().find_map(free)
            };
            if let Some(club) = club {
                clubs[index] = Some(club);
                taken[club.index()] = true;
            }
        }
    }
    clubs
}

#[cfg(test)]
mod tests {
    use super::super::{Association, Round, SeenClub};
    use super::*;

    /// A world of rank 2 with `league` clubs and `cup` its cup winner.
    fn world(league: usize, cup: Option<Club>) -> Input<'static> {
        let mut associations = [Association::default(); RANK_SLOTS];
        associations[2].present = true;
        for (place, slot) in associations[2].league.iter_mut().take(league).enumerate() {
            *slot = Some(Club(u16::try_from(place).expect("9 places")));
        }
        associations[2].cup = cup;
        Input {
            seed: 0,
            associations,
            performance_spots: [0; 2],
            holders: [None; 3],
            clubs: vec![SeenClub::default(); 10],
            manager: None,
            force: None,
            cup_only_file: 0,
        }
    }

    /// A place of rank 2.
    fn entry(round: Round, code: u8) -> Entry {
        Entry {
            rank: 2,
            round,
            code,
        }
    }

    #[test]
    fn places_take_the_league_s_clubs_in_slot_order() {
        let world = world(4, Some(Club(9)));
        let entries = [
            entry(Round::ElLs, CUP_WINNER),
            entry(Round::ClQ1, 3),
            entry(Round::ClLs, CHAMPION),
            entry(Round::ClLs, 2),
        ];
        let clubs = assign(&world, &entries, &[None; 3]);
        assert_eq!(
            clubs,
            [Some(Club(9)), Some(Club(2)), Some(Club(0)), Some(Club(1))]
        );
    }

    #[test]
    fn a_cup_winner_qualified_already_passes_its_place_down() {
        let world = world(3, Some(Club(0)));
        let entries = [entry(Round::ClLs, CHAMPION), entry(Round::ElLs, CUP_WINNER)];
        let clubs = assign(&world, &entries, &[None; 3]);
        assert_eq!(clubs, [Some(Club(0)), Some(Club(1))]);
    }

    #[test]
    fn a_holder_s_own_place_is_skipped() {
        let world = world(3, None);
        let entries = [entry(Round::ClLs, CHAMPION), entry(Round::ClLs, 2)];
        let clubs = assign(&world, &entries, &[Some(Club(0)), None, None]);
        assert_eq!(clubs, [Some(Club(1)), Some(Club(2))]);
    }

    #[test]
    fn the_league_cup_s_winner_takes_the_last_conference_place() {
        let mut world = world(5, None);
        world.associations[2].league_cup = Some(Club(4));
        let entries = [
            entry(Round::ClLs, CHAMPION),
            entry(Round::CoQ2, 2),
            entry(Round::CoQ2, 3),
        ];
        let clubs = assign(&world, &entries, &[None; 3]);
        assert_eq!(clubs, [Some(Club(0)), Some(Club(1)), Some(Club(4))]);
    }
}
