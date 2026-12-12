//! A world's own national competitions in a national coach's career (docs/PLAN.md M8 #7c2;
//! upstream src/world_nationals.c `cycle`, `fill`, `WorldNationals_FillWorldCupGroups`,
//! `WorldNationals_FillEuroGroups`, `WorldNationals_RefreshGroups`, `WorldNationals_Cycle`):
//! each four seasons' cycle's qualifying groups, their teams, a win's points and their places,
//! in the game's draws' stead. A world without them (World 1996-97) draws the groups.

use std::collections::BTreeMap;

use openswos_world_rules_resource::{CompetitionCycle, CycleGroup, NationalCompetitions};

use super::national_season::{GROUPED_COUNT, GROUPS, NationalSeasonError, write};
use super::new_season::CYCLE_SHIFT;
use super::state::{CareerState, CupPick};
use openswos_world::GroupRules;

/// The seasons of a cycle: its first cycle's seasons see the world's holder hold the World Cup
/// (`_currentSeasonShowing < 4`).
pub(crate) const CYCLE_SEASONS: u16 = 1 << CYCLE_SHIFT;

/// The qualifying groups' copies' rules the cycles set, by their career contests: upstream's
/// copies' bytes, which a fill or a refresh writes and the session keeps (none: the record's).
pub(crate) type GroupCopies = BTreeMap<usize, GroupRules>;

/// The finals a cycle's qualifying groups qualify for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NationalFinals {
    /// The World Cup: its holder and host play no group.
    WorldCup,
    /// The European Championship: its host plays no group.
    Championship,
}

/// Whether a fill writes the groups' teams in their copies' lists or leaves the lists (a
/// refresh's: the save keeps them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Listing {
    /// The teams written, the coach's group the season's first competition.
    Written,
    /// The lists left.
    Kept,
}

/// Season `season`'s cycle of `competitions` (`cycle`): the season's quarter's, the last one
/// after; none of a world of no cycles (upstream reads before its table).
#[must_use]
pub(crate) fn season_cycle(
    competitions: &NationalCompetitions,
    season: u16,
) -> Option<&CompetitionCycle> {
    let cycles = &competitions.cycles;
    let last = cycles.len().checked_sub(1)?;
    cycles.get(usize::from(season >> CYCLE_SHIFT).min(last))
}

/// A world's own national competitions as a national coach's career reads them: their data,
/// the qualifying groups' career contests in their tables' order
/// (`_worldCupQualifyingGroupsTable`, `_ecQualifyingGroupsTable`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NationalCycles<'a> {
    /// The world's national competitions.
    pub competitions: &'a NationalCompetitions,
    /// The World Cup's qualifying groups.
    pub world_cup_groups: [u8; GROUPS],
    /// The European Championship's qualifying groups.
    pub championship_groups: [u8; GROUPS],
}

impl NationalCycles<'_> {
    /// Season `season`'s cycle ([`season_cycle`]).
    #[must_use]
    pub fn cycle(&self, season: u16) -> Option<&CompetitionCycle> {
        season_cycle(self.competitions, season)
    }

    /// The groups of `finals` filled from the season's cycle (`WorldNationals_FillWorldCupGroups`,
    /// `WorldNationals_FillEuroGroups`): each group's teams but the finals' holder and host
    /// written in its copy's list, the group listing the coach's team the season's first
    /// competition, each copy's rules ([`Self::refresh`]'s). Whether the world has a cycle.
    ///
    /// # Errors
    ///
    /// [`NationalSeasonError::List`] for a copy's list too short for its teams (upstream writes
    /// past it): the state part changed.
    pub fn fill(
        &self,
        state: &mut CareerState,
        finals: NationalFinals,
    ) -> Result<bool, NationalSeasonError> {
        Ok(self.rules(state, finals, Listing::Written)?.is_some())
    }

    /// The groups' copies' rules of `finals` set again from the season's cycle, their lists
    /// left (`WorldNationals_RefreshGroups`): a win's points, each group's places, its teams
    /// but the finals' holder and host (the World Cup's last group's the career's count); the
    /// rules of each group in the table's order, none of a world of no cycles.
    pub fn refresh(
        &self,
        state: &mut CareerState,
        finals: NationalFinals,
    ) -> Option<[GroupRules; GROUPS]> {
        self.rules(state, finals, Listing::Kept).ok().flatten()
    }

    /// See [`Self::fill`], [`Self::refresh`].
    fn rules(
        &self,
        state: &mut CareerState,
        finals: NationalFinals,
        listing: Listing,
    ) -> Result<Option<[GroupRules; GROUPS]>, NationalSeasonError> {
        let scalars = &state.scalars;
        let Some(cycle) = self.cycle(scalars.current_season_showing) else {
            return Ok(None);
        };
        let (groups, contests, skipped) = match finals {
            NationalFinals::WorldCup => (
                &cycle.world_cup_groups,
                self.world_cup_groups,
                (
                    scalars.world_cup_host_team,
                    scalars.world_cup_qualifying_team,
                ),
            ),
            NationalFinals::Championship => (
                &cycle.championship_groups,
                self.championship_groups,
                (
                    scalars.euro_championship_qual_team,
                    scalars.euro_championship_qual_team,
                ),
            ),
        };
        let coach = scalars.sel_team_number;
        let points = self.competitions.points_for_win;
        let mut rules = [GroupRules::default(); GROUPS];
        let none = CycleGroup {
            places: 0,
            teams: Vec::new(),
        };
        for ((at, &contest), group) in contests
            .iter()
            .enumerate()
            .zip(groups.iter().chain(std::iter::repeat(&none)))
        {
            let mut teams: usize = 0;
            for &team in &group.teams {
                if team == skipped.0 || team == skipped.1 {
                    continue;
                }
                if listing == Listing::Written {
                    write(&mut state.contests, contest, teams, team)?;
                    if team == coach {
                        state.contests.pick_list[0] = CupPick::Contest(contest);
                    }
                }
                teams += 1;
            }
            let [count, ..] = teams.to_le_bytes();
            rules[at] = GroupRules {
                points,
                places: group.places,
                teams: count.cast_signed(),
            };
            state
                .world
                .session
                .national_groups
                .insert(usize::from(contest), rules[at]);
        }
        if finals == NationalFinals::WorldCup {
            let [.., last] = rules;
            state.contests.dynamic[GROUPED_COUNT] = last.teams.cast_unsigned();
        }
        Ok(Some(rules))
    }
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::CompetitionCycle;

    use super::*;

    /// A team of file 0x50's `ordinal`.
    fn team(ordinal: u8) -> u16 {
        u16::from_be_bytes([0x50, ordinal])
    }

    /// A cycle of hosts `hosts`, its groups' first two of the given teams, the rest none.
    fn cycle(hosts: (u16, u16), first: &[u16], second: &[u16]) -> CompetitionCycle {
        let group = |teams: &[u16]| CycleGroup {
            places: 2,
            teams: teams.to_vec(),
        };
        CompetitionCycle {
            world_cup_host: hosts.0,
            championship_host: hosts.1,
            world_cup_groups: vec![group(first), group(second)],
            championship_groups: vec![group(second)],
            direct: Vec::new(),
        }
    }

    fn competitions(cycles: Vec<CompetitionCycle>) -> NationalCompetitions {
        NationalCompetitions {
            holder: team(9),
            points_for_win: 2,
            world_cup_teams: 24,
            cycles,
        }
    }

    fn cycles(competitions: &NationalCompetitions) -> NationalCycles<'_> {
        NationalCycles {
            competitions,
            world_cup_groups: [10, 11, 12, 13, 14, 15, 16, 17],
            championship_groups: [20, 21, 22, 23, 24, 25, 26, 27],
        }
    }

    fn state() -> CareerState {
        let mut state = crate::roster::tests::career();
        state.contests.team_lists = vec![vec![0; 16]; 28].into();
        state
    }

    #[test]
    fn a_season_s_cycle_is_its_quarter_s_the_last_after() {
        let teams = [team(1)];
        let all = competitions(vec![
            cycle((team(1), 0), &teams, &[]),
            cycle((team(2), 0), &teams, &[]),
        ]);
        let host = |season| cycles(&all).cycle(season).map(|cycle| cycle.world_cup_host);
        assert_eq!(host(0), Some(team(1)));
        assert_eq!(host(3), Some(team(1)));
        assert_eq!(host(4), Some(team(2)));
        assert_eq!(host(40), Some(team(2)), "the last after");
        assert_eq!(cycles(&competitions(Vec::new())).cycle(0), None);
    }

    #[test]
    fn a_fill_writes_each_group_s_teams_but_the_holder_and_the_host() {
        let all = competitions(vec![cycle(
            (team(1), team(2)),
            &[team(1), team(3), team(4)],
            &[team(5), team(2), team(6), team(7)],
        )]);
        let mut state = state();
        state.scalars.world_cup_host_team = team(1);
        state.scalars.world_cup_qualifying_team = team(2);
        state.scalars.sel_team_number = team(6);
        assert_eq!(
            cycles(&all).fill(&mut state, NationalFinals::WorldCup),
            Ok(true)
        );
        let lists = &state.contests.team_lists;
        assert_eq!(lists[10][..4], [0x50, 3, 0x50, 4]);
        assert_eq!(lists[11][..6], [0x50, 5, 0x50, 6, 0x50, 7]);
        assert_eq!(
            state.contests.pick_list[0],
            CupPick::Contest(11),
            "the coach's"
        );
        let groups = &state.world.session.national_groups;
        let rules = |places, teams| GroupRules {
            points: 2,
            places,
            teams,
        };
        assert_eq!(groups.get(&10), Some(&rules(2, 2)));
        assert_eq!(groups.get(&11), Some(&rules(2, 3)));
        assert_eq!(groups.get(&17), Some(&rules(0, 0)), "a group of none");
        assert_eq!(state.contests.dynamic[GROUPED_COUNT], 0, "the last's count");
    }

    #[test]
    fn a_championship_s_fill_leaves_its_host_out_and_the_world_cup_s_count() {
        let all = competitions(vec![cycle((0, 0), &[], &[team(5), team(6)])]);
        let mut state = state();
        state.scalars.euro_championship_qual_team = team(5);
        state.contests.dynamic[GROUPED_COUNT] = 7;
        assert_eq!(
            cycles(&all).fill(&mut state, NationalFinals::Championship),
            Ok(true)
        );
        assert_eq!(state.contests.team_lists[20][..2], [0x50, 6]);
        assert_eq!(state.contests.dynamic[GROUPED_COUNT], 7);
        assert_eq!(
            state
                .world
                .session
                .national_groups
                .get(&20)
                .map(|rules| rules.teams),
            Some(1)
        );
    }

    #[test]
    fn a_refresh_sets_the_rules_and_leaves_the_lists() {
        let all = competitions(vec![cycle((0, 0), &[team(3), team(4)], &[])]);
        let mut state = state();
        let before = state.contests.clone();
        let rules = cycles(&all).refresh(&mut state, NationalFinals::WorldCup);
        assert_eq!(rules.map(|rules| rules[0].teams), Some(2));
        assert_eq!(state.contests.team_lists, before.team_lists, "the lists");
        assert_eq!(state.contests.pick_list, before.pick_list, "no pick");
        assert_eq!(
            cycles(&competitions(Vec::new())).refresh(&mut state, NationalFinals::WorldCup),
            None
        );
    }

    #[test]
    fn a_list_too_short_is_refused() {
        let all = competitions(vec![cycle((0, 0), &[team(3), team(4)], &[])]);
        let mut state = state();
        state.contests.team_lists[10] = vec![0; 2];
        assert_eq!(
            cycles(&all).fill(&mut state, NationalFinals::WorldCup),
            Err(NationalSeasonError::List(10))
        );
    }
}
