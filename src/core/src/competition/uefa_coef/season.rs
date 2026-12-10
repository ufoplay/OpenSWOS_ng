//! A season's coefficients: the league phases' and knockouts' points as the league phase's host
//! reports them (upstream `UefaCoef_StageStart`, `_Result`, `_PhaseEnd`, `_Draw`), and the
//! season's close at its end (`close_season`).

use openswos_common::TeamFileNumber;
use thiserror::Error;

use super::{CHAMPIONS_LEAGUE, CUPS, CoefWorld, Coefficients, FINALISTS, KNOCKOUT_CLUBS, SEASONS};
use crate::competition::league_phase::CLUBS as PHASE_CLUBS;
use crate::competition::table::Score;

/// The Conference League's competition id.
const CONFERENCE_LEAGUE: u8 = 2;

/// The Champions League league phase's units to each club (6 points).
const PARTICIPATION: u32 = 48;

/// A league-phase draw's units to each side (a point).
const DRAWN: u32 = 8;

/// A league-phase win's units (2 points).
const WON: u32 = 16;

/// The league phase's places with a bonus: the top 24.
const PLACED: usize = 24;

/// A place's bonus units (0.25 a place).
const PLACE_UNITS: u32 = 2;

/// The Conference League's places with the higher bonus: the top 8.
const CONFERENCE_TOP: usize = 8;

/// The Conference League's top 8's bonus over the others' (2 points).
const CONFERENCE_TOP_BONUS: u32 = 16;

/// A knockout tie's club still in at the next draw (3 points).
const STILL_IN: u32 = 24;

/// A knockout tie's club out at the next draw (a point).
const KNOCKED_OUT: u32 = 8;

/// The units for reaching a round from the round of 16, by cup.
const REACHED: [u32; CUPS] = [12, 8, 4];

/// The first knockout stage whose clubs reached a round (the round of 16's).
const REACHED_FROM_STAGE: i32 = 2;

/// The final's winner's units (2 points).
const FINAL_WON: u32 = 16;

/// An association's season's units over its clubs, to thousandths of points (1000 / 8).
const SEASON_SCALE: u32 = 125;

/// The cups' title holders at the season's close (upstream `_euroCupTitleHolderTeamId`,
/// `_cupWinnersCupTitleHolderTeamId`, `_uefaCupTitleHolderTeamId`): the Champions League's,
/// the Europa League's, the Conference League's team words.
pub type Holders = [u16; CUPS];

/// A club's points of a season's qualifying ties (upstream `UQ_CP`, the career's qualifying
/// gives them, M7): its team word, its units, whether its association's divisor counts it (it
/// played qualifying and reached no league phase).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct QualifyingPoints {
    /// Its team word.
    pub team: u16,
    /// Its units.
    pub units: u8,
    /// Whether its association counts it.
    pub counted: bool,
}

/// Why a season cannot be closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CloseError {
    /// The ring's season past the ring's 5 (upstream writes past it).
    #[error("ring season {0} is past the ring's 5")]
    RingPastSeasons(u8),
}

impl Coefficients {
    /// A league phase's clubs drawn in cup `competition` (upstream `UefaCoef_StageStart`): its
    /// knockouts and end not yet, the season running; each club counted in its association's
    /// divisor, the Champions League's 6 points each.
    pub fn stage_start(&mut self, world: &CoefWorld<'_>, competition: u8, teams: &[u16]) {
        if !self.ok(world, competition) {
            return;
        }
        let cup = usize::from(competition);
        self.previous_counts[cup] = 0;
        self.phase_ended[cup] = 0;
        self.done = 0;
        for &team in teams {
            let association = world.association(team);
            self.teams[association] = self.teams[association].wrapping_add(1);
            if competition == CHAMPIONS_LEAGUE {
                self.add(world, team, PARTICIPATION);
            }
        }
    }

    /// A league-phase result in cup `competition` between the clubs of team words `home` and
    /// `away` (upstream `UefaCoef_Result`): a point each for a draw, 2 for a win.
    pub fn result(
        &mut self,
        world: &CoefWorld<'_>,
        competition: u8,
        (home, away): (u16, u16),
        score: Score,
    ) {
        if !self.ok(world, competition) {
            return;
        }
        if score.home == score.away {
            self.add(world, home, DRAWN);
            self.add(world, away, DRAWN);
        } else {
            let winner = if score.home > score.away { home } else { away };
            self.add(world, winner, WON);
        }
    }

    /// Cup `competition`'s league phase over, `order` its table's team words best first
    /// (upstream `UefaCoef_PhaseEnd`): once, the top 24's place bonus (the Conference League's
    /// half from the 9th, its top 8's 2 points more).
    pub fn phase_end(
        &mut self,
        world: &CoefWorld<'_>,
        competition: u8,
        order: &[u16; PHASE_CLUBS],
    ) {
        let cup = usize::from(competition);
        if !self.ok(world, competition) || self.phase_ended[cup] != 0 {
            return;
        }
        self.phase_ended[cup] = 1;
        for (place, &team) in order.iter().enumerate().take(PLACED) {
            let from_last = u32::try_from(PLACED - place).expect("24 places");
            let units = if competition != CONFERENCE_LEAGUE {
                PLACE_UNITS * from_last
            } else if place < CONFERENCE_TOP {
                let from_eighth = u32::try_from(CONFERENCE_TOP - place).expect("8 places");
                PLACE_UNITS * from_eighth + CONFERENCE_TOP_BONUS
            } else {
                from_last
            };
            self.add(world, team, units);
        }
    }

    /// A knockout stage `stage` of cup `competition` drawn, `teams` its clubs' team words
    /// (upstream `UefaCoef_Draw`; none past 16): the previous round's clubs their tie's points
    /// (still in 3, out 1), each club reaching a round from the round of 16 its cup's bonus, a
    /// final's two clubs kept.
    pub fn draw(&mut self, world: &CoefWorld<'_>, (competition, stage): (u8, i32), teams: &[u16]) {
        if teams.len() > KNOCKOUT_CLUBS || !self.ok(world, competition) {
            return;
        }
        let cup = usize::from(competition);
        let previous = self.previous[cup];
        for &team in previous.iter().take(usize::from(self.previous_counts[cup])) {
            let units = if teams.contains(&team) {
                STILL_IN
            } else {
                KNOCKED_OUT
            };
            self.add(world, team, units);
        }
        self.previous_counts[cup] = u8::try_from(teams.len()).expect("16 clubs");
        for (index, &team) in teams.iter().enumerate() {
            self.previous[cup][index] = team;
            if stage >= REACHED_FROM_STAGE {
                self.add(world, team, REACHED[cup]);
            }
        }
        if let &[first, second] = teams {
            self.finals[cup] = [first, second];
        }
    }

    /// The season closed at its end (upstream `close_season`, the first European country's
    /// `UefaQual_Country`), once a season: each final's winner (its holder now, `holders`) 2
    /// points; the qualifying ties' points (`qualifying`: `uq_coef`, asked only when the season
    /// closes, as it clears the bracket it counts); the ranking taken
    /// (returned: the access list's, before this season enters the ring); each association's
    /// season its units over its clubs, into the ring; each club's season's units into the
    /// ring, a club with none left in it dropped; the ring moved on. None when the world keeps no
    /// coefficients or the season is closed already.
    ///
    /// # Errors
    ///
    /// [`CloseError`] when the ring's season is past the ring (nothing changed but the state
    /// made from the seeds).
    pub fn close_season(
        &mut self,
        world: &CoefWorld<'_>,
        holders: Holders,
        qualifying: impl FnOnce() -> Vec<QualifyingPoints>,
    ) -> Result<Option<Vec<TeamFileNumber>>, CloseError> {
        if !self.ok(world, CHAMPIONS_LEAGUE) || self.done != 0 {
            return Ok(None);
        }
        let ring = usize::from(self.ring);
        if ring >= SEASONS {
            return Err(CloseError::RingPastSeasons(self.ring));
        }
        self.done = 1;
        for (cup, &holder) in holders.iter().enumerate() {
            let finals = self.finals[cup];
            if finals.iter().any(|&finalist| finalist != 0) && finals.contains(&holder) {
                self.add(world, holder, FINAL_WON);
            }
            self.finals[cup] = [0; FINALISTS];
        }
        for points in qualifying() {
            self.add(world, points.team, u32::from(points.units));
            if points.counted {
                let association = world.association(points.team);
                self.teams[association] = self.teams[association].wrapping_add(1);
            }
        }
        let ranking = world.ranking(&self.seasons);
        for association in 0..self.teams.len() {
            let clubs = u32::from(self.teams[association]);
            self.seasons[ring][association] = self.points[association]
                .wrapping_mul(SEASON_SCALE)
                .checked_div(clubs)
                .unwrap_or(0);
            self.points[association] = 0;
            self.teams[association] = 0;
        }
        self.clubs.retain_mut(|club| {
            club.seasons[ring] = club.points;
            club.points = 0;
            club.seasons.iter().any(|&units| units != 0)
        });
        self.ring = if ring + 1 < SEASONS { self.ring + 1 } else { 0 };
        Ok(Some(ranking))
    }
}

#[cfg(test)]
mod tests {
    use super::super::ASSOCIATIONS;
    use super::super::tests::{ENGLAND, ITALY, SECOND, numbering, seeds, word, world};
    use super::*;

    /// `units` as a club's word.
    fn word_units(units: u32) -> u16 {
        u16::try_from(units).expect("a word's units")
    }

    /// A club's season's units.
    fn points(state: &Coefficients, team: u16) -> u16 {
        state
            .clubs
            .iter()
            .find(|club| club.team == team)
            .map_or(0, |club| club.points)
    }

    #[test]
    fn a_league_phase_s_clubs_count_for_their_association() {
        let (seeds, numbering) = (seeds(), numbering());
        let world = world(&seeds, &numbering);
        let mut state = Coefficients::new();
        let teams = [word(ENGLAND, 0), word(SECOND, 0), word(ITALY, 0)];
        state.stage_start(&world, 3, &teams);
        assert_eq!(state.init, 0, "not a cup");
        state.stage_start(&world, 1, &teams);
        assert_eq!(state.teams[usize::from(ENGLAND)], 2);
        assert_eq!(state.teams[usize::from(ITALY)], 1);
        assert_eq!(points(&state, word(ENGLAND, 0)), 0, "the Europa League's");
        (state.previous_counts[0], state.phase_ended[0], state.done) = (4, 1, 1);
        state.stage_start(&world, 0, &teams);
        assert_eq!(
            (state.previous_counts[0], state.phase_ended[0], state.done),
            (0, 0, 0)
        );
        assert_eq!(points(&state, word(SECOND, 0)), 48);
        assert_eq!(state.points[usize::from(ENGLAND)], 96);
        state.teams[usize::from(ITALY)] = u8::MAX;
        state.stage_start(&world, 2, &teams);
        assert_eq!(state.teams[usize::from(ITALY)], 0, "a byte's count");
    }

    #[test]
    fn a_draw_is_a_point_each_a_win_2() {
        let (seeds, numbering) = (seeds(), numbering());
        let world = world(&seeds, &numbering);
        let mut state = Coefficients::new();
        let (home, away) = (word(ENGLAND, 2), word(ITALY, 2));
        let score = |home, away| Score { home, away };
        state.result(&world, 3, (home, away), score(1, 1));
        assert!(state.clubs.is_empty());
        state.result(&world, 2, (home, away), score(1, 1));
        assert_eq!((points(&state, home), points(&state, away)), (8, 8));
        state.result(&world, 2, (home, away), score(2, 1));
        state.result(&world, 2, (home, away), score(0, 3));
        assert_eq!((points(&state, home), points(&state, away)), (24, 24));
        assert_eq!(state.points[usize::from(ITALY)], 24);
        if let Some(club) = state.clubs.iter_mut().find(|club| club.team == home) {
            club.points = u16::MAX;
        }
        state.result(&world, 2, (home, away), score(1, 0));
        assert_eq!(points(&state, home), word_units(WON) - 1, "a word's units");
        assert_eq!(state.points[usize::from(ENGLAND)], 40);
    }

    #[test]
    fn the_top_24_of_a_league_phase_take_a_place_bonus_once() {
        let (seeds, numbering) = (seeds(), numbering());
        let world = world(&seeds, &numbering);
        let order: [u16; PHASE_CLUBS] =
            std::array::from_fn(|place| word(ITALY, u8::try_from(place).expect("36")));
        let bonus = |competition| {
            let mut state = Coefficients::new();
            state.phase_end(&world, competition, &order);
            state.phase_end(&world, competition, &order);
            [0, 7, 8, 23, 24].map(|place| points(&state, order[place]))
        };
        assert_eq!(bonus(0), [48, 34, 32, 2, 0]);
        assert_eq!(bonus(1), [48, 34, 32, 2, 0]);
        assert_eq!(bonus(2), [32, 18, 16, 1, 0], "the Conference League's");
        assert_eq!(bonus(3), [0; 5]);
    }

    #[test]
    fn a_knockout_draw_pays_the_previous_round_and_the_round_reached() {
        let (seeds, numbering) = (seeds(), numbering());
        let world = world(&seeds, &numbering);
        let mut state = Coefficients::new();
        let clubs: Vec<u16> = (0..4).map(|ordinal| word(ITALY, ordinal)).collect();
        state.draw(&world, (1, 1), &clubs);
        assert_eq!(
            points(&state, clubs[0]),
            0,
            "the play-offs: no round reached"
        );
        assert_eq!(state.previous_counts[1], 4);
        state.draw(&world, (1, 2), &clubs[..2]);
        // Still in: 3 points and the Europa League's round reached; out: a point.
        assert_eq!(points(&state, clubs[0]), word_units(STILL_IN) + 8);
        assert_eq!(points(&state, clubs[3]), word_units(KNOCKED_OUT));
        assert_eq!(state.finals[1], [clubs[0], clubs[1]]);
        let too_many = vec![word(ITALY, 9); KNOCKOUT_CLUBS + 1];
        state.draw(&world, (1, 2), &too_many);
        assert_eq!(state.previous_counts[1], 2, "past 16: none");
        state.draw(&world, (0, 3), &clubs[2..]);
        assert_eq!(points(&state, clubs[2]), word_units(KNOCKED_OUT) + 12);
        state.draw(&world, (2, 4), &clubs[3..]);
        assert_eq!(points(&state, clubs[3]), word_units(KNOCKED_OUT) + 12 + 4);
    }

    #[test]
    fn a_season_closes_into_the_ring_once() {
        let (seeds, numbering) = (seeds(), numbering());
        let world = world(&seeds, &numbering);
        let mut state = Coefficients::new();
        let (holder, runner_up) = (word(ENGLAND, 1), word(ITALY, 1));
        state.stage_start(&world, 0, &[holder, runner_up, word(ITALY, 2)]);
        state.draw(&world, (0, 5), &[holder, runner_up]);
        state.finals[2] = [0, 0];
        state.ring = 4;
        let qualifying = [
            QualifyingPoints {
                team: word(ITALY, 3),
                units: 12,
                counted: true,
            },
            QualifyingPoints {
                team: word(SECOND, 3),
                units: 4,
                counted: false,
            },
        ];
        let ranking = state
            .close_season(&world, [holder, 0, 0], || qualifying.to_vec())
            .expect("the ring within its 5");
        assert_eq!(
            ranking,
            Some(vec![TeamFileNumber(ITALY), TeamFileNumber(ENGLAND)]),
            "the ring before this season"
        );
        assert_eq!((state.done, state.ring), (1, 0), "the ring round again");
        assert_eq!(state.finals, [[0; FINALISTS]; CUPS]);
        // England: its holder's 48 + 12 + 16, the second file's 4, over one club.
        assert_eq!(state.seasons[4][usize::from(ENGLAND)], 80 * SEASON_SCALE);
        // Italy: 48 + 12, 48, 12 over three clubs.
        assert_eq!(state.seasons[4][usize::from(ITALY)], 120 * SEASON_SCALE / 3);
        assert_eq!(state.seasons[4][0], 0, "no clubs: 0");
        assert_eq!(
            (state.points, state.teams),
            ([0; ASSOCIATIONS], [0; ASSOCIATIONS])
        );
        let holder_seasons = state.clubs.iter().find(|club| club.team == holder);
        assert_eq!(
            holder_seasons.map(|club| (club.points, club.seasons)),
            Some((0, [20, 20, 20, 20, 76]))
        );
        assert_eq!(
            state.close_season(&world, [holder, 0, 0], || unreachable!("closed")),
            Ok(None),
            "once a season"
        );
    }

    #[test]
    fn a_club_with_no_points_left_in_the_ring_is_dropped() {
        let (seeds, numbering) = (seeds(), numbering());
        let world = world(&seeds, &numbering);
        let mut state = Coefficients::new();
        state.stage_start(&world, 1, &[word(ITALY, 0)]);
        state.result(
            &world,
            1,
            (word(ITALY, 0), word(ITALY, 1)),
            Score { home: 1, away: 0 },
        );
        state.clubs.push(super::super::ClubCoef {
            team: word(ITALY, 5),
            points: 0,
            seasons: [0, 0, 1, 0, 0],
        });
        state.ring = 2;
        assert!(matches!(
            state.close_season(&world, [0; CUPS], Vec::new),
            Ok(Some(_))
        ));
        let kept: Vec<u16> = state.clubs.iter().map(|club| club.team).collect();
        assert_eq!(
            kept,
            [word(ENGLAND, 1), word(ITALY, 0)],
            "its only points the season the ring drops"
        );
        assert_eq!(state.ring, 3);
    }

    #[test]
    fn a_close_needs_coefficients_and_a_ring_within_its_5() {
        let (seeds, numbering) = (seeds(), numbering());
        let world = world(&seeds, &numbering);
        let mut state = Coefficients::new();
        let off = CoefWorld {
            phases: false,
            ..world
        };
        assert_eq!(
            state.close_season(&off, [0; CUPS], || unreachable!("no coefficients")),
            Ok(None)
        );
        assert!(state.ok(&world, 0));
        state.ring = 5;
        assert_eq!(
            state.close_season(&world, [0; CUPS], || unreachable!("past the ring")),
            Err(CloseError::RingPastSeasons(5))
        );
        assert_eq!(state.done, 0);
    }
}
