//! A career's random state in its save (docs/PLAN.md M8 #6l17; upstream
//! src/save_format_json.c): the second generator always (the scalars' `seed_2`,
//! `rand_xor_index_2`, `rand_xor_key_2`: upstream writes `_seed2`, `_randXorIndex2`,
//! `_randXorKey2` as they are), and with `[career] exact_continuation` on the first generator,
//! the clocks at the career's hub and the European cups' seed groups as the season ends shuffled
//! them, so that a loaded career plays on exactly as it would have.

use openswos_career_save_resource::ExactContinuation;
use openswos_rng::{Generator, Rng};

use crate::career::europe::EuropeanSeeds;
use crate::career::state::CareerState;

/// The second generator `rng`'s state kept in the career's scalars, as a save writes it.
pub fn keep_random_state(state: &mut CareerState, rng: &Rng) {
    let Generator {
        seed,
        xor_index,
        xor_key,
    } = rng.secondary;
    let scalars = &mut state.scalars;
    scalars.seed_2 = seed;
    scalars.rand_xor_index_2 = xor_index;
    scalars.rand_xor_key_2 = xor_key;
}

/// The second generator of `rng` a loaded career's (its scalars'), the first left the game's (a
/// load keeps none of it without exact continuation, [`continue_exactly`]).
pub fn load_random_state(state: &CareerState, rng: &mut Rng) {
    let scalars = &state.scalars;
    rng.secondary = Generator {
        seed: scalars.seed_2,
        xor_index: scalars.rand_xor_index_2,
        xor_key: scalars.rand_xor_key_2,
    };
}

/// What a save keeps to go on exactly (the writer's `exact_continuation`): the first generator
/// `rng`'s state, the clocks `(tick, game_tick)` at the career's hub, each European cup's seed
/// group's countries in `seeds`' order, the cups' groups one after the other.
#[must_use]
pub fn exact_continuation(
    rng: &Rng,
    (tick, game_tick): (u16, u16),
    seeds: &EuropeanSeeds,
) -> ExactContinuation {
    let Generator {
        seed,
        xor_index,
        xor_key,
    } = rng.primary;
    ExactContinuation {
        seed,
        rand_xor_index: xor_index,
        rand_xor_key: xor_key,
        current_tick: tick,
        current_game_tick: game_tick,
        euro_seed_groups: seeds
            .cups
            .iter()
            .flatten()
            .map(|group| group.countries.clone())
            .collect(),
    }
}

/// A loaded career's exact continuation `saved` restored (the loader's, with the setting on):
/// the first generator into `rng`; each seed group of `seeds` whose saved countries are as many
/// as its own (else kept); the clocks at the hub the save was made at, the caller's to put back.
pub fn continue_exactly(
    saved: &ExactContinuation,
    rng: &mut Rng,
    seeds: &mut EuropeanSeeds,
) -> (u16, u16) {
    rng.primary = Generator {
        seed: saved.seed,
        xor_index: saved.rand_xor_index,
        xor_key: saved.rand_xor_key,
    };
    for (group, countries) in seeds.cups.iter_mut().flatten().zip(&saved.euro_seed_groups) {
        if countries.len() == group.countries.len() {
            group.countries.clone_from(countries);
        }
    }
    (saved.current_tick, saved.current_game_tick)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::europe::SeedGroup;
    use crate::career::roster::tests::career;

    fn seeds() -> EuropeanSeeds {
        let group = |countries: &[u8]| SeedGroup {
            countries: countries.to_vec(),
            take: 1,
        };
        EuropeanSeeds {
            cups: [
                vec![group(&[4, 6]), group(&[11])],
                Vec::new(),
                vec![group(&[15, 18, 22])],
            ],
        }
    }

    #[test]
    fn the_second_generator_is_kept_and_loaded_with_the_career() {
        let mut rng = Rng::default();
        rng.secondary = Generator {
            seed: 7,
            xor_index: 3,
            xor_key: 0xA5,
        };
        rng.primary.seed = 9;
        let mut state = career();
        keep_random_state(&mut state, &rng);
        assert_eq!(
            (
                state.scalars.seed_2,
                state.scalars.rand_xor_index_2,
                state.scalars.rand_xor_key_2
            ),
            (7, 3, 0xA5)
        );
        let mut loaded = Rng::default();
        loaded.primary = Generator::new(5, 6);
        load_random_state(&state, &mut loaded);
        assert_eq!(loaded.secondary, rng.secondary);
        assert_eq!(loaded.primary, Generator::new(5, 6), "the first the game's");
    }

    #[test]
    fn an_exact_continuation_restores_the_first_generator_the_clocks_and_the_seeds() {
        let mut rng = Rng::default();
        rng.primary = Generator {
            seed: 1,
            xor_index: 2,
            xor_key: 3,
        };
        let mut shuffled = seeds();
        shuffled.cups[0][0].countries = vec![6, 4];
        shuffled.cups[2][0].countries = vec![22, 15, 18];
        let saved = exact_continuation(&rng, (0x1996, 12), &shuffled);
        assert_eq!(
            saved.euro_seed_groups,
            [vec![6, 4], vec![11], vec![22, 15, 18]]
        );
        let (mut loaded, mut seeds) = (Rng::default(), seeds());
        assert_eq!(
            continue_exactly(&saved, &mut loaded, &mut seeds),
            (0x1996, 12)
        );
        assert_eq!(loaded.primary, rng.primary);
        assert_eq!(seeds, shuffled);
        let mut short = saved.clone();
        short.euro_seed_groups[0] = vec![6];
        let mut kept = self::seeds();
        continue_exactly(&short, &mut Rng::default(), &mut kept);
        assert_eq!(
            kept.cups[0][0].countries,
            [4, 6],
            "a group of another size kept"
        );
    }
}
