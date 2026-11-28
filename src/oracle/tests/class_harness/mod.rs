//! The competitions' classes the career's tests draw: upstream's ids (include/comp_identity.h)
//! and the class ours takes for each, as upstream's classifiers say.
#![allow(dead_code)]

use openswos_core::career::trophies::Class;
use proptest::prelude::*;

/// The ids drawn: upstream's European cups', the World Cup's, its qualifiers', the invitation's,
/// the tour's, the friendly's, the championships', their qualifiers', the continental cups', a
/// league's, a cup's, the Libertadores.
pub const IDS: [u8; 40] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 46, 118, 162,
];

/// Upstream's class of competition `id` (include/comp_identity.h, and the qualifiers' places
/// `UpdateBoardConfidenceModifiers` gives them).
pub fn class_of(id: u8) -> Class {
    match id {
        20 => Class::Friendly,
        19 => Class::Tour,
        18 => Class::Invitation,
        3 => Class::WorldCup,
        21 | 31..=35 => Class::ContinentalCup,
        13 => Class::WorldCupQualifier(3),
        14 => Class::WorldCupQualifier(4),
        15 => Class::WorldCupQualifier(5),
        16 => Class::WorldCupQualifier(2),
        17 | 12 => Class::WorldCupQualifier(1),
        5..=11 => Class::WorldCupQualifier(2),
        30 => Class::ChampionshipQualifier(1),
        23..=29 => Class::ChampionshipQualifier(2),
        _ => Class::Other,
    }
}

/// A competition's id: upstream's, now and then any.
pub fn id() -> impl Strategy<Value = u8> {
    prop_oneof![10 => prop::sample::select(IDS.to_vec()), 1 => any::<u8>()]
}
