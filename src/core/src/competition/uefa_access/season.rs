//! A qualifying season (upstream src/uefa_access.c `uq_season`): where the title holders would
//! qualify domestically, the places' club coefficients, the season's list rebalanced, each
//! place's club; the rounds played in their order; a small world's short league phases filled
//! with the best clubs left; the career club's place held by a stand-in while it has ties to
//! play; the game's lists; the state written, every club the career club may meet listed.

use super::assign::assign;
use super::places::{CODES, Coefficients, Entry, list, rebalance};
use super::rounds::{Lcg, Rounds, seeded_before};
use super::state::{MARK, QualifyingState, Resolution};
use super::{
    ALL_CUPS, CUPS, Club, Cup, HolderStatus, Input, LEAGUE_PHASE_CLUBS, MANAGER_TIES,
    QualifyingError, RANK_SLOTS, Round, Season,
};

/// The rounds in their playing order (`SCHED`): its weeks' rounds, the first round's first.
const SCHEDULE: [&[Round]; 4] = [
    &[Round::ClQ1, Round::ElQ1, Round::CoQ1],
    &[
        Round::ClQ2,
        Round::ClQ2Nc,
        Round::ElQ2,
        Round::CoQ2,
        Round::CoQ2Ch,
    ],
    &[
        Round::ClQ3,
        Round::ClQ3Nc,
        Round::ElQ3,
        Round::ElQ3Ch,
        Round::CoQ3,
        Round::CoQ3Ch,
    ],
    &[
        Round::ClPo,
        Round::ClPoNc,
        Round::ElPo,
        Round::CoPo,
        Round::CoPoCh,
    ],
];

/// The league phase each title holder playing its own place enters (`HR`): the Champions
/// League's and the Europa League's the Champions League's, the Conference League's the Europa
/// League's.
const HOLDER_PHASES: [Round; CUPS] = [Round::ClLs, Round::ClLs, Round::ElLs];

/// The list each title holder is appended to at the season's end (`ROUTE`).
const HOLDER_LISTS: [Cup; CUPS] = [Cup::Champions, Cup::Champions, Cup::Europa];

/// The clubs with a record (`s_rec[550]`): a stand-in or a list's fill-in is one of them.
const RECORDED: usize = 550;

/// The career club's results' sequences walked for its possible opponents (2⁶).
const SEQUENCES: u32 = 64;

/// The possible opponents kept at most (`pot[16]`).
const OPPONENTS: usize = 16;

/// The qualifying season of `input` (`uq_season`), its bracket and lists into `state` (its
/// career club's ties none played).
///
/// # Errors
///
/// [`QualifyingError`] for more clubs seen than a club's index holds, or a club referred to past
/// them.
pub fn season(input: &Input<'_>, state: &mut QualifyingState) -> Result<Season, QualifyingError> {
    check(input)?;
    state.mark = 0;
    state.bracket.clear();
    state.ties_played = 0;
    state.results = 0;
    state.stand_in = 0;
    let club_count = input.clubs.len();
    let mut round_of: Vec<Option<Round>> = vec![None; club_count];

    let mut own = [None; CUPS];
    let domestic = list(input);
    let clubs = assign(input, &domestic, &own);
    let mut status = [HolderStatus::NoHolder; CUPS];
    for cup in ALL_CUPS {
        let Some(holder) = input.holders[cup.index()] else {
            continue;
        };
        let place = domestic
            .iter()
            .zip(&clubs)
            .filter(|&(_, &club)| club == Some(holder))
            .map(|(entry, _)| entry.round)
            .next_back();
        let league = match cup {
            Cup::Champions | Cup::Europa => place == Some(Round::ClLs),
            Cup::Conference => matches!(place, Some(Round::ElLs | Round::ClLs)),
        };
        status[cup.index()] = if league {
            HolderStatus::League
        } else {
            own[cup.index()] = Some(holder);
            HolderStatus::Own
        };
    }
    let clubs = assign(input, &domestic, &own);
    let coefficients = coefficients(input, &domestic, &clubs);
    let mut entries = list(input);
    let split = rebalance(&mut entries, &coefficients, status);
    let clubs = assign(input, &entries, &own);

    let mut rounds = Rounds {
        input,
        clubs: Default::default(),
        rng: Lcg(input.seed),
        split,
        last: vec![None; club_count],
        manager_ties: Vec::new(),
        bracket: &mut state.bracket,
    };
    for rank in 1..RANK_SLOTS {
        for (entry, club) in entries.iter().zip(&clubs) {
            if usize::from(entry.rank) == rank
                && let Some(club) = *club
            {
                rounds.add(entry.round, club);
                round_of[club.index()] = Some(entry.round);
            }
        }
    }
    let manager = input.manager;
    if let (Some(manager), Some(force)) = (manager, input.force)
        && force != Round::ClLs
    {
        for round in &mut rounds.clubs {
            let mut index = 0;
            while index < round.len() {
                if round[index] == manager {
                    round.swap_remove(index);
                }
                index += 1;
            }
        }
        rounds.add(force, manager);
        round_of[manager.index()] = Some(force);
    }
    for cup in ALL_CUPS {
        if let Some(holder) = own[cup.index()] {
            let phase = HOLDER_PHASES[cup.index()];
            rounds.add(phase, holder);
            round_of[holder.index()] = Some(phase);
        }
    }
    for week in SCHEDULE {
        for &round in week {
            rounds.play(round);
        }
    }

    let mut taken = vec![false; club_count];
    for cup in ALL_CUPS {
        for club in &rounds.clubs[cup.league_phase().index()] {
            taken[club.index()] = true;
        }
    }
    let mut stand_in = None;
    let mut stand_in_cup = Cup::Champions;
    let mut league_phases: [Vec<Club>; CUPS] = Default::default();
    let manager_qualifying = manager.filter(|manager| {
        !rounds.manager_ties.is_empty()
            && !matches!(
                round_of[manager.index()],
                Some(Round::ClLs | Round::ElLs | Round::CoLs)
            )
    });
    for cup in ALL_CUPS {
        let phase = cup.league_phase();
        while rounds.clubs[phase.index()].len() < LEAGUE_PHASE_CLUBS {
            let Some(best) = best_left(input, &taken, club_count) else {
                break;
            };
            taken[best.index()] = true;
            rounds.add(phase, best);
        }
        let clubs = &mut rounds.clubs[phase.index()];
        clubs.truncate(LEAGUE_PHASE_CLUBS);
        if let Some(manager) = manager_qualifying {
            for slot in clubs.iter_mut() {
                if *slot == manager
                    && let Some(best) = best_left(input, &taken, RECORDED)
                {
                    taken[best.index()] = true;
                    *slot = best;
                    stand_in = Some(best);
                    stand_in_cup = cup;
                }
            }
        }
        league_phases[cup.index()] = clubs.clone();
    }

    let mut keeps = [false; CUPS];
    if let Some(holder) = input.holders[Cup::Conference.index()]
        && status[Cup::Conference.index()] == HolderStatus::League
    {
        keeps[Cup::Conference.index()] = league_phases[Cup::Champions.index()].contains(&holder);
    }
    let routed: Vec<(Club, Cup)> = ALL_CUPS
        .iter()
        .filter(|cup| !keeps[cup.index()])
        .filter_map(|&cup| {
            input.holders[cup.index()].map(|holder| (holder, HOLDER_LISTS[cup.index()]))
        })
        .collect();
    let mut taken = vec![false; club_count];
    for &(holder, _) in &routed {
        taken[holder.index()] = true;
    }
    let mut lists: [Vec<Club>; CUPS] = Default::default();
    let wanted =
        |cup: Cup| LEAGUE_PHASE_CLUBS - routed.iter().filter(|&&(_, list)| list == cup).count();
    for cup in ALL_CUPS {
        let want = wanted(cup);
        for &club in &league_phases[cup.index()] {
            if lists[cup.index()].len() >= want {
                break;
            }
            if !taken[club.index()] {
                taken[club.index()] = true;
                lists[cup.index()].push(club);
            }
        }
    }
    for cup in ALL_CUPS {
        let want = wanted(cup);
        while lists[cup.index()].len() < want {
            let Some(best) = best_left(input, &taken, RECORDED) else {
                break;
            };
            taken[best.index()] = true;
            lists[cup.index()].push(best);
        }
    }

    let manager_ties = std::mem::take(&mut rounds.manager_ties);
    let last = std::mem::take(&mut rounds.last);
    let id = |club: Club| input.clubs[club.index()].id;
    state.manager = manager.map_or(0, id);
    state.stand_in = stand_in.map_or(0, id);
    state.stand_in_cup = stand_in_cup;
    for cup in ALL_CUPS {
        let list = &lists[cup.index()];
        state.list_counts[cup.index()] = u8::try_from(list.len()).expect("36 clubs");
        for (slot, &club) in state.lists[cup.index()].iter_mut().zip(list) {
            *slot = id(club);
        }
    }
    state.mark = MARK;
    let opponents = if state.manager != 0 && !manager_ties.is_empty() {
        opponents(state)
    } else {
        Vec::new()
    };
    Ok(Season {
        league_phases,
        status,
        entries: entries.len(),
        round_of,
        last,
        manager_ties,
        stand_in,
        lists,
        keeps,
        opponents,
    })
}

/// Whether every club `input` refers to is one of its clubs.
fn check(input: &Input<'_>) -> Result<(), QualifyingError> {
    let count = input.clubs.len();
    if u16::try_from(count).is_err() {
        return Err(QualifyingError::TooManyClubs(count));
    }
    let referred = input
        .associations
        .iter()
        .flat_map(|association| {
            association
                .league
                .iter()
                .chain([&association.cup, &association.league_cup])
        })
        .chain(&input.holders)
        .chain([&input.manager]);
    for club in referred.flatten() {
        if club.index() >= count {
            return Err(QualifyingError::ClubPastClubs(club.0));
        }
    }
    Ok(())
}

/// The club coefficient of each place of `entries` its club's (`CRC`).
fn coefficients(input: &Input<'_>, entries: &[Entry], clubs: &[Option<Club>]) -> Coefficients {
    let mut coefficients: Coefficients = [[0; CODES]; RANK_SLOTS];
    for (entry, club) in entries.iter().zip(clubs) {
        if let Some(club) = club
            && let Some(slot) = coefficients
                .get_mut(usize::from(entry.rank))
                .and_then(|codes| codes.get_mut(usize::from(entry.code)))
        {
            *slot = input.clubs[club.index()].coefficient;
        }
    }
    coefficients
}

/// The best club by seeding of the first `within` clubs, not `taken`, with a team word.
fn best_left(input: &Input<'_>, taken: &[bool], within: usize) -> Option<Club> {
    let mut best: Option<Club> = None;
    for (index, (seen, &taken)) in input.clubs.iter().zip(taken).take(within).enumerate() {
        let club = Club(u16::try_from(index).expect("checked clubs"));
        if !taken && seen.id != 0 && best.is_none_or(|best| seeded_before(input, club, best)) {
            best = Some(club);
        }
    }
    best
}

/// Every club the career club may meet, whatever its results (`UQ_R.pot`): each of the 64
/// sequences of its first 6 ties' results walked.
fn opponents(state: &QualifyingState) -> Vec<u16> {
    let mut opponents = Vec::new();
    for sequence in 0..SEQUENCES {
        let mut results = 0u8;
        for played in 0..MANAGER_TIES {
            let played = u8::try_from(played).expect("6 ties");
            let Resolution::Next { opponent, .. } = state.resolve_with(played, results) else {
                break;
            };
            if !opponents.contains(&opponent) && opponents.len() < OPPONENTS {
                opponents.push(opponent);
            }
            let bit = u8::try_from(sequence >> played & 1).expect("a bit");
            results |= bit << played;
        }
    }
    opponents
}

#[cfg(test)]
mod tests {
    use super::super::{Association, SeenClub};
    use super::*;

    /// A world of `ranks` associations, each with 9 league clubs and its cup won by its fourth;
    /// clubs' coefficients and strengths falling by rank and place.
    fn world(ranks: usize) -> Input<'static> {
        let mut associations = [Association::default(); RANK_SLOTS];
        let mut clubs = Vec::new();
        for (rank, association) in associations.iter_mut().enumerate().skip(1).take(ranks) {
            association.present = true;
            for place in 0..super::super::LEAGUE_PLACES {
                let index = u16::try_from(clubs.len()).expect("a few hundred");
                association.league[place] = Some(Club(index));
                let file = u16::try_from(rank).expect("a rank");
                let ordinal = u16::try_from(place).expect("a place");
                clubs.push(SeenClub {
                    id: file | ordinal << 8,
                    rank: u8::try_from(rank).expect("a rank"),
                    coefficient: u32::try_from(10_000 - 100 * rank - place).expect("positive"),
                    strength: u32::try_from(4000 - 50 * rank - 10 * place).expect("positive"),
                });
            }
            association.cup = association.league[3];
        }
        Input {
            seed: 0x1234_5678,
            associations,
            performance_spots: [2, 5],
            holders: [None; CUPS],
            clubs,
            manager: None,
            force: None,
            cup_only_file: 0,
        }
    }

    #[test]
    fn a_full_world_fills_its_three_league_phases() {
        let world = world(55);
        let mut state = QualifyingState::default();
        let season = season(&world, &mut state).expect("a season");
        for cup in ALL_CUPS {
            assert_eq!(season.league_phases[cup.index()].len(), LEAGUE_PHASE_CLUBS);
            assert_eq!(season.lists[cup.index()].len(), LEAGUE_PHASE_CLUBS);
        }
        assert_eq!(state.mark, MARK);
        assert!(!state.bracket.is_empty());
        assert!(season.opponents.is_empty());
    }

    #[test]
    fn a_small_world_fills_its_league_phases_with_the_best_left() {
        let world = world(6);
        let mut state = QualifyingState::default();
        let season = season(&world, &mut state).expect("a season");
        let phases: usize = season.league_phases.iter().map(Vec::len).sum();
        assert_eq!(phases, 54, "every club seen, none twice");
    }

    #[test]
    fn the_career_club_s_ties_are_its_own() {
        let mut world = world(55);
        world.manager = world.associations[30].league[0];
        let mut state = QualifyingState::default();
        let season = season(&world, &mut state).expect("a season");
        assert!(!season.manager_ties.is_empty());
        assert_eq!(state.manager, 30);
        assert!(season.stand_in.is_some() || season.manager_ties.iter().any(|tie| !tie.won));
        assert!(!season.opponents.is_empty());
        assert_eq!(
            season.opponents[0],
            world.clubs[season.manager_ties[0].opponent.index()].id
        );
    }

    #[test]
    fn holders_take_their_own_places() {
        let mut world = world(55);
        world.holders = [world.associations[40].league[0], None, None];
        let mut state = QualifyingState::default();
        let season = season(&world, &mut state).expect("a season");
        assert_eq!(season.status[0], HolderStatus::Own);
        assert_eq!(season.status[1], HolderStatus::NoHolder);
        let holder = world.holders[0].expect("a holder");
        assert!(season.league_phases[0].contains(&holder));
        assert!(
            !season.lists[0].contains(&holder),
            "the season's end appends it"
        );
        assert_eq!(season.lists[0].len(), LEAGUE_PHASE_CLUBS - 1);
    }

    #[test]
    fn a_club_past_the_clubs_is_refused() {
        let mut world = world(2);
        world.manager = Some(Club(500));
        let mut state = QualifyingState::default();
        assert_eq!(
            season(&world, &mut state),
            Err(QualifyingError::ClubPastClubs(500))
        );
    }
}
