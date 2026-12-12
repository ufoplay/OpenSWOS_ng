//! The season end's qualifying rounds (upstream `UefaQual_Fill`, the Mod's `uq_fill`): the
//! holders, the European Performance Spots, the seed, the career club, the rounds played, the
//! lists' entrants.

use super::{
    CLUBS, LAST_RANK, QualifyingWorld, SeasonTie, UefaQualifying, UefaQualifyingError, association,
    club_at, names_a_team, swapped,
};
use openswos_competition::uefa_access::{
    ALL_CUPS, Association, CUPS, Cup, Input, RANK_SLOTS, RECORDED, season,
};
use openswos_competition::uefa_coef::{CloseError, Coefficients, Holders, SEASONS};
use openswos_sim::RECORD_LEN;

/// The seed's factor for each club (`seed * 31u`).
const SEED_FACTOR: u32 = 31;

/// The season end's lists filled (`UefaQual_Fill`'s appends, `UefaQual_Listed`,
/// `UefaQual_KeepsUeclHolder`): each entrant's cup and record, in order (the title holders join
/// after); whether the Conference League's holder is in a list already.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filled {
    /// The entrants, each its cup and record.
    pub entrants: Vec<(Cup, [u8; RECORD_LEN])>,
    /// Whether the Conference League's holder is in a list already.
    pub keeps_conference_holder: bool,
}

impl UefaQualifying {
    /// The season end's qualifying rounds, once its countries are seen (`UefaQual_Fill`): each
    /// title holder of `holders` (our team numbers) the club seen of its team word, else its own
    /// slot past them, ranked by its association; the 2 European Performance Spots the best two
    /// of the ranking's first 55 by the season just ended (the coefficients' ring's last); the
    /// seed of every club; the career club (`club`, none for a national coach's career) its last
    /// slot seen with a record (a place past 9th's too). The season played over the bracket (`season`), the career club's first tie
    /// kept for the season's start and its possible opponents' records due to the pool; each
    /// list's clubs with a record, but the holders that join after, the entrants.
    ///
    /// # Errors
    ///
    /// [`UefaQualifyingError`]'s: the coefficients' ring past its seasons, the season's.
    pub fn fill(
        &mut self,
        world: &QualifyingWorld<'_>,
        coefficients: &Coefficients,
        holders: Holders,
        club: Option<u16>,
    ) -> Result<Filled, UefaQualifyingError> {
        if !self.on {
            return Ok(Filled::default());
        }
        self.on = false;
        let coefficient_world = &world.coefficients;
        let mut title_holders = [None; CUPS];
        for (cup, (&holder, slot)) in holders.iter().zip(&mut title_holders).enumerate() {
            if !names_a_team(holder) {
                continue;
            }
            let id = swapped(holder);
            let at = match self.clubs[..RECORDED].iter().position(|seen| seen.id == id) {
                Some(at) => at,
                None => {
                    let at = RECORDED + cup;
                    let country = association(coefficient_world, holder);
                    let unseen = &mut self.clubs[at];
                    unseen.id = id;
                    if let Some(rank) = self.ranking.iter().rposition(|&ranked| ranked == country) {
                        unseen.rank = u8::try_from(rank + 1).expect("64 associations ranked");
                    }
                    at
                }
            };
            *slot = Some(club_at(at));
        }
        let performance_spots = self.performance_spots(coefficients)?;
        let seed = self.clubs[..self.count()].iter().fold(0u32, |seed, seen| {
            seed.wrapping_mul(SEED_FACTOR)
                .wrapping_add(u32::from(seen.id))
                .wrapping_add(seen.strength)
        });
        let manager = club.and_then(|club| {
            let id = swapped(club);
            self.recorded()
                .rev()
                .find(|(_, seen)| seen.id != 0 && seen.id == id)
                .map(|(slot, _)| club_at(slot))
        });
        let input = Input {
            seed,
            associations: std::array::from_fn::<_, RANK_SLOTS, _>(|rank| {
                let row = &self.rows[rank];
                Association {
                    present: row.present,
                    league: row.league,
                    cup: row.cup,
                    league_cup: None,
                    europe_playoffs: row.europe_playoffs.as_deref(),
                }
            }),
            performance_spots,
            holders: title_holders,
            clubs: self.clubs[..self.count()].to_vec(),
            manager,
            force: None,
            cup_only_file: coefficient_world.seeds.map_or(0, |seeds| seeds.cup_only.0),
        };
        let played = season(&input, &mut self.state)?;
        self.tie = played
            .manager_ties
            .first()
            .zip(club)
            .map(|(tie, club)| SeasonTie {
                club,
                round: tie.round,
                opponent: swapped(self.clubs[tie.opponent.index()].id),
            });
        self.pending = self.tie.is_some();
        let [champions, europa, conference] = holders;
        let keeps_conference_holder = played.keeps[Cup::Conference.index()];
        let mut entrants = Vec::new();
        for (&cup, list) in ALL_CUPS.iter().zip(&played.lists) {
            for club in list {
                let at = club.index();
                if (RECORDED..CLUBS).contains(&at) {
                    continue;
                }
                let team = swapped(self.clubs[at].id);
                if team == champions
                    || team == europa
                    || (team == conference && !keeps_conference_holder)
                {
                    continue;
                }
                entrants.push((cup, self.records[at]));
            }
        }
        self.lists = played.lists;
        self.opponents = played.opponents;
        Ok(Filled {
            entrants,
            keeps_conference_holder,
        })
    }

    /// The 2 European Performance Spots' ranks, 0 none: the best two associations of the
    /// ranking's first 55 by the season just ended (the ring's last), the earlier on a tie.
    /// Faithful to the original: compared as signed.
    pub(super) fn performance_spots(
        &self,
        coefficients: &Coefficients,
    ) -> Result<[u8; 2], CloseError> {
        let ring = usize::from(coefficients.ring);
        let last = if ring == 0 { SEASONS - 1 } else { ring - 1 };
        let season = coefficients
            .seasons
            .get(last)
            .ok_or(CloseError::RingPastSeasons(coefficients.ring))?;
        let mut spots = [0u8; 2];
        let (mut best, mut second) = (-1i32, -1i32);
        for (at, country) in self.ranking.iter().take(LAST_RANK).enumerate() {
            let units = season[usize::from(country.0)].cast_signed();
            let rank = u8::try_from(at + 1).expect("55 ranks");
            if units > best {
                second = best;
                spots[1] = spots[0];
                best = units;
                spots[0] = rank;
            } else if units > second {
                second = units;
                spots[1] = rank;
            }
        }
        Ok(spots)
    }
}
