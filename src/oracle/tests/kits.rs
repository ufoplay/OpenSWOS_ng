//! `openswos_core::match_engine::kits` against upstream's src/team_colors.c and
//! src/kit_variants.c, run on a random match state on both sides: two team files' kits (every
//! shirt pattern and now and then any byte, the colours mostly the eleven, often a variant, now
//! and then any byte; look-alike stripes, one-colour kits, a kit the same as the other's), the
//! original's rule or the extended, each in-game team's second kit its file's first, then the
//! kits worn as upstream picks them or as chosen. The in-game teams' kits alike.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, upstream_rules};
use openswos_core::match_engine::kit_variants::KitRule;
use openswos_core::match_engine::kits::{FileKit, FileKits, in_game_kits};
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::state::Shape;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{FILE_KITS, MatchFn};
use proptest::prelude::*;

/// The team colours (`_shirtColorTable`'s 11).
const COLOURS: u8 = 11;

/// The shirts' patterns.
const PATTERNS: u8 = 4;

/// The base colours; a variant's number's limit (a nibble); a nibble's bits.
const BASE_COLOURS: u8 = 10;

/// See [`BASE_COLOURS`].
const VARIANT_LIMIT: u8 = 16;

/// See [`BASE_COLOURS`].
const NIBBLE: u8 = 4;

/// A kit's bytes in a team file.
const KIT: usize = 5;

fn kit() -> impl Strategy<Value = FileKit> {
    let variant =
        (0..BASE_COLOURS, 1..VARIANT_LIMIT).prop_map(|(base, variant)| base | variant << NIBBLE);
    let colour = move || prop_oneof![30 => 0..COLOURS, 10 => variant.clone(), 1 => any::<u8>()];
    (
        prop_oneof![12 => 0..PATTERNS, 1 => any::<u8>()],
        (colour(), colour(), colour(), colour()),
        prop::bool::weighted(0.2),
    )
        .prop_map(|(shirt_type, (stripes, basic, shorts, socks), single)| {
            if single {
                FileKit {
                    shirt_type: 0,
                    stripes,
                    basic: stripes,
                    shorts: stripes,
                    socks,
                }
            } else {
                FileKit {
                    shirt_type,
                    stripes,
                    basic,
                    shorts,
                    socks,
                }
            }
        })
}

fn kits() -> impl Strategy<Value = FileKits> {
    (kit(), kit()).prop_map(|(primary, secondary)| FileKits { primary, secondary })
}

/// `kits`' bytes in a team file.
fn bytes(kits: &FileKits) -> [u8; FILE_KITS] {
    let kit = |kit: &FileKit| {
        [
            kit.shirt_type,
            kit.stripes,
            kit.basic,
            kit.shorts,
            kit.socks,
        ]
    };
    let mut bytes = [0; FILE_KITS];
    bytes[..KIT].copy_from_slice(&kit(&kits.primary));
    bytes[KIT..].copy_from_slice(&kit(&kits.secondary));
    bytes
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn the_kits_are_upstream_s(
        seed in 1..u64::MAX,
        (top, bottom, same, chosen) in (kits(), kits(), prop::bool::weighted(0.1), prop::bool::weighted(0.2)),
        extended in any::<bool>(),
    ) {
        let mut oracle = Oracle::lock();
        let state = random_state(&mut oracle, seed, Shape::default());
        let bottom = if same { top } else { bottom };
        let kit_rule = if extended { KitRule::Extended } else { KitRule::Original };
        let ours = in_game_kits(&top, &bottom, (chosen, kit_rule));
        let function = MatchFn::Kits(bytes(&top), bytes(&bottom), chosen);
        let setting = Setting {
            rules: MatchRules { kit_rule, ..upstream_rules() },
            ..Setting::default()
        };
        alike_answer(&mut oracle, (&state, &setting), function, |state| {
            let teams = &mut state.teams;
            for (team, kits) in [&mut teams.top_team_in_game, &mut teams.bottom_team_in_game].into_iter().zip(ours) {
                team.primary_kit = kits.primary;
                team.secondary_kit = kits.secondary;
            }
            0
        })?;
    }
}
