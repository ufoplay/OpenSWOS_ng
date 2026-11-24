//! A league in zones by membership (upstream src/league_split.c, the SWOS 96/97 Mod 4.1.2's
//! split.py `ZP_ASM`: MIT, Davide Lorigliola; docs/PLAN.md M5 #9b4): Argentina's and Panama's
//! two zones, the MLS's two conferences, one table of every club, a zone under another. The
//! career judges its club on its place in its own zone, scaled to the league (`pz × N / z`: the
//! original's ratio checks then give the in-zone result, the zone's first still 0), and counts
//! its dearer clubs in its zone alone, scaled the same way (`LeagueSplit_ZoneFind`,
//! `_ZoneOfTeam`, `_ZoneScale`, `_ZoneRecord`, `_InZones`). For the career league's slot only,
//! in a stage whose groups are by membership: its callers are the career's (M7).

use super::play::{active, day_of, stage_of};
use super::{Split, SplitState};
use crate::competition::league::play::{PlayError, ROW_BYTES};
use crate::competition::running::{RunningCompetition, TeamBytes};

/// A club's place in its zone, as the last zone place found left it (upstream `s_zone`): its
/// place in its zone (from 0), and that place scaled to the league.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ZonePlace {
    /// Its place in its zone, from 0.
    pub place: u16,
    /// That place scaled to the league.
    pub scaled: u16,
}

/// The zones of `competition` now, each row's (upstream `zones_of`): its split's stage's
/// members, while a stage by membership is played (from the split on); none before the split,
/// in a stage of groups by place, or without a split running.
#[must_use]
pub fn zones<'a>(competition: &RunningCompetition, splits: &'a [Split]) -> Option<&'a [u8]> {
    let split = active(competition, splits)?;
    if split.stages().is_empty() {
        return None;
    }
    let day = usize::try_from(day_of(competition, split)).ok()?;
    split.stages()[stage_of(split, day)].members.as_deref()
}

/// Whether `competition` is in zones now (upstream `LeagueSplit_InZones`: the season end's
/// opinion of its stage titles).
#[must_use]
pub fn in_zones(competition: &RunningCompetition, splits: &[Split]) -> bool {
    zones(competition, splits).is_some()
}

/// The zone of the row of `competition`'s place `place`.
fn zone_at(competition: &RunningCompetition, zones: &[u8], place: usize) -> Result<u8, PlayError> {
    let row = usize::from(competition.team_entry_offset(place) / ROW_BYTES);
    zones.get(row).copied().ok_or(PlayError::RowPastTable(row))
}

/// The clubs of zone `zone`.
fn zone_size(zones: &[u8], zone: u8) -> usize {
    zones.iter().filter(|&&other| other == zone).count()
}

/// The career club's place `place` in `competition`'s table, as the career judges it (upstream
/// `LeagueSplit_ZoneFind`, from `FindTeamInDIY` of the career league's slot): in zones, its
/// place in its zone scaled to the league, noted in `state` (for [`zone_record`]); otherwise the
/// place itself, nothing noted.
///
/// # Errors
///
/// [`PlayError::RowPastTable`] when a place's row is past the zones' (upstream reads its
/// split's other bytes).
pub fn zone_find(
    competition: &RunningCompetition,
    splits: &[Split],
    state: &mut SplitState,
    place: u16,
) -> Result<u16, PlayError> {
    state.zone = None;
    let Some(zones) = zones(competition, splits) else {
        return Ok(place);
    };
    let clubs = zones.len();
    let at = usize::from(place);
    if at >= clubs {
        return Ok(place);
    }
    let zone = zone_at(competition, zones, at)?;
    let mut in_zone: u32 = 0;
    for before in 0..at {
        in_zone += u32::from(zone_at(competition, zones, before)? == zone);
    }
    let size = u32::try_from(zone_size(zones, zone)).expect("32 clubs");
    let clubs = u32::try_from(clubs).expect("32 clubs");
    let place = u16::try_from(in_zone).expect("32 clubs");
    // Faithful to the original: the scaled place a word.
    let [low, high, ..] = (in_zone * clubs / size).to_le_bytes();
    let scaled = u16::from_le_bytes([low, high]);
    state.zone = Some(ZonePlace { place, scaled });
    Ok(scaled)
}

/// The row of `team` in `competition` and its zones, when it is in zones (upstream
/// `LeagueSplit_ZoneOfTeam`, from `GetMoreExpensiveTeamsCount` of the career league's slot:
/// its dearer clubs counted in its zone alone).
#[must_use]
pub fn zone_of_team<'a>(
    competition: &RunningCompetition,
    splits: &'a [Split],
    team: TeamBytes,
) -> Option<(usize, &'a [u8])> {
    let zones = zones(competition, splits)?;
    (0..zones.len())
        .find(|&row| competition.league_team(row) == team)
        .map(|row| (row, zones))
}

/// `count` of row `row`'s zone in `zones` scaled to the league (upstream
/// `LeagueSplit_ZoneScale`: `count × N / z`, a word).
#[must_use]
pub fn zone_scale(zones: &[u8], row: usize, count: u16) -> u16 {
    let size = zones.get(row).map_or(0, |&zone| zone_size(zones, zone));
    let Ok(size) = u32::try_from(size) else {
        return count;
    };
    if size == 0 {
        return count;
    }
    let clubs = u32::try_from(zones.len()).expect("32 clubs");
    // Faithful to the original: the scaled count a word.
    let [low, high, ..] = (u32::from(count) * clubs / size).to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// A season record's league place code `code` (from 1), as the career keeps it (upstream
/// `LeagueSplit_ZoneRecord`): the club's place in its zone (from 1) when it is the last zone
/// place found's (`state`), otherwise the code itself.
#[must_use]
pub fn zone_record(state: &SplitState, code: i8) -> i8 {
    match state.zone {
        // Faithful to the original: compared as bytes.
        Some(zone) if code.cast_unsigned() == zone.scaled.to_le_bytes()[0].wrapping_add(1) => {
            zone.place.to_le_bytes()[0].wrapping_add(1).cast_signed()
        }
        Some(_) | None => code,
    }
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{
        LeagueSplit, PointsRule, SplitGroup, SplitPair, SplitStage,
    };

    use super::*;
    use crate::competition::league::split::SPLIT_MAGIC;

    /// Four clubs of team file 31, two days before the split; its first stage by membership
    /// (rows 0 and 2 zone 0, 1 and 3 zone 1) from its first day after, its second by place
    /// from its second.
    fn split() -> Split {
        let stage = |first_day, members: Option<Vec<u8>>| SplitStage {
            first_day,
            groups: vec![
                SplitGroup {
                    first: 0,
                    size: 2,
                    points: PointsRule::Kept,
                },
                SplitGroup {
                    first: 2,
                    size: 2,
                    points: PointsRule::Kept,
                },
            ],
            reset: false,
            keep: false,
            rows: false,
            wins: false,
            hosts: None,
            places: None,
            members,
            stage_title: None,
            table: None,
            annual: false,
        };
        let pair = SplitPair {
            home: 0,
            away: 1,
            matrix: false,
        };
        Split::new(LeagueSplit {
            country: 31,
            division: 0,
            clubs: 4,
            cycles: 1,
            days_before: 2,
            days: vec![vec![pair]; 2],
            weeks: None,
            stages: vec![stage(0, Some(vec![0, 1, 0, 1])), stage(1, None)],
        })
        .expect("a split")
    }

    /// League 40 of the split's four clubs, its state marked, on day `day` (from the season's
    /// first), its places' rows `order`.
    fn league(day: u16, order: [u16; 4]) -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        competition.set_comp_id(40);
        competition.set_num_teams(4);
        competition.set_split_magic(SPLIT_MAGIC);
        competition.set_split_entry(1);
        competition.set_split_clubs(4);
        competition.set_split_comp_id(40);
        competition.set_league_match_progress(day);
        for (place, row) in order.into_iter().enumerate() {
            competition.set_team_entry_offset(place, row * ROW_BYTES);
            competition.set_league_team(place, [31, u8::try_from(place).expect("4")]);
        }
        competition
    }

    #[test]
    fn a_league_is_in_zones_while_a_stage_by_membership_is_played() {
        let splits = [split()];
        let order = [0, 1, 2, 3];
        assert_eq!(zones(&league(2, order), &splits), Some(&[0, 1, 0, 1][..]));
        for day in [0, 1, 3, 9] {
            assert!(!in_zones(&league(day, order), &splits), "day {day}");
        }
        assert!(in_zones(&league(2, order), &splits));
        let mut other = league(2, order);
        other.set_split_magic(0);
        assert!(!in_zones(&other, &splits), "no split running");
        // A split of no stage marked as running (a state no start writes): none.
        let mut stageless = split().data().clone();
        stageless.stages.clear();
        let stageless = [Split::new(stageless).expect("a split")];
        assert!(!in_zones(&league(2, order), &stageless));
    }

    #[test]
    fn a_place_in_zones_is_the_place_in_its_zone_scaled_to_the_league() {
        let splits = [split()];
        // Places: rows 2 (zone 0), 0 (zone 0), 1 (zone 1), 3 (zone 1).
        let competition = league(2, [2, 0, 1, 3]);
        let mut state = SplitState::default();
        let found: Vec<(u16, Option<ZonePlace>)> = (0..4)
            .map(|place| {
                let scaled = zone_find(&competition, &splits, &mut state, place).expect("a place");
                (scaled, state.zone)
            })
            .collect();
        let zone = |place, scaled| Some(ZonePlace { place, scaled });
        assert_eq!(
            found,
            [
                (0, zone(0, 0)),
                (2, zone(1, 2)),
                (0, zone(0, 0)),
                (2, zone(1, 2))
            ]
        );
        // Past the clubs, or not in zones: the place, nothing noted.
        assert_eq!(zone_find(&competition, &splits, &mut state, 4), Ok(4));
        assert_eq!(state.zone, None);
        state.zone = zone(1, 2);
        assert_eq!(
            zone_find(&league(5, [2, 0, 1, 3]), &splits, &mut state, 1),
            Ok(1)
        );
        assert_eq!(state.zone, None);
        // A place's row past the zones: refused.
        assert_eq!(
            zone_find(&league(2, [2, 7, 1, 3]), &splits, &mut state, 3),
            Err(PlayError::RowPastTable(7))
        );
    }

    #[test]
    fn a_team_s_zone_scales_its_count_to_the_league() {
        let splits = [split()];
        let competition = league(2, [0, 1, 2, 3]);
        assert_eq!(
            zone_of_team(&competition, &splits, [31, 2]),
            Some((2, &[0, 1, 0, 1][..]))
        );
        assert_eq!(zone_of_team(&competition, &splits, [31, 9]), None);
        assert_eq!(
            zone_of_team(&league(9, [0, 1, 2, 3]), &splits, [31, 2]),
            None
        );
        assert_eq!(zone_scale(&[0, 1, 1, 1], 1, 2), 2, "2 × 4 / 3");
        assert_eq!(zone_scale(&[0, 1, 1, 1], 0, 1), 4);
        assert_eq!(zone_scale(&[0, 1, 1, 1], 4, 3), 3, "no such row");
    }

    #[test]
    fn a_season_record_s_place_is_the_zone_s_when_it_is_the_last_found() {
        let mut state = SplitState::default();
        assert_eq!(zone_record(&state, 3), 3);
        state.zone = Some(ZonePlace {
            place: 1,
            scaled: 2,
        });
        assert_eq!(zone_record(&state, 3), 2);
        assert_eq!(zone_record(&state, 2), 2);
        // Compared as bytes, the place a byte.
        state.zone = Some(ZonePlace {
            place: 0x105,
            scaled: 0x1FF,
        });
        assert_eq!(zone_record(&state, 0), 6);
    }
}
