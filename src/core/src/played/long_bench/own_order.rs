//! A friendly club's own order of its places (upstream src/long_bench.c `fr_find`,
//! `fr_eligible`, `fr_write_back`, `LongBench_FrActivate`, `LongBench_FrOrder`,
//! `LongBench_FrSwap`, `LongBench_FrRotate`; the Mod's fr_find, fr_ga, fr_sw_pm).
//!
//! In a friendly or a DIY competition's match with a long bench, offline, a world's club's places
//! are its 16 and its players past them: first its record's line-up, then its players 17.. in
//! their order. The pre-match screen (the view's) lists them all, swaps any two and rotates them
//! from a place on; the kick-off builds the match's team in that order. The record keeps its 16
//! in their new relative order (a player 17.. among the first places moves the record's next ones
//! up). Four clubs' orders are kept; one whose record was reordered elsewhere starts again from
//! it.

use openswos_common::TeamFileNumber;

use super::{CUSTOM_FILE, NATIONAL_FILES};

/// The clubs whose own orders are kept (`FR_CLUBS`).
const KEPT_CLUBS: usize = 4;

/// A club's places in its own order at most: its 16 and its players past them (`16 + SQX_MAX`).
const MOST_PLACES: usize = 30;

/// A record's line-up's places (`playerNumbers[16]`).
pub const LINE_UP: usize = 16;

/// No club (`0xFFFF`): a side without an own order.
const NO_CLUB: u16 = 0xFFFF;

/// A club's own order (upstream `FrOrder`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct OwnOrder {
    /// The club's team number (`team`).
    team: u16,
    /// Kept (`valid`).
    valid: bool,
    /// Its places: its 16 and its players past them (`n`).
    places: u8,
    /// Each place's file index: 0..15 its record's, 16.. its players past them (`order`).
    order: [u8; MOST_PLACES],
    /// Its record's line-up as last written (`rec`).
    record: [u8; LINE_UP],
}

/// A friendly club as its own order reads it.
#[derive(Debug)]
pub struct OrderClub<'a> {
    /// Its record's line-up (`playerNumbers`, of the team `GetTeamPointer` gives): written back
    /// as its own order changes.
    pub line_up: &'a mut [u8; LINE_UP],
    /// The indices (16..) of its players past its 16 a long bench brings, in order
    /// (`SquadExtras_BenchPlayer`'s).
    pub extras: &'a [u16],
}

/// The game a club's own order is asked in (`fr_eligible`'s globals).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrderGame {
    /// An online match (`NetplayMatch_Enabled`): the lobby has no pre-match screen.
    pub online: bool,
    /// A friendly's or a DIY competition's game (`_gameType` `GAME_TYPE_NO_GAME`,
    /// `GAME_TYPE_DIY`).
    pub friendly: bool,
    /// A training game (`_trainingGame`).
    pub training: bool,
}

/// A friendly's club as its own order is asked for (`fr_eligible`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrderCandidate {
    /// Its team file number (`countryNumber`).
    pub file: TeamFileNumber,
    /// The career club (`_careerTeam`).
    pub career: bool,
    /// A team made from a club (`CustomTeam_IsEdited`).
    pub edited: bool,
    /// Whether it has a player past its 16 a long bench brings (`SquadExtras_BenchPlayer`'s
    /// first: none in a world whose team files hold 16).
    pub extras: bool,
}

/// Whether a club keeps its own order of its places (upstream `fr_eligible`): offline, in a
/// friendly's or a DIY competition's game, not a training game; a world's club (not a custom
/// team, a national team, the career club or a team made from a club) with players past its 16.
/// A world whose team files hold 16 has none (upstream's `World_Current() != WORLD_2627` is the
/// data).
#[must_use]
pub fn keeps_own_order(game: OrderGame, club: &OrderCandidate) -> bool {
    let OrderGame {
        online,
        friendly,
        training,
    } = game;
    if online || !friendly || training {
        return false;
    }
    let TeamFileNumber(file) = club.file;
    if file == CUSTOM_FILE || NATIONAL_FILES.contains(&file) || club.career || club.edited {
        return false;
    }
    club.extras
}

/// The friendly clubs' own orders (upstream `s_fr`, `s_frNext`, `s_frActive`): the session's,
/// not saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendlyOrders {
    /// The orders kept (`s_fr`).
    orders: [OwnOrder; KEPT_CLUBS],
    /// The next one taken for a club not kept (`s_frNext`).
    next: usize,
    /// The match's two clubs whose orders are on, [`NO_CLUB`] for a side without
    /// (`s_frActive`).
    active: [u16; 2],
}

impl Default for FriendlyOrders {
    fn default() -> Self {
        Self {
            orders: [OwnOrder::default(); KEPT_CLUBS],
            next: 0,
            active: [NO_CLUB; 2],
        }
    }
}

impl FriendlyOrders {
    /// The match's clubs' own orders on (upstream `LongBench_FrActivate`): each of `clubs` that
    /// keeps one ([`keeps_own_order`] with a long bench: the caller's), none for the others.
    pub fn activate(&mut self, clubs: [Option<u16>; 2]) {
        self.active = clubs.map(|club| club.unwrap_or(NO_CLUB));
    }

    /// No club's own order on (upstream `LongBench_MatchEnd`'s).
    pub fn end(&mut self) {
        self.active = [NO_CLUB; 2];
    }

    /// Club `team`'s own order of its places (upstream `LongBench_FrOrder`): none unless it is
    /// on, or for no club (`club` none: `GetTeamPointer`'s none).
    pub fn order(&mut self, team: u16, club: Option<OrderClub<'_>>) -> Option<&[u8]> {
        let at = self.find(team, club.as_ref())?;
        let order = &self.orders[at];
        Some(&order.order[..usize::from(order.places)])
    }

    /// Places `a` and `b` of club `team`'s own order swapped, its record's line-up written back
    /// (upstream `LongBench_FrSwap`): false when it has none or a place is past them.
    pub fn swap(&mut self, team: u16, (a, b): (i16, i16), club: Option<OrderClub<'_>>) -> bool {
        let Some(club) = club else {
            return false;
        };
        let Some(at) = self.find(team, Some(&club)) else {
            return false;
        };
        let order = &mut self.orders[at];
        let places = usize::from(order.places);
        let (Ok(a), Ok(b)) = (usize::try_from(a), usize::try_from(b)) else {
            return false;
        };
        if a >= places || b >= places {
            return false;
        }
        order.order.swap(a, b);
        write_back(order, club.line_up);
        true
    }

    /// Club `team`'s own order rotated from place `from` (upstream `LongBench_FrRotate`: the
    /// place's player last, those after it one up), its record's line-up written back: false
    /// when it has none, true with nothing rotated from its last place or past it.
    pub fn rotate(&mut self, team: u16, from: u16, club: Option<OrderClub<'_>>) -> bool {
        let Some(club) = club else {
            return false;
        };
        let Some(at) = self.find(team, Some(&club)) else {
            return false;
        };
        let order = &mut self.orders[at];
        let places = usize::from(order.places);
        let from = usize::from(from);
        if from + 1 >= places {
            return true;
        }
        order.order[from..places].rotate_left(1);
        write_back(order, club.line_up);
        true
    }

    /// The kept order of club `team`, built from its record when not kept or when its record was
    /// reordered elsewhere (upstream `fr_find`): none unless it is on, or for no club.
    fn find(&mut self, team: u16, club: Option<&OrderClub<'_>>) -> Option<usize> {
        if team == NO_CLUB || !self.active.contains(&team) {
            return None;
        }
        let club = club?;
        let found = self
            .orders
            .iter()
            .position(|order| order.valid && order.team == team);
        let at = match found {
            Some(at) if self.orders[at].record == *club.line_up => return Some(at),
            Some(at) => at,
            None => {
                let at = self.next;
                self.next = (self.next + 1) % KEPT_CLUBS;
                at
            }
        };
        let mut order = OwnOrder {
            team,
            valid: true,
            places: 0,
            order: [0; MOST_PLACES],
            record: *club.line_up,
        };
        order.order[..LINE_UP].copy_from_slice(club.line_up);
        let extras = club.extras.iter().take(MOST_PLACES - LINE_UP);
        for (slot, &index) in order.order[LINE_UP..].iter_mut().zip(extras) {
            *slot = index.to_le_bytes()[0];
        }
        let count = LINE_UP + club.extras.len().min(MOST_PLACES - LINE_UP);
        order.places = u8::try_from(count).expect("30 places at most");
        self.orders[at] = order;
        Some(at)
    }
}

/// `order`'s record's 16 written back into `line_up` in their new relative order, the line-up
/// kept as last written (upstream `fr_write_back`).
fn write_back(order: &mut OwnOrder, line_up: &mut [u8; LINE_UP]) {
    let indices = order.order[..usize::from(order.places)]
        .iter()
        .filter(|&&index| usize::from(index) < LINE_UP);
    for (slot, &index) in line_up.iter_mut().zip(indices) {
        *slot = index;
    }
    order.record = *line_up;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A club's team number.
    const CLUB: u16 = 0x0105;

    /// Another's.
    const OTHER: u16 = 0x0207;

    /// A line-up in file order.
    fn line_up() -> [u8; LINE_UP] {
        std::array::from_fn(|at| u8::try_from(at).expect("16"))
    }

    #[test]
    fn a_club_keeps_its_own_order_offline_in_a_friendly_with_players_past_its_16() {
        let game = OrderGame {
            online: false,
            friendly: true,
            training: false,
        };
        let club = OrderCandidate {
            file: TeamFileNumber(8),
            career: false,
            edited: false,
            extras: true,
        };
        assert!(keeps_own_order(game, &club));
        for game in [
            OrderGame {
                online: true,
                ..game
            },
            OrderGame {
                friendly: false,
                ..game
            },
            OrderGame {
                training: true,
                ..game
            },
        ] {
            assert!(!keeps_own_order(game, &club), "{game:?}");
        }
        for club in [
            OrderCandidate {
                file: TeamFileNumber(CUSTOM_FILE),
                ..club
            },
            OrderCandidate {
                file: TeamFileNumber(80),
                ..club
            },
            OrderCandidate {
                file: TeamFileNumber(85),
                ..club
            },
            OrderCandidate {
                career: true,
                ..club
            },
            OrderCandidate {
                edited: true,
                ..club
            },
            OrderCandidate {
                extras: false,
                ..club
            },
        ] {
            assert!(!keeps_own_order(game, &club), "{club:?}");
        }
    }

    /// A club of the line-up `record` and the players past its 16 `extras`.
    fn club<'a>(record: &'a mut [u8; LINE_UP], extras: &'a [u16]) -> Option<OrderClub<'a>> {
        Some(OrderClub {
            line_up: record,
            extras,
        })
    }

    #[test]
    fn an_own_order_is_the_record_s_16_then_the_players_past_them_while_on() {
        let mut orders = FriendlyOrders::default();
        let mut record = line_up();
        let extras = [16, 18];
        assert_eq!(
            orders.order(CLUB, club(&mut record, &extras)),
            None,
            "not on"
        );
        orders.activate([None, Some(CLUB)]);
        assert_eq!(
            orders.order(OTHER, club(&mut record, &extras)),
            None,
            "not this one"
        );
        assert_eq!(orders.order(CLUB, None), None, "no team");
        let mut expected: Vec<u8> = (0..16).collect();
        expected.extend([16, 18]);
        assert_eq!(
            orders.order(CLUB, club(&mut record, &extras)),
            Some(expected.as_slice())
        );
        orders.end();
        assert_eq!(
            orders.order(CLUB, club(&mut record, &extras)),
            None,
            "the match over"
        );
    }

    #[test]
    fn a_swap_writes_the_record_s_16_back_in_their_new_order() {
        let mut orders = FriendlyOrders::default();
        orders.activate([Some(CLUB), None]);
        let mut record = line_up();
        let extras = [16, 17];
        // Player 17 (index 16) to the first place: the record's next ones one up.
        assert!(orders.swap(CLUB, (0, 16), club(&mut record, &extras)));
        let order = orders
            .order(CLUB, club(&mut record, &extras))
            .expect("kept")
            .to_vec();
        assert_eq!(&order[..3], &[16, 1, 2]);
        assert_eq!(order[16], 0);
        assert_eq!(&record[..3], &[1, 2, 3]);
        assert_eq!(record[15], 0, "player 1 last of the 16");
        assert!(
            !orders.swap(CLUB, (0, 18), club(&mut record, &extras)),
            "past them"
        );
        assert!(
            !orders.swap(CLUB, (-1, 0), club(&mut record, &extras)),
            "below them"
        );
        // Rotated from place 16: its player last.
        assert!(orders.rotate(CLUB, 16, club(&mut record, &extras)));
        let order = orders
            .order(CLUB, club(&mut record, &extras))
            .expect("kept")
            .to_vec();
        assert_eq!(&order[16..], &[17, 0]);
        assert!(
            orders.rotate(CLUB, 17, club(&mut record, &extras)),
            "its last place"
        );
        assert!(
            orders.rotate(CLUB, 40, club(&mut record, &extras)),
            "past them"
        );
        assert!(!orders.rotate(OTHER, 0, club(&mut record, &extras)), "none");
    }

    #[test]
    fn a_record_reordered_elsewhere_starts_its_order_again() {
        let mut orders = FriendlyOrders::default();
        orders.activate([Some(CLUB), None]);
        let mut record = line_up();
        let extras = [16];
        assert!(orders.swap(CLUB, (0, 16), club(&mut record, &extras)));
        record.swap(0, 1);
        let order = orders
            .order(CLUB, club(&mut record, &extras))
            .expect("kept")
            .to_vec();
        assert_eq!(
            &order[..2],
            &[record[0], record[1]],
            "from its record again"
        );
        assert_eq!(order[16], 16);
    }

    #[test]
    fn four_clubs_orders_are_kept_round_robin() {
        let mut orders = FriendlyOrders::default();
        let extras = [16];
        for team in 0..5_u16 {
            orders.activate([Some(team), None]);
            let mut record = line_up();
            let club = OrderClub {
                line_up: &mut record,
                extras: &extras,
            };
            assert!(orders.swap(team, (0, 1), Some(club)));
        }
        assert_eq!(orders.orders[0].team, 4, "the fifth over the first");
        assert_eq!(orders.orders[1].team, 1);
        assert_eq!(orders.next, 1);
    }
}
