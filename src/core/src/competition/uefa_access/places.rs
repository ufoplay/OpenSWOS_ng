//! The season's list (upstream src/uefa_access.c `rebalance` and its helpers `d`, `better`,
//! `rkey_less`, `up`, `best_of`, `skey`; the Mod's model.py `rebalance`, season.py
//! `slot_key`): the access list's rows of the associations present, the European Performance
//! Spots' places, the title holders' places taken, the rounds' totals rebalanced top-down from
//! the 36-club league phases.

use super::access_list::{
    ACCESS_LIST, CHAMPION, CUP_ONLY_RANK, CUP_WINNER, Place, ROW_44, ROW_CUP_ONLY,
};
use super::{Cup, HolderStatus, Input, LEAGUE_PHASE_CLUBS, LEAGUE_PLACES, RANK_SLOTS, Round};

/// A place's codes a coefficient is kept for (`CRC[NA][NL + 1]`).
pub(super) const CODES: usize = LEAGUE_PLACES + 2;

/// A team word's bits of its team file (the Mod's word: `file | ordinal << 8`).
const FILE_BITS: u16 = 0x00FF;

/// The first code of a place by league position (the champion's and the cup winner's below).
const FIRST_POSITION: u8 = 2;

/// A cup winner's code in the ranking of a rank's places: after every place (`99`).
const CUP_WINNER_LAST: u8 = 99;

/// The Champions League's league path's third round, twice its own clubs and the second round's
/// (`16`).
const CL_Q3_LEAGUE_PATH: i32 = 16;

/// The Champions League's champions path's third round's clubs (`t_q3`).
const CL_Q3_CHAMPIONS: i32 = 12;

/// The Champions League's champions path's second round's clubs (`t_q2`).
const CL_Q2_CHAMPIONS: i32 = 24;

/// The Champions League's champions path's play-off's clubs and third round's winners (`10`).
const CL_PO_CHAMPIONS: i32 = 10;

/// The Champions League's league path's play-off's losers into the Europa League's league phase
/// (`cl_lp_ls_losers`).
const CL_LEAGUE_PATH_LOSERS: i32 = 6;

/// The Champions League's champions path's play-off's losers (`cl_cp_po_losers`).
const CL_PO_LOSERS: i32 = 5;

/// The Conference League's champions path's play-off's winners (`w_poch`).
const CO_PO_CHAMPIONS_WINNERS: i32 = 5;

/// How far a slot key's cup is shifted.
const KEY_CUP_SHIFT: u32 = 24;

/// How far a slot key's class is shifted.
const KEY_CLASS_SHIFT: u32 = 16;

/// How far a slot key's round order is shifted.
const KEY_ORDER_SHIFT: u32 = 8;

/// A slot key's class: the champion's.
const CLASS_CHAMPION: u32 = 0;

/// A slot key's class: a Champions League place's.
const CLASS_CHAMPIONS_LEAGUE: u32 = 1;

/// A slot key's class: the cup winner's.
const CLASS_CUP_WINNER: u32 = 2;

/// A slot key's class: another place's.
const CLASS_OTHER: u32 = 3;

/// A place of the season's list: its association's rank, its round, its code (`E`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Entry {
    /// Its association's rank.
    pub rank: u8,
    /// Its round.
    pub round: Round,
    /// Its code.
    pub code: u8,
}

/// The club coefficient of each place, by rank and code (`CRC`).
pub(super) type Coefficients = [[u32; CODES]; RANK_SLOTS];

/// How a round's clubs are moved between rounds (`up`'s `bycoef`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Order {
    /// The best by club coefficient first (`better`).
    Coefficient,
    /// By rank (`rkey_less`): the cup winners first, then by rank, then by code.
    Rank,
}

/// The season's list: the access list's rows of the associations present (the cup-only
/// association's row wherever it ranks, a 44th association with a league the row of ranks 43
/// and 45), then each European Performance Spot's one more league-phase place, its association's
/// lower places shifting down.
pub(super) fn list(input: &Input<'_>) -> Vec<Entry> {
    let mut entries = Vec::new();
    for (index, row) in ACCESS_LIST.iter().enumerate() {
        let rank = index + 1;
        let association = &input.associations[rank];
        if !association.present {
            continue;
        }
        let cup_only = input.cup_only_file != 0
            && association.league[0].is_some_and(|club| {
                input.clubs[club.index()].id & FILE_BITS == u16::from(input.cup_only_file)
            });
        let row: &[Place] = if cup_only {
            ROW_CUP_ONLY
        } else if rank == CUP_ONLY_RANK && row.len() == ROW_CUP_ONLY.len() {
            ROW_44
        } else {
            row
        };
        let rank = u8::try_from(rank).expect("55 ranks");
        entries.extend(row.iter().map(|place| Entry {
            rank,
            round: place.round,
            code: place.code,
        }));
    }
    for &rank in &input.performance_spots {
        let present = input
            .associations
            .get(usize::from(rank))
            .is_some_and(|association| association.present);
        if rank == 0 || !present {
            continue;
        }
        // The last league-phase place by league position, 1 none.
        let mut last = 1;
        for entry in &entries {
            if entry.rank == rank
                && entry.round == Round::ClLs
                && entry.code >= FIRST_POSITION
                && entry.code > last
            {
                last = entry.code;
            }
        }
        for entry in &mut entries {
            if entry.rank == rank && entry.code >= FIRST_POSITION && entry.round != Round::ClLs {
                entry.code += 1;
            }
        }
        entries.push(Entry {
            rank,
            round: Round::ClLs,
            code: last + 1,
        });
    }
    entries
}

/// The clubs of `round` (`d`).
fn count(entries: &[Entry], round: Round) -> i32 {
    let clubs = entries.iter().filter(|entry| entry.round == round).count();
    i32::try_from(clubs).expect("a few hundred places")
}

/// `entry`'s club coefficient.
fn coefficient(coefficients: &Coefficients, entry: &Entry) -> u32 {
    coefficients
        .get(usize::from(entry.rank))
        .and_then(|codes| codes.get(usize::from(entry.code)))
        .copied()
        .unwrap_or(0)
}

/// Whether `a` is better than `b` by (coefficient, -rank, -code) (`better`).
fn better(coefficients: &Coefficients, a: &Entry, b: &Entry) -> bool {
    let (ca, cb) = (coefficient(coefficients, a), coefficient(coefficients, b));
    if ca != cb {
        return ca > cb;
    }
    if a.rank != b.rank {
        return a.rank < b.rank;
    }
    a.code < b.code
}

/// Whether `a` comes before `b` by (not a cup winner, rank, code) (`rkey_less`).
fn rank_less(a: &Entry, b: &Entry) -> bool {
    let (wa, wb) = (a.code != CUP_WINNER, b.code != CUP_WINNER);
    if wa != wb {
        return !wa;
    }
    if a.rank != b.rank {
        return a.rank < b.rank;
    }
    a.code < b.code
}

/// Whether `a` comes before `b` by `order`.
fn before(coefficients: &Coefficients, order: Order, a: &Entry, b: &Entry) -> bool {
    match order {
        Order::Coefficient => better(coefficients, a, b),
        Order::Rank => rank_less(a, b),
    }
}

/// `moves` clubs between `low` and `high` (`up`): for a negative count the last of `high`
/// down, for a positive one the first of `low` up, by `order`; none left, done.
fn up(
    (entries, coefficients): (&mut [Entry], &Coefficients),
    (low, high): (Round, Round),
    moves: i32,
    order: Order,
) {
    let (from, to) = if moves < 0 { (high, low) } else { (low, high) };
    for _ in 0..moves.unsigned_abs() {
        let mut pick: Option<usize> = None;
        for (index, entry) in entries.iter().enumerate() {
            if entry.round != from {
                continue;
            }
            let take = pick.is_none_or(|at| {
                let current = &entries[at];
                if moves < 0 {
                    before(coefficients, order, current, entry)
                } else {
                    before(coefficients, order, entry, current)
                }
            });
            if take {
                pick = Some(index);
            }
        }
        let Some(at) = pick else {
            return;
        };
        entries[at].round = to;
    }
}

/// The best place by coefficient of those `wanted` (`best_of`).
fn best_of(
    entries: &[Entry],
    coefficients: &Coefficients,
    wanted: impl Fn(&Entry) -> bool,
) -> Option<usize> {
    let mut pick: Option<usize> = None;
    for (index, entry) in entries.iter().enumerate() {
        if wanted(entry) && pick.is_none_or(|at| better(coefficients, entry, &entries[at])) {
            pick = Some(index);
        }
    }
    pick
}

/// Whether `entry` is a Champions League qualifying place (`p_clq`).
fn champions_qualifying(entry: &Entry) -> bool {
    entry.round > Round::ClLs && entry.round < Round::ElLs
}

/// The season's totals (`rebalance`'s, its `totals` set): each title holder in the league phase
/// its domestic place gives (`status` [`HolderStatus::League`]) frees a place, the best of the
/// round below taking it; then the rounds' clubs moved so each round's ties fill the next round
/// from the 36-club league phases down. The Champions League's first round's losers dropping to
/// the Conference League's second round's champions path (`x_split`; the others to its third).
pub(super) fn rebalance(
    entries: &mut [Entry],
    coefficients: &Coefficients,
    status: [HolderStatus; 3],
) -> i32 {
    let [champions, europa, conference] = status;
    if champions == HolderStatus::League
        && let Some(at) = best_of(entries, coefficients, |entry| {
            entry.code == CHAMPION
                && matches!(
                    entry.round,
                    Round::ClPo | Round::ClQ3 | Round::ClQ2 | Round::ClQ1
                )
        })
    {
        entries[at].round = Round::ClLs;
    }
    if europa == HolderStatus::League {
        let mut top = [0u8; RANK_SLOTS];
        for entry in entries.iter() {
            if champions_qualifying(entry) && entry.code != CHAMPION {
                let rank = usize::from(entry.rank);
                let key = if entry.code == CUP_WINNER {
                    CUP_WINNER_LAST
                } else {
                    entry.code
                };
                let current = if top[rank] == CUP_WINNER {
                    CUP_WINNER_LAST
                } else {
                    top[rank]
                };
                if current == 0 || key < current {
                    top[rank] = entry.code;
                }
            }
        }
        if let Some(at) = best_of(entries, coefficients, |entry| {
            champions_qualifying(entry)
                && (entry.code == CHAMPION || entry.code == top[usize::from(entry.rank)])
        }) {
            entries[at].round = Round::ClLs;
        }
    }
    if conference == HolderStatus::League
        && let Some(at) = best_of(entries, coefficients, |entry| {
            entry.round > Round::ElLs && entry.round < Round::CoLs
        })
    {
        entries[at].round = Round::ElLs;
    }
    let moves =
        CL_Q3_LEAGUE_PATH - 2 * count(entries, Round::ClQ3Nc) - count(entries, Round::ClQ2Nc);
    up(
        (entries, coefficients),
        (Round::ClQ2Nc, Round::ClQ3Nc),
        moves,
        Order::Coefficient,
    );
    while count(entries, Round::ClPo) < CL_PO_CHAMPIONS - CL_Q3_CHAMPIONS / 2 {
        let Some(low) = [Round::ClQ3, Round::ClQ2, Round::ClQ1]
            .into_iter()
            .find(|&round| count(entries, round) != 0)
        else {
            break;
        };
        if let Some(at) = best_of(entries, coefficients, |entry| entry.round == low) {
            entries[at].round = Round::ClPo;
        }
    }
    let moves = 2 * CL_Q2_CHAMPIONS - 2 * count(entries, Round::ClQ2) - count(entries, Round::ClQ1);
    up(
        (entries, coefficients),
        (Round::ClQ1, Round::ClQ2),
        moves,
        Order::Coefficient,
    );
    let cl_q1_losers = count(entries, Round::ClQ1) / 2;
    let cl_q2_league_losers = count(entries, Round::ClQ2Nc) / 2;
    let cl_q3_losers = CL_Q3_CHAMPIONS / 2;
    let cl_q2_losers = CL_Q2_CHAMPIONS / 2;
    let europa_holder = i32::from(conference == HolderStatus::Own);
    let phase = i32::try_from(LEAGUE_PHASE_CLUBS).expect("36 clubs");
    let w_po =
        phase - count(entries, Round::ElLs) - europa_holder - CL_LEAGUE_PATH_LOSERS - CL_PO_LOSERS;
    let w_q3_champions = cl_q2_losers / 2;
    let w_q3 = 2 * w_po - count(entries, Round::ElPo) - cl_q3_losers - w_q3_champions;
    let w_q2 = 2 * w_q3 - count(entries, Round::ElQ3) - cl_q2_league_losers;
    let moves = 2 * (2 * w_q2) - 2 * count(entries, Round::ElQ2) - count(entries, Round::ElQ1);
    up(
        (entries, coefficients),
        (Round::ElQ1, Round::ElQ2),
        moves,
        Order::Rank,
    );
    let el_q1_losers = count(entries, Round::ElQ1) / 2;
    let co_q3_champions = 2 * CO_PO_CHAMPIONS_WINNERS - w_q3_champions;
    let split = (2 * (cl_q1_losers - 2 * co_q3_champions))
        .max(0)
        .min(cl_q1_losers);
    let co_po = phase - count(entries, Round::CoLs) - CO_PO_CHAMPIONS_WINNERS - w_po;
    let co_q3 = 2 * co_po - count(entries, Round::CoPo) - w_q3;
    let co_q2 = 2 * co_q3 - count(entries, Round::CoQ3) - w_q2;
    let moves = 2 * (2 * co_q2)
        - 2 * count(entries, Round::CoQ2)
        - 2 * el_q1_losers
        - count(entries, Round::CoQ1);
    up(
        (entries, coefficients),
        (Round::CoQ1, Round::CoQ2),
        moves,
        Order::Rank,
    );
    split
}

/// A place's key in its association's order (`skey`; season.py `slot_key`): its cup; the
/// champion, a Champions League place, the cup winner, another place; its round's order; its
/// code for a place by league position.
pub(super) fn slot_key(entry: &Entry) -> u32 {
    let cup = entry.round.cup();
    let class = match entry.code {
        CHAMPION => CLASS_CHAMPION,
        CUP_WINNER => CLASS_CUP_WINNER,
        _ if cup == Cup::Champions => CLASS_CHAMPIONS_LEAGUE,
        _ => CLASS_OTHER,
    };
    let position = if entry.code >= FIRST_POSITION {
        u32::from(entry.code)
    } else {
        0
    };
    (u32::try_from(cup.index()).expect("3 cups") << KEY_CUP_SHIFT)
        | (class << KEY_CLASS_SHIFT)
        | (u32::from(entry.round.order()) << KEY_ORDER_SHIFT)
        | position
}

#[cfg(test)]
mod tests {
    use super::super::{Association, Club, SeenClub};
    use super::*;

    /// An input of the associations of `ranks`, each its league's champion club (of team file
    /// its rank) and no other.
    fn input(ranks: &[usize]) -> Input<'static> {
        let mut associations = [Association::default(); RANK_SLOTS];
        let mut clubs = Vec::new();
        for &rank in ranks {
            let index = u16::try_from(clubs.len()).expect("a few");
            associations[rank].present = true;
            associations[rank].league[0] = Some(Club(index));
            clubs.push(SeenClub {
                id: u16::try_from(rank).expect("a rank"),
                rank: u8::try_from(rank).expect("a rank"),
                coefficient: 0,
                strength: 0,
            });
        }
        Input {
            seed: 0,
            associations,
            performance_spots: [0; 2],
            holders: [None; 3],
            clubs,
            manager: None,
            force: None,
            cup_only_file: 0,
        }
    }

    #[test]
    fn an_absent_association_has_no_places() {
        let entries = list(&input(&[1, 3]));
        assert_eq!(entries.len(), 14);
        assert!(
            entries
                .iter()
                .all(|entry| entry.rank == 1 || entry.rank == 3)
        );
    }

    #[test]
    fn a_performance_spot_adds_a_league_phase_place() {
        let mut spot = input(&[1]);
        spot.performance_spots = [1, 0];
        let entries = list(&spot);
        assert_eq!(entries.len(), 8);
        let last = entries.last().expect("a place");
        assert_eq!((last.round, last.code), (Round::ClLs, 5));
        let shifted: Vec<u8> = entries
            .iter()
            .filter(|entry| entry.round != Round::ClLs && entry.code >= FIRST_POSITION)
            .map(|entry| entry.code)
            .collect();
        assert_eq!(shifted, [7, 6]);
    }

    #[test]
    fn the_cup_only_association_takes_its_row() {
        let mut cup_only = input(&[10, 44]);
        cup_only.cup_only_file = 10;
        let entries = list(&cup_only);
        let tenth: Vec<_> = entries.iter().filter(|entry| entry.rank == 10).collect();
        assert_eq!(tenth.len(), 1);
        assert_eq!((tenth[0].round, tenth[0].code), (Round::CoQ1, CUP_WINNER));
        let row_44: Vec<_> = entries.iter().filter(|entry| entry.rank == 44).collect();
        assert_eq!(row_44.len(), ROW_44.len());
    }

    #[test]
    fn better_is_by_coefficient_then_rank_then_code() {
        let mut coefficients = [[0; CODES]; RANK_SLOTS];
        coefficients[2][0] = 5;
        let a = Entry {
            rank: 2,
            round: Round::ClQ1,
            code: 0,
        };
        let b = Entry {
            rank: 1,
            round: Round::ClQ1,
            code: 0,
        };
        let c = Entry {
            rank: 1,
            round: Round::ClQ1,
            code: 3,
        };
        assert!(better(&coefficients, &a, &b));
        assert!(better(&coefficients, &b, &c));
        assert!(!better(&coefficients, &c, &c));
    }

    #[test]
    fn rank_order_puts_cup_winners_first() {
        let winner = Entry {
            rank: 9,
            round: Round::ElQ1,
            code: CUP_WINNER,
        };
        let place = Entry {
            rank: 1,
            round: Round::ElQ1,
            code: 2,
        };
        assert!(rank_less(&winner, &place));
        assert!(!rank_less(&place, &winner));
    }

    #[test]
    fn up_moves_the_best_up_and_the_worst_down() {
        let coefficients = [[0; CODES]; RANK_SLOTS];
        let mut entries = [
            Entry {
                rank: 3,
                round: Round::ClQ1,
                code: 0,
            },
            Entry {
                rank: 2,
                round: Round::ClQ1,
                code: 0,
            },
        ];
        up(
            (&mut entries, &coefficients),
            (Round::ClQ1, Round::ClQ2),
            1,
            Order::Coefficient,
        );
        assert_eq!(entries[1].round, Round::ClQ2);
        up(
            (&mut entries, &coefficients),
            (Round::ClQ1, Round::ClQ2),
            -1,
            Order::Coefficient,
        );
        assert_eq!(entries[1].round, Round::ClQ1);
        up(
            (&mut entries, &coefficients),
            (Round::ClQ1, Round::ClQ2),
            3,
            Order::Rank,
        );
        assert!(entries.iter().all(|entry| entry.round == Round::ClQ2));
    }

    #[test]
    fn a_slot_key_orders_by_cup_class_round_and_code() {
        let champion = Entry {
            rank: 1,
            round: Round::ClLs,
            code: CHAMPION,
        };
        let second = Entry {
            rank: 1,
            round: Round::ClLs,
            code: 2,
        };
        let winner = Entry {
            rank: 1,
            round: Round::ElLs,
            code: CUP_WINNER,
        };
        let fifth = Entry {
            rank: 1,
            round: Round::ElLs,
            code: 5,
        };
        assert!(slot_key(&champion) < slot_key(&second));
        assert!(slot_key(&second) < slot_key(&winner));
        assert!(slot_key(&winner) < slot_key(&fifth));
        assert_eq!(
            slot_key(&fifth),
            1 << KEY_CUP_SHIFT | CLASS_OTHER << KEY_CLASS_SHIFT | 5
        );
    }

    #[test]
    fn a_full_list_rebalances_to_its_totals() {
        let ranks: Vec<usize> = (1..RANK_SLOTS).collect();
        let world = input(&ranks);
        let mut entries = list(&world);
        let coefficients = [[0; CODES]; RANK_SLOTS];
        let split = rebalance(&mut entries, &coefficients, [HolderStatus::NoHolder; 3]);
        assert!(split >= 0);
        assert_eq!(
            count(&entries, Round::ClQ3Nc) * 2 + count(&entries, Round::ClQ2Nc),
            16
        );
        assert_eq!(
            count(&entries, Round::ClQ2) * 2 + count(&entries, Round::ClQ1),
            48
        );
    }
}
