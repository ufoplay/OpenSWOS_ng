//! The European cups' qualification set up for the next season (docs/PLAN.md M7 #8c; upstream
//! src/career_season.c `Career_PrepareEuropeanCupQualificationState`,
//! `Career_FillRandomTeamListExcludingSelected`): for each of the three cups (the champions', the
//! cup winners', the UEFA Cup) the countries whose clubs may enter, drawn from the world's seed
//! groups (each shuffled in place by the second generator unless all of it is taken), the club's
//! country given its places (one in the first two cups when it is European, as many as its
//! entries in the UEFA Cup's groups), its qualified clubs none yet.
//!
//! A world's league phases set each cup's countries by its own places (`World_LeaguePhaseCups`):
//! that component's (none in World 1996-97).

use openswos_common::TeamFileNumber;
use openswos_rng::Rng;

use super::state::CareerState;
use crate::world::{TeamNumbering, World};

/// No offer accepted (`_teamNoOfferAccepted`'s `0xFFFF`).
const NONE: u16 = u16::MAX;

/// A draw's shift (`lsr.w #8`).
const DRAW_SHIFT: u32 = 8;

/// The European cups: the champions', the cup winners', the UEFA Cup.
pub const CUPS: usize = 3;

/// A seed group of a cup's qualification (`SeedListGroupEntry`): its countries (their file
/// numbers), how many of them are taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedGroup {
    /// The countries, in their current order.
    pub countries: Vec<u8>,
    /// How many are taken.
    pub take: u16,
}

/// The European cups' seed groups (upstream `_euroCupQualGroupSeedLists_4_6_11`,
/// `_euroCupQualGroupSeedListsReduced_4_6_11`, `_euroCupQualGroupSeedBuckets_15_18_22`): the
/// world's, each group's order the draws' since (upstream shuffles its tables in place: the order
/// lasts while the game runs, the save does not keep it).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EuropeanSeeds {
    /// Each cup's groups.
    pub cups: [Vec<SeedGroup>; CUPS],
}

impl EuropeanSeeds {
    /// The world's seed groups (`rules/season.json`'s `end.european.seeds`), in their order;
    /// none when the world names no three cups' groups.
    #[must_use]
    pub fn of_world(world: &World) -> Option<Self> {
        let european = world.season_end().european.as_ref()?;
        let groups = |cup: &[openswos_world_rules_resource::SeedGroup]| -> Vec<SeedGroup> {
            cup.iter()
                .map(|group| SeedGroup {
                    countries: group.countries.iter().map(|country| country.0).collect(),
                    take: group.take,
                })
                .collect()
        };
        let [champions, winners, uefa] = european.seeds.as_slice() else {
            return None;
        };
        Some(Self {
            cups: [groups(champions), groups(winners), groups(uefa)],
        })
    }
}

/// The qualification under way (upstream's `_euroCupEligibleCompetitionIds`… lists and
/// `_euroCupQualifiedTeamCount`… counts): each cup's countries whose clubs may enter, its clubs
/// qualified.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Qualification {
    /// Each cup's countries, in order.
    pub eligible: [Vec<u8>; CUPS],
    /// Each cup's clubs qualified.
    pub qualified: [u16; CUPS],
}

/// What the qualification reads of the world: whether a team file is a national teams' (upstream
/// 0x50 to 0x55), whether a country is European (`_countriesTable`'s continent), its numbering.
pub struct EuropeWorld<'a, N, E> {
    /// Whether a team file is a national teams'.
    pub national: N,
    /// Whether a country is European.
    pub european: E,
    /// The world's numbering.
    pub numbering: &'a TeamNumbering,
}

/// The European cups' qualification set up (`Career_PrepareEuropeanCupQualificationState`): as
/// the club whose job the manager accepted (a national team's manager when its file is national
/// teams'), else his own; each cup's countries filled from its groups ([`fill`]), the club's
/// country given one place in the champions' and the cup winners' cups when it is European (none
/// for a national team's manager), as many in the UEFA Cup as its entries in the UEFA Cup's groups
/// (their bytes in turn, to a 0xFF); no clubs qualified.
pub fn prepare_qualification<N, E>(
    state: &CareerState,
    seeds: &mut EuropeanSeeds,
    world: &EuropeWorld<'_, N, E>,
    rng: &mut Rng,
) -> Qualification
where
    N: Fn(u8) -> bool,
    E: Fn(u8) -> bool,
{
    let scalars = &state.scalars;
    let (mut club, mut selector) = (scalars.sel_team_number, scalars.is_national_selector != 0);
    if scalars.team_no_offer_accepted != NONE {
        club = scalars.team_no_offer_accepted;
        if (world.national)(club.to_be_bytes()[0]) {
            selector = true;
        }
    }
    let [file, _] = club.to_be_bytes();
    let country = world.numbering.file_country(TeamFileNumber(file)).0;
    let european = u16::from(!selector && (world.european)(file));
    let [champions, winners, uefa] = &mut seeds.cups;
    let uefa_places = if selector {
        0
    } else {
        let mut places: u16 = 0;
        for &byte in uefa.iter().flat_map(|group| &group.countries) {
            if byte == END {
                break;
            }
            if byte == country {
                places += 1;
            }
        }
        places
    };
    let eligible = [
        fill(champions, (country, european), rng),
        fill(winners, (country, european), rng),
        fill(uefa, (country, uefa_places), rng),
    ];
    Qualification {
        eligible,
        qualified: [0; CUPS],
    }
}

/// A list's end (`0xFF`).
const END: u8 = 0xFF;

/// A cup's countries filled (`Career_FillRandomTeamListExcludingSelected`): each group shuffled in
/// place unless all of it is taken (from its last, each swapped with a draw below its size), then
/// its first `take` in turn; the club's `country` given `places` among them, its own counting,
/// the last others from the end (but the club's) made the club's country.
fn fill(groups: &mut [SeedGroup], (country, places): (u8, u16), rng: &mut Rng) -> Vec<u8> {
    let mut list = Vec::new();
    let mut wanted = places.cast_signed();
    for group in groups.iter_mut() {
        let size = group.countries.len();
        if usize::from(group.take) != size {
            let count = u32::try_from(size).expect("a group's size");
            for at in (0..size).rev() {
                let drawn = (u32::from(rng.rand2()) * count) & u32::from(u16::MAX);
                let other = usize::try_from(drawn >> DRAW_SHIFT).expect("a draw");
                group.countries.swap(at, other);
            }
        }
        for &taken in group.countries.iter().take(usize::from(group.take)) {
            list.push(taken);
            if taken == country {
                wanted -= 1;
            }
        }
    }
    let mut at = list.len();
    while wanted > 0 {
        while at > 0 && list[at - 1] == country {
            at -= 1;
        }
        if at == 0 {
            break;
        }
        at -= 1;
        list[at] = country;
        wanted -= 1;
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::roster::tests::{career, fixed, numbering};

    /// The club's country in the shared career, another.
    const COUNTRY: u8 = 0x0A;

    /// See [`COUNTRY`].
    const OTHER: u8 = 0x0B;

    /// A group of `countries`, `take` of them taken.
    fn group(countries: &[u8], take: u16) -> SeedGroup {
        SeedGroup {
            countries: countries.to_vec(),
            take,
        }
    }

    #[test]
    fn a_group_taken_whole_is_not_shuffled_nor_draws() {
        let mut groups = [group(&[1, 2, 3], 3)];
        let mut rng = Rng::default();
        let before = rng.clone();
        assert_eq!(fill(&mut groups, (COUNTRY, 0), &mut rng), [1, 2, 3]);
        assert_eq!(rng, before);
    }

    #[test]
    fn the_club_s_country_is_given_its_places_from_the_end() {
        let mut groups = [group(&[1, 2, COUNTRY, 4], 4)];
        // Two places: one its own, the last other made its.
        let list = fill(&mut groups, (COUNTRY, 2), &mut fixed(0));
        assert_eq!(list, [1, 2, COUNTRY, COUNTRY]);
        let mut trailing = [group(&[1, 2, 3, COUNTRY], 4)];
        assert_eq!(
            fill(&mut trailing, (COUNTRY, 2), &mut fixed(0)),
            [1, 2, COUNTRY, COUNTRY]
        );
    }

    #[test]
    fn a_group_partly_taken_is_shuffled_by_the_second_generator() {
        let mut groups = [group(&[1, 2, 3, 4], 2)];
        // Every draw 0: each place from the last swapped with the first.
        let list = fill(&mut groups, (COUNTRY, 0), &mut fixed(0));
        assert_eq!(groups[0].countries, [2, 3, 4, 1]);
        assert_eq!(list, [2, 3]);
    }

    /// The tests' world: file 0x50 national teams', the club's country European.
    fn qualify(state: &CareerState, uefa: &[u8]) -> Qualification {
        let numbering = numbering(false);
        let world = EuropeWorld {
            national: |file: u8| file == 0x50,
            european: |file: u8| file == COUNTRY,
            numbering: &numbering,
        };
        let mut seeds = EuropeanSeeds {
            cups: [
                vec![group(&[OTHER], 1)],
                vec![group(&[OTHER], 1)],
                vec![group(uefa, u16::try_from(uefa.len()).expect("few"))],
            ],
        };
        prepare_qualification(state, &mut seeds, &world, &mut fixed(0))
    }

    #[test]
    fn a_european_club_has_a_place_in_each_cup_its_uefa_ones_counted() {
        let mut state = career();
        state.scalars.team_no_offer_accepted = NONE;
        let found = qualify(&state, &[OTHER, COUNTRY, OTHER, COUNTRY]);
        assert_eq!(found.eligible[0], [COUNTRY]);
        assert_eq!(found.eligible[1], [COUNTRY]);
        assert_eq!(found.eligible[2], [OTHER, COUNTRY, OTHER, COUNTRY]);
        assert_eq!(found.qualified, [0; CUPS]);
        // The UEFA Cup's places counted to a list's end.
        let cut = qualify(&state, &[COUNTRY, END, COUNTRY, OTHER]);
        assert_eq!(cut.eligible[2], [COUNTRY, END, COUNTRY, OTHER]);
    }

    #[test]
    fn a_national_job_accepted_gives_no_places() {
        let mut state = career();
        state.scalars.team_no_offer_accepted = 0x5003;
        let found = qualify(&state, &[OTHER]);
        assert_eq!(found.eligible, [vec![OTHER], vec![OTHER], vec![OTHER]]);
    }
}
