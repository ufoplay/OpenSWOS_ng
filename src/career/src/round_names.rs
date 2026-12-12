//! The cup rounds' names a world's contests have of their own, as the calendar's entries keep
//! them (upstream src/world_cups.c `WorldCups_RoundStringIndex`): a play-off's, the level
//! cup's, a Super Cup's, the first season's cup's, a UEFA qualifying tie's, another
//! confederation's tie's, then a national cup's; the engine's for the rest.

use openswos_common::TeamFileNumber;

use super::state::CareerState;
use super::world_hooks::slot_cups;
use openswos_competition::national_cups::round_name_index;
use openswos_competition::world_playoff::PlayOff;
use openswos_world::World;

/// The name of a round of contest `comp_id`, the round and the contest's rounds: its index
/// among the cup rounds' names, none for the engine's ([`round_name`] of a world's).
pub(crate) type RoundNames<'a> = &'a dyn Fn(&CareerState, u8, (u16, u16)) -> Option<u8>;

/// The [`RoundNames`] of `world`'s contests ([`round_name`]).
pub fn round_names(world: &World) -> impl Fn(&CareerState, u8, (u16, u16)) -> Option<u8> + '_ {
    move |state, comp_id, rounds| round_name(world, state, comp_id, rounds)
}

/// The [`RoundNames`] of a world whose contests have none of their own.
#[must_use]
pub fn engine_names(_: &CareerState, _: u8, _: (u16, u16)) -> Option<u8> {
    None
}

/// The name of round `round` of the `rounds` of contest `comp_id` in `world`, as `state`'s
/// contests stand: the first of the world's parts to name it, in upstream's order; none for
/// the engine's name.
#[must_use]
pub fn round_name(
    world: &World,
    state: &CareerState,
    comp_id: u8,
    (round, rounds): (u16, u16),
) -> Option<u8> {
    let parts = &state.world;
    let play_off = || {
        let rules = world.league_playoffs(TeamFileNumber(parts.play_off.country));
        // A spec read past the rules' memory is refused where its contest is made; here it
        // names no round.
        let play_off = PlayOff::of(world.playoff_contests()?, rules, &parts.play_off).ok()?;
        parts.play_off.round_name_index(&play_off, comp_id, round)
    };
    let slot_cup = || {
        slot_cups(world, &parts.pools, parts.cups.seasons).round_name_index(
            &parts.slot_cups,
            comp_id,
            round,
        )
    };
    let qualifying = || {
        let contests = world.qualifying_ties()?;
        parts.qualifying.round_name_index(contests, comp_id)
    };
    let continental = || {
        let cups = world.continental_cups()?;
        parts.conti.round_name_index(cups, comp_id)
    };
    let national = || {
        let name = round_name_index(world.national_cups(), comp_id, round, rounds)?;
        u8::try_from(name).ok()
    };
    play_off()
        .or_else(slot_cup)
        .or_else(qualifying)
        .or_else(continental)
        .or_else(national)
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource as rules_file;

    use super::*;
    use crate::roster::tests::career;
    use openswos_world::fixture::package;

    /// The competition id of the fixture's `_albanianCup`.
    const CUP: u8 = 109;

    /// The second UEFA cup's qualifying ties' competition id in these tests.
    const TIE: u8 = 240;

    /// The first tie round's name's index.
    const FIRST_ROUND: u8 = 0;

    /// The fixture's world, a national cup's rounds named by number from the fourth, UEFA's
    /// qualifying ties in contests of their own.
    fn world() -> World {
        let mut package = package();
        package.rules.national_cups = Some(rules_file::NationalCups {
            cups: vec![rules_file::NationalCup {
                id: "_albanianCup".to_owned(),
                country: 0,
                slot: 1,
                clubs: 2,
                ties: 1,
                europe: true,
                rounds: 2,
                flips: vec![1],
                quotas: vec![[0, 2, 0]],
                order1: Some(vec![0]),
                numbered_from: Some(4),
            }],
        });
        let tie = |competition: u8| rules_file::TieContest {
            competition,
            names: [format!("QUAL. {competition}"), format!("Q{competition}")],
        };
        package.rules.league_phases = Some(rules_file::LeaguePhases {
            contests: vec![rules_file::PhaseContest {
                competition: 0,
                pots: 4,
            }],
            qualifying_ties: vec![tie(TIE - 1), tie(TIE), tie(TIE + 1)],
        });
        World::from_package(&package).expect("valid")
    }

    #[test]
    fn each_contest_s_rounds_take_their_part_s_names() {
        let (world, state) = (world(), career());
        let name = round_names(&world);
        assert_eq!(name(&state, CUP, (0, 6)), Some(3), "the FOURTH ROUND");
        assert_eq!(name(&state, CUP, (3, 6)), None, "the engine's last three");
        assert_eq!(name(&state, TIE, (0, 1)), Some(FIRST_ROUND));
        assert_eq!(name(&state, TIE + 2, (0, 6)), None, "another's");
        let plain = World::from_package(&package()).expect("valid");
        for comp_id in [CUP, TIE] {
            assert_eq!(round_name(&plain, &state, comp_id, (0, 6)), None);
            assert_eq!(engine_names(&state, comp_id, (0, 6)), None);
        }
    }
}
