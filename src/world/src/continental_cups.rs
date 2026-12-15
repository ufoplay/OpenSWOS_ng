//! A world's other confederations' club cups (`rules/continental_cups.json`, optional), checked
//! as upstream's engine reads them (src/world_conti.c, its tables' sizes `CT_NCUP`, `CT_NRD`,
//! `CT_NA`, `CT_NE`): no more cups, rounds or associations than it keeps, a group stage of no
//! more groups, clubs a group or places than its tables hold and none of no group or no clubs,
//! no route to a cup or a round past the tables, no access place of an association past the table or
//! of no cup, no holder's place of no cup's holder, into no cup's round, no forced place of no
//! cup or past its table.

use openswos_world_rules_resource::{
    AccessEntrant, ContinentalCups, ContinentalRound, HolderOf, RoundKind, Route,
};

use super::competitions::{CupRef, Resolver, TournamentRef};
use super::rules::at;
use crate::validation::{ContinentalLimit, Field, Problem, Problems};
use openswos_competition::conti::{ASSOCIATIONS, CUPS, ENTRANTS, GROUP_TABLE, ROUNDS};

/// The world's other confederations' cups, checked: none for none, the file's own when valid.
pub(crate) fn continental_cups(
    file: Option<&ContinentalCups>,
    problems: &mut Problems,
) -> Option<Option<ContinentalCups>> {
    let Some(file) = file else {
        return Some(None);
    };
    let mut push = |field: Field, limit: ContinentalLimit| {
        problems.push(
            at::<ContinentalCups>(&field),
            Problem::ContinentalCups(limit),
        );
    };
    let cups = file.cups.len();
    if cups > CUPS {
        push(Field::key("cups"), ContinentalLimit::Cups(cups));
        return None;
    }
    if file.associations.len() > ASSOCIATIONS {
        push(
            Field::key("associations"),
            ContinentalLimit::Associations(file.associations.len()),
        );
        return None;
    }
    let mut valid = true;
    for (index, cup) in file.cups.iter().enumerate() {
        let field = Field::key("cups").index(index).then("rounds");
        if cup.rounds.len() > ROUNDS {
            push(field, ContinentalLimit::Rounds(index, cup.rounds.len()));
            valid = false;
            continue;
        }
        for (round, spec) in cup.rounds.iter().enumerate() {
            if let Some(limit) = round_limit(index, round, spec) {
                push(field.index(round), limit);
                valid = false;
            }
        }
    }
    let rounds = |cup: u8| file.cups.get(usize::from(cup)).map(|cup| cup.rounds.len());
    for (index, place) in file.access.iter().enumerate() {
        let outside = match place.entrant {
            AccessEntrant::Association { association, .. } => {
                usize::from(association) >= ASSOCIATIONS
            }
            AccessEntrant::Guest(_) => false,
        };
        if outside || rounds(place.cup).is_none() {
            push(
                Field::key("access").index(index),
                ContinentalLimit::Access(index),
            );
            valid = false;
        }
    }
    for (index, place) in file.holders.iter().enumerate() {
        let of_cup = match place.of {
            HolderOf::Cup(cup) => rounds(cup).is_some(),
            HolderOf::Uefa => true,
        };
        let into_round = rounds(place.cup).is_some_and(|count| usize::from(place.round) < count);
        if !of_cup || !into_round {
            push(
                Field::key("holders").index(index),
                ContinentalLimit::Holder(index),
            );
            valid = false;
        }
    }
    if let Some(forced) = &file.forced {
        let entry = forced.entry.is_none_or(|entry| {
            rounds(entry.at.cup).is_some() && usize::from(entry.at.round) < ROUNDS
        });
        let second = forced.second.is_none_or(|second| {
            rounds(second.cup).is_some() && usize::from(second.round) < ROUNDS
        });
        if !entry || !second {
            push(Field::key("forced"), ContinentalLimit::Forced);
            valid = false;
        }
    }
    valid.then(|| Some(file.clone()))
}

/// The records a world's career club's main rounds' contests are written over
/// (`rules/continental_cups.json` `groups_template`, `knockout_template`; upstream
/// src/conti_season.c `make_main`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContinentalTemplates {
    /// The tournament a group stage's is written over (upstream `_euroCup`).
    pub groups: TournamentRef,
    /// The cup a knockout round's is written over (upstream `_cupWinnersCup`).
    pub knockout: CupRef,
}

/// The world's other confederations' cups' templates, resolved: none for no cups.
pub(crate) fn templates(
    file: Option<&ContinentalCups>,
    resolver: &mut Resolver<'_>,
) -> Option<Option<ContinentalTemplates>> {
    let Some(file) = file else {
        return Some(None);
    };
    let groups = resolver.tournament(&file.groups_template, || {
        at::<ContinentalCups>(&Field::key("groups_template"))
    });
    let knockout = resolver.cup(&file.knockout_template, || {
        at::<ContinentalCups>(&Field::key("knockout_template"))
    });
    Some(Some(ContinentalTemplates {
        groups: groups?,
        knockout: knockout?,
    }))
}

/// What of round `round` of cup `cup` is past the engine's tables: its groups or their clubs,
/// its places, a route's cup or round (upstream's route byte, `cup << 4 | round`, holds no cup
/// past its table).
fn round_limit(cup: usize, round: usize, spec: &ContinentalRound) -> Option<ContinentalLimit> {
    let groups = usize::from(spec.groups);
    let size = usize::from(spec.group_size);
    let empty = spec.kind == RoundKind::Groups && (groups == 0 || size == 0);
    if empty || groups > GROUP_TABLE || size > GROUP_TABLE || groups * size > ENTRANTS {
        return Some(ContinentalLimit::Groups(cup, round));
    }
    let routes = [spec.winners, spec.losers, spec.league_stage_to]
        .into_iter()
        .chain(spec.places);
    let past = routes
        .filter_map(|route| match route {
            Route::Round { cup, round } => Some((cup, round)),
            Route::Out | Route::Champion => None,
        })
        .any(|(cup, round)| usize::from(cup) >= CUPS || usize::from(round) >= ROUNDS);
    past.then_some(ContinentalLimit::Route(cup, round))
}

#[cfg(test)]
mod tests {
    use openswos_competitions_json_resource::SymbolId;
    use openswos_world_rules_resource::{
        AccessClub, AccessPlace, AssociationRule, Club, Confederation, ContinentalCup, Draw,
        ForcedEntry, ForcedPlaces, ForcedRound, HolderPlace, RoundKind, TieLevel,
    };

    use super::*;

    /// A one-legged final.
    fn final_round() -> ContinentalRound {
        ContinentalRound {
            kind: RoundKind::Knockout,
            legs: 1,
            level: TieLevel::ExtraTime,
            neutral: true,
            draw: Draw::Order,
            rule: AssociationRule::Any,
            groups: 0,
            group_size: 0,
            grounds: 0,
            month: 5,
            winners: Route::Champion,
            losers: Route::Out,
            places: [Route::Out; 4],
            holder_first: false,
            main: false,
            field: 2,
            league_stage: 0,
            league_stage_to: Route::Out,
            limited_place: 0,
            limited_count: 0,
            no_fill: false,
        }
    }

    /// One cup of a final, an access place, a holder's place.
    fn cups() -> ContinentalCups {
        ContinentalCups {
            tie_comp_id: 242,
            main_comp_id: 243,
            groups_template: SymbolId("_euroCup".to_owned()),
            knockout_template: SymbolId("_cupWinnersCup".to_owned()),
            associations: Vec::new(),
            cups: vec![ContinentalCup {
                names: [String::new(), String::new()],
                confederation: Confederation::Ofc,
                rank: 0,
                contest: false,
                contest_id: None,
                round_names: [0; 8],
                first_holder: None,
                rounds: vec![final_round()],
            }],
            access: vec![AccessPlace {
                cup: 0,
                round: 0,
                entrant: AccessEntrant::Association {
                    association: 3,
                    club: AccessClub::Champion,
                },
            }],
            holders: vec![HolderPlace {
                of: HolderOf::Cup(0),
                cup: 0,
                round: 0,
                own: false,
                even_only: false,
                odd_only: false,
                slot: 0,
            }],
            ranking: Vec::new(),
            guests: vec![openswos_world_rules_resource::ContinentalClub {
                club: Club {
                    file: 189,
                    ordinal: 0,
                },
                association: 36,
                strength: 100,
            }],
            world_files: Vec::new(),
            forced: None,
        }
    }

    /// The problems of `file`.
    fn problems_of(file: &ContinentalCups) -> Vec<Problem> {
        let mut problems = Problems::default();
        let checked = continental_cups(Some(file), &mut problems);
        problems.finish(checked).map_or_else(
            |invalid| invalid.0.into_iter().map(|found| found.problem).collect(),
            |_| Vec::new(),
        )
    }

    #[test]
    fn a_file_within_the_tables_is_the_world_s() {
        let mut problems = Problems::default();
        assert_eq!(
            continental_cups(Some(&cups()), &mut problems),
            Some(Some(cups()))
        );
        assert_eq!(continental_cups(None, &mut problems), Some(None));
        assert_eq!(problems.finish(Some(())), Ok(()));
    }

    #[test]
    fn past_the_tables_is_refused() {
        let limit = |limit| vec![Problem::ContinentalCups(limit)];
        let mut many = cups();
        many.cups = vec![many.cups[0].clone(); CUPS + 1];
        assert_eq!(problems_of(&many), limit(ContinentalLimit::Cups(CUPS + 1)));
        let mut rounds = cups();
        rounds.cups[0].rounds = vec![final_round(); ROUNDS + 1];
        assert_eq!(
            problems_of(&rounds),
            limit(ContinentalLimit::Rounds(0, ROUNDS + 1))
        );
        let mut groups = cups();
        groups.cups[0].rounds[0].groups = 8;
        groups.cups[0].rounds[0].group_size = 9;
        assert_eq!(problems_of(&groups), limit(ContinentalLimit::Groups(0, 0)));
        let mut route = cups();
        route.cups[0].rounds[0].places[2] = Route::Round { cup: 0, round: 8 };
        assert_eq!(problems_of(&route), limit(ContinentalLimit::Route(0, 0)));
        route = cups();
        route.cups[0].rounds[0].winners = Route::Round {
            cup: u8::try_from(CUPS).expect("16 cups"),
            round: 0,
        };
        assert_eq!(
            problems_of(&route),
            limit(ContinentalLimit::Route(0, 0)),
            "a route to a cup past the table"
        );
        let mut access = cups();
        access.access[0].cup = 1;
        assert_eq!(problems_of(&access), limit(ContinentalLimit::Access(0)));
        access = cups();
        access.access[0].entrant = AccessEntrant::Association {
            association: 128,
            club: AccessClub::Next,
        };
        assert_eq!(problems_of(&access), limit(ContinentalLimit::Access(0)));
        let mut holder = cups();
        holder.holders[0].round = 1;
        assert_eq!(problems_of(&holder), limit(ContinentalLimit::Holder(0)));
        holder = cups();
        holder.holders[0].of = HolderOf::Cup(2);
        assert_eq!(problems_of(&holder), limit(ContinentalLimit::Holder(0)));
        let mut forced = cups();
        forced.forced = Some(ForcedPlaces {
            entry: Some(ForcedEntry {
                at: ForcedRound { cup: 1, round: 0 },
                replacing: false,
            }),
            second: None,
            group_place: None,
        });
        assert_eq!(problems_of(&forced), limit(ContinentalLimit::Forced));
        forced.forced = Some(ForcedPlaces {
            entry: None,
            second: Some(ForcedRound { cup: 0, round: 8 }),
            group_place: None,
        });
        assert_eq!(
            problems_of(&forced),
            limit(ContinentalLimit::Forced),
            "a round past the table"
        );
        let mut empty = cups();
        empty.cups[0].rounds[0].kind = RoundKind::Groups;
        empty.cups[0].rounds[0].groups = 0;
        empty.cups[0].rounds[0].group_size = 4;
        assert_eq!(
            problems_of(&empty),
            limit(ContinentalLimit::Groups(0, 0)),
            "a group stage of no groups"
        );
    }
}
