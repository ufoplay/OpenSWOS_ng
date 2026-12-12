//! Continental cups the tests play: a league of one association's, its rounds and its engine.

use openswos_competitions_json_resource::SymbolId;
use openswos_world_rules_resource::{
    AccessClub, AccessEntrant, AccessPlace, Association, AssociationRule, Confederation,
    ContinentalClub, ContinentalCup, Draw, HolderOf, HolderPlace, RankedClub, Route,
};

use super::*;

/// A knockout round of month `month`, drawn `draw`, of `field` places, its winners
/// `winners`.
#[must_use]
pub fn knockout(month: u8, draw: Draw, field: u8, winners: Route) -> ContinentalRound {
    ContinentalRound {
        kind: RoundKind::Knockout,
        legs: 2,
        level: TieLevel::AwayGoals,
        neutral: false,
        draw,
        rule: AssociationRule::No,
        groups: 0,
        group_size: 0,
        grounds: 0,
        month,
        winners,
        losers: Route::Out,
        places: [Route::Out; 4],
        holder_first: false,
        main: false,
        field,
        league_stage: 0,
        league_stage_to: Route::Out,
        limited_place: 0,
        limited_count: 0,
        no_fill: false,
    }
}

/// A group stage of month `month`, `groups` groups of `size`, its first place's route
/// `first`.
#[must_use]
pub fn group_stage(month: u8, (groups, size): (u8, u8), first: Route) -> ContinentalRound {
    ContinentalRound {
        kind: RoundKind::Groups,
        legs: 0,
        level: TieLevel::Penalties,
        draw: Draw::Groups,
        groups,
        group_size: size,
        grounds: 2,
        places: [first, Route::Out, Route::Out, Route::Out],
        field: groups * size,
        ..knockout(month, Draw::Groups, 0, Route::Out)
    }
}

/// A club of file `file`.
#[must_use]
pub const fn club(file: u8, ordinal: u8) -> Club {
    Club { file, ordinal }
}

/// Two cups: A (a two-legged round of 8 in September, its final in October, the main
/// round) of associations 0 and 1, B (a group stage of 2 groups of 2 in September, its
/// final in November) of association 2, a guest and association 1's next club.
#[must_use]
pub fn cups() -> ContinentalCups {
    let cup = |name: &str, rounds| ContinentalCup {
        names: [name.to_owned(), name.to_owned()],
        confederation: Confederation::Conmebol,
        rank: 0,
        contest: true,
        contest_id: None,
        round_names: [0; 8],
        first_holder: None,
        rounds,
    };
    let place = |association, club, cup| AccessPlace {
        cup,
        round: 0,
        entrant: AccessEntrant::Association { association, club },
    };
    let mut a = cup(
        "A",
        vec![
            knockout(9, Draw::Pots2, 8, Route::Round { cup: 0, round: 1 }),
            ContinentalRound {
                legs: 1,
                level: TieLevel::ExtraTime,
                main: true,
                ..knockout(10, Draw::Order, 4, Route::Champion)
            },
        ],
    );
    a.first_holder = Some(ContinentalClub {
        club: club(10, 5),
        association: 0,
        strength: 900,
    });
    let mut b = cup(
        "B",
        vec![
            ContinentalRound {
                main: true,
                ..group_stage(9, (2, 2), Route::Round { cup: 1, round: 1 })
            },
            knockout(11, Draw::Order, 2, Route::Champion),
        ],
    );
    b.confederation = Confederation::Caf;
    ContinentalCups {
        tie_comp_id: 242,
        main_comp_id: 243,
        groups_template: SymbolId("_euroCup".to_owned()),
        knockout_template: SymbolId("_cupWinnersCup".to_owned()),
        associations: vec![
            Association {
                file: 10,
                region: Some(0),
            },
            Association {
                file: 11,
                region: Some(1),
            },
            Association {
                file: 12,
                region: None,
            },
        ],
        cups: vec![a, b],
        access: vec![
            place(0, AccessClub::Champion, 0),
            place(0, AccessClub::Place(2), 0),
            place(1, AccessClub::Champion, 0),
            place(1, AccessClub::CupWinner, 0),
            place(2, AccessClub::Champion, 1),
            place(2, AccessClub::Place(2), 1),
            AccessPlace {
                cup: 1,
                round: 0,
                entrant: AccessEntrant::Guest(0),
            },
            place(1, AccessClub::Next, 1),
        ],
        holders: vec![HolderPlace {
            of: HolderOf::Cup(0),
            cup: 0,
            round: 1,
            own: false,
            even_only: false,
            odd_only: false,
            slot: 0,
        }],
        ranking: vec![RankedClub {
            club: club(10, 0),
            points: 500,
        }],
        guests: vec![ContinentalClub {
            club: club(99, 1),
            association: 7,
            strength: 1600,
        }],
        world_files: vec![10, 11],
        forced: None,
    }
}

/// An engine of the fixture's tables: each association's 4 clubs, its league in their
/// order, association 1's cup won by its third.
#[must_use]
pub fn engine() -> Conti {
    let mut conti = Conti::new();
    for association in 0..3u8 {
        for ordinal in 0..4u8 {
            let index = usize::from(conti.input.clubs_count);
            conti.input.clubs[index] = SeenClub {
                id: team_word(club(10 + association, ordinal)),
                association,
                strength: 1000 - 100 * u32::from(ordinal),
                points: 0,
            };
            conti.input.clubs_count += 1;
            conti.input.league[usize::from(association)][usize::from(ordinal)] =
                conti.input.clubs_count;
        }
    }
    conti.input.cup[1] = 7;
    conti.input.seed = 1234;
    conti
}
