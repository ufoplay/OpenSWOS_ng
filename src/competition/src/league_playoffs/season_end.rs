//! A country's season end of play-offs and play-outs (upstream src/league_playoffs.c
//! `LeaguePlayoffs_Begin`, `LeaguePlayoffs_KeepTable`, `LeaguePlayoffs_Decide`; docs/PLAN.md M5
//! #9b5c): its divisions' final tables gathered as they are played out, then the decision as
//! the SWOS 96/97 Mod makes it, by the rules library: every club's final place kept for the
//! next season's cups; the Italian rules' brackets and the pack's knockouts played (the career
//! club's own contests as it played them); each title play-off's champion for the qualifiers;
//! each club's move one level, written where the season's differs; a slot relegated out of the
//! lowest division taking a pool club's identity, entering the groups from below. What the
//! decision leaves to others (the cups' places, the qualifiers' grid, the pool's records, the
//! promotion animations) is returned: the career's (M7).

use crate::rules_library::codes::{EntrantSource, PlayOffKind};
use openswos_competitions_json_resource::CompetitionType;
use openswos_world_rules_resource::{GroupLeague, TeamPool};
use thiserror::Error;

use super::super::league::PlayError;
use super::super::league_groups::Entering;
use super::super::rules_library::{
    CLUBS, DIVISIONS, FixedTiersSeason, KnockoutHost, KnockoutSeason, Knockouts, Levels, PlayedTie,
    Promedio, ResultKind, Row, RulesError, Tables, Wants, Winners, final_moves,
    fixed_tier_brackets, spec_at,
};
use super::super::running::RunningCompetition;
use super::super::table::TableTeams;
use super::super::team_pool::{POOL_SLOTS, Refresh, TeamPools};
use super::{PlayoffRules, StageBanks};

/// A play-off's entrants' count, its kind's byte past it.
const ENTRANTS_AT: usize = 1;

/// The bytes of a play-off's header.
const HEADER: usize = 6;

/// The bytes of a play-off's entrant: its kind, its division, two more.
const ENTRANT: usize = 4;

/// The entrants a title play-off is read for at most.
const ENTRANTS: usize = 64;

/// The title play-offs whose tier is read at most.
const TITLE_PLAY_OFFS: usize = 16;

/// The entrants' kinds not by a top-division place: a previous play-off's loser, a club by its
/// team word, past the kinds (the Mod 4.1.1's lower tier's title: no entrant by a top-division
/// place).
const NOT_BY_PLACE: [EntrantSource; 3] = [
    EntrantSource::PreviousLoser,
    EntrantSource::Team,
    EntrantSource::Other(9),
];

/// The divisions' final tables a season end gathers (upstream `s_rules.t`, `LeaguePlayoffs_Begin`,
/// `LeaguePlayoffs_KeepTable`): the divisions in use, each one's clubs, its rows; the rows past
/// the counts kept from before, as upstream's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalTables {
    /// The divisions in use.
    divisions: u8,
    /// Each division's clubs.
    counts: [u8; DIVISIONS],
    /// Each division's rows, best first.
    rows: [[Row; CLUBS]; DIVISIONS],
}

impl Default for FinalTables {
    fn default() -> Self {
        Self {
            divisions: 0,
            counts: [0; DIVISIONS],
            rows: [[Row::default(); CLUBS]; DIVISIONS],
        }
    }
}

impl FinalTables {
    /// None gathered yet: a season end's start (upstream `LeaguePlayoffs_Begin`; the rows kept).
    pub fn begin(&mut self) {
        self.divisions = 0;
        self.counts = [0; DIVISIONS];
    }

    /// Division `division`'s final table, the league `competition` played out (upstream
    /// `LeaguePlayoffs_KeepTable`): its first 32 places, each its team's numbers from `teams`;
    /// nothing for a division past the tables, or a competition that is no league.
    ///
    /// # Errors
    ///
    /// [`PlayError`] when a place is past the order, its entry no row's, or its team has no
    /// numbers in `teams`.
    pub fn keep_table(
        &mut self,
        competition: &RunningCompetition,
        teams: &(impl TableTeams + ?Sized),
        division: u16,
    ) -> Result<(), PlayError> {
        let index = usize::from(division);
        if index >= DIVISIONS || competition.kind() != Some(CompetitionType::League) {
            return Ok(());
        }
        // Faithful to the original: the clubs as an unsigned word.
        let count = usize::from(competition.num_teams().cast_unsigned()).min(CLUBS);
        let rows = super::table_rows(competition, teams, count)?;
        self.rows[index][..count].copy_from_slice(&rows);
        self.counts[index] = u8::try_from(count).expect("32 clubs");
        let [divisions, ..] = (index + 1).to_le_bytes();
        self.divisions = self.divisions.max(divisions);
        Ok(())
    }

    /// The tables as the rules library reads them.
    #[must_use]
    pub fn tables(&self) -> Tables {
        Tables::new(self.divisions, self.counts, self.rows).expect("within the tables")
    }

    /// The top division's final table's team words, the first gathered (upstream
    /// `LeaguePlayoffs_TopTable`: the other confederations' cups).
    #[must_use]
    pub fn top_table(&self) -> Vec<u16> {
        let count = if self.divisions > 0 {
            usize::from(self.counts[0])
        } else {
            0
        };
        self.rows[0][..count].iter().map(|row| row.team).collect()
    }
}

/// The career club's own contests' results this season (upstream `g_worldPlayoff`'s, and the
/// league cup's winner), each a team word, 0 none: the Italian rules' play-offs and play-out it
/// played, a group tie it played.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlayedContests {
    /// The league cup's winner (`WorldCups_LeagueCupWinner`).
    pub cup_winner: u16,
    /// The lower tier's play-off's winner (`WORLD_PLAYOFF_C_PLAYOFF`).
    pub lower_play_off: u16,
    /// The upper tier's play-out's winner (`WORLD_PLAYOFF_B_PLAYOUT`).
    pub upper_play_out: u16,
    /// The upper tier's play-off's winner (`WORLD_PLAYOFF_B_PLAYOFF`).
    pub upper_play_off: u16,
    /// A group tie it played and won or lost (`WORLD_PLAYOFF_GROUP_TIE`), none for none.
    pub group_tie: Option<PlayedTie>,
}

/// What a season end keeps from one to the next (upstream `s_rules`' play-offs, `g_promedio`,
/// `g_leagueWinners`): the knockouts' results, the promedio's history, the SEASON WINNERS page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeasonEndState {
    /// The knockouts' state (their last results).
    pub knockouts: Knockouts,
    /// The promedio's history.
    pub promedio: Promedio,
    /// The SEASON WINNERS page.
    pub winners: Winners,
}

/// A country's season end: its play-off rules, its league's groups, the world's pools, its first
/// global number, the career club (its team word, its global number), the play-offs held
/// whatever the points (a test), its own contests, the game around (its played ties, titles and
/// stage titles).
pub struct SeasonEnd<'a> {
    /// The country's play-off rules (`World::league_playoffs`).
    pub rules: &'a PlayoffRules,
    /// Its league's groups, none for a chain of single divisions (`World::league_groups`).
    pub groups: Option<&'a GroupLeague>,
    /// The world's pools (`World::team_pools`).
    pub pools: &'a [TeamPool],
    /// Its first global number (upstream `_teamsCountryNumbers[country]`).
    pub base: u16,
    /// The career club's team word (`_selTeamNumber`).
    pub manager: u16,
    /// The career club's global number.
    pub career_global: u16,
    /// Every play-off held whatever the points (`LeaguePlayoffs_TestHeld`).
    pub test_held: bool,
    /// The career club's own contests.
    pub played: PlayedContests,
    /// The game around, none for none.
    pub host: Option<&'a mut dyn KnockoutHost>,
}

/// A club's final place in its division, kept for the next season's cups (upstream
/// `WorldCups_KeepPlace`, `CupD_KeepPlace`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeptPlace {
    /// Its division.
    pub division: u8,
    /// Its team word.
    pub team: u16,
    /// Its place, from 0.
    pub place: usize,
    /// Its division's clubs.
    pub clubs: u8,
}

/// A country's season end decided: what others take from it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decision {
    /// Every club's final place.
    pub places: Vec<KeptPlace>,
    /// The rules library's refusal of the league (upstream logs it: the moves by place only).
    pub refused: Option<RulesError>,
    /// A knockout read a round not played (the C reads its locals, never written, there).
    pub read_unplayed: bool,
    /// Each title play-off's champion the qualifiers read as the champion, in the results'
    /// order (a lower tier's title left out: the Mod 4.1.1).
    pub champions: Vec<u16>,
    /// Each slot relegated out of the lowest division and the identity it took, in the slots'
    /// order (each also entering the groups from below, and arriving in the Serie D cup's
    /// order).
    pub swaps: Vec<(u16, u16)>,
    /// The pools' slots to refresh, each country's.
    pub refresh: Vec<Refresh>,
    /// The career club's move, when it is the country's: -1 up, 1 down, 0 none (upstream's
    /// promotion and relegation animations).
    pub career: Option<i8>,
}

/// Why a season end cannot be decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum DecideError {
    /// A club's global number past the season's tables (upstream reads past them).
    #[error("global number {0} is past the season's tables")]
    GlobalPastTables(u16),
    /// The final moves past the library's state (upstream reads past it).
    #[error(transparent)]
    Moves(#[from] RulesError),
}

/// The season end of `end`'s country (upstream `LeaguePlayoffs_Decide`): none before every
/// division of its play-off rules is gathered in `finals`. Each club's place
/// kept; the Italian rules' brackets then the knockouts played (`state`, the league's stage
/// tables in `banks`); the title play-offs' champions; each club's move one level from `table`
/// (the season's offsets, by global number) written into `scratch` where the season's differs;
/// a slot relegated out of the lowest division taking its pool's next identity (`pools`),
/// entering the groups from below (`entering`), the career club's never.
///
/// # Errors
///
/// [`DecideError`] when a club's global number is past the tables, or the moves past the
/// library's state.
pub fn decide(
    mut end: SeasonEnd<'_>,
    finals: &FinalTables,
    (state, banks): (&mut SeasonEndState, &mut StageBanks),
    (pools, entering): (&mut TeamPools, &mut Entering),
    table: &[i8],
    scratch: &mut [i8],
) -> Result<Option<Decision>, DecideError> {
    let rules = end.rules;
    let country = rules.country().0;
    let league = rules.league();
    let divisions = usize::from(league.divisions);
    if finals.divisions != league.divisions || finals.counts[..divisions].contains(&0) {
        return Ok(None);
    }
    let mut decision = Decision::default();
    for division in 0..divisions {
        let clubs = finals.counts[division];
        for (place, row) in finals.rows[division][..usize::from(clubs)]
            .iter()
            .enumerate()
        {
            decision.places.push(KeptPlace {
                division: u8::try_from(division).expect("16 divisions"),
                team: row.team,
                place,
                clubs,
            });
        }
    }
    let tables = finals.tables();
    let groups = end.groups;
    let levels = groups.map(|groups| Levels {
        first: groups.levels.iter().map(|level| level.first).collect(),
    });
    let base = end.base;
    let fixed = FixedTiersSeason {
        upper_play_off: end.played.upper_play_off,
        upper_play_out: end.played.upper_play_out,
        lower_play_off: end.played.lower_play_off,
        cup_winner: end.played.cup_winner,
        test_held: end.test_held,
    };
    let mut moves = Vec::new();
    match fixed_tier_brackets(&tables, league, &fixed) {
        Ok(brackets) => {
            moves = brackets;
            let mut season = KnockoutSeason {
                manager: end.manager,
                played: end.played.group_tie.unwrap_or_default(),
                bank: banks.found_mut(country),
                promedio: Some(&mut state.promedio),
                winners: Some(&mut state.winners),
                host: end
                    .host
                    .as_deref_mut()
                    .map(|host| host as &mut dyn KnockoutHost),
                preview: false,
                own_play_offs: [0; 2],
                second_teams_in_knockouts: true,
                base,
                levels: levels.as_ref(),
            };
            match state
                .knockouts
                .season(&tables, league, &mut season, &mut moves)
            {
                Ok(outcome) => decision.read_unplayed = outcome.read_unplayed,
                Err(error) => decision.refused = Some(error),
            }
        }
        Err(error) => decision.refused = Some(error),
    }
    decision.champions = champions(league, &state.knockouts);
    let lowest = groups
        .and_then(|groups| groups.levels.last())
        .map_or(divisions.saturating_sub(1), |level| {
            usize::from(level.first)
        });
    let mut wants = Wants::default();
    final_moves(
        &tables,
        &moves,
        league,
        &levels.unwrap_or_default(),
        base,
        &mut wants,
    )?;
    let mut out = Vec::new();
    for division in 0..divisions {
        for place in 0..usize::from(finals.counts[division]) {
            let global = tables.row(division, place).glob;
            let mut want = wants.0[division][place];
            if want > 0 && division >= lowest {
                if global != end.career_global
                    && let Some(slot) = global.checked_sub(base)
                    && usize::from(slot) < POOL_SLOTS
                    && !out.contains(&slot)
                {
                    out.push(slot);
                }
                want = 0;
            }
            let at = usize::from(global);
            let (Some(&before), Some(&now)) = (table.get(at), scratch.get(at)) else {
                return Err(DecideError::GlobalPastTables(global));
            };
            if (i32::from(now) - i32::from(before)).signum() != i32::from(want) {
                scratch[at] = before.wrapping_add(want);
            }
            if global == end.career_global {
                decision.career = Some(want);
            }
        }
    }
    out.sort_unstable();
    let pool_data = end.pools;
    for slot in out {
        let (taken, refresh) = pools.swap(pool_data, country, slot);
        decision.refresh.extend(refresh);
        if let Some(identity) = taken {
            entering.enter(base.wrapping_add(slot));
            decision.swaps.push((slot, identity));
        }
    }
    decision.refresh.extend(pools.swaps_done(pool_data));
    Ok(Some(decision))
}

/// The title play-offs' champions the qualifiers read (upstream `LeaguePlayoffs_Decide`'s
/// `gp_champ`): each title result's champion in the results' order, the n-th title result the
/// n-th title play-off's, a lower tier's left out (a title play-off with no entrant by a
/// top-division place: the Mod 4.1.1).
fn champions(league: &crate::rules_library::League, knockouts: &Knockouts) -> Vec<u16> {
    let mut lower = Vec::new();
    for play_off in 0.. {
        if lower.len() >= TITLE_PLAY_OFFS {
            break;
        }
        let Ok(Some(spec)) = spec_at(league, play_off) else {
            break;
        };
        if spec.first().copied().map(PlayOffKind::from) != Some(PlayOffKind::Title) {
            continue;
        }
        let entrants = spec
            .get(ENTRANTS_AT)
            .map_or(0, |&count| usize::from(count).min(ENTRANTS));
        let by_place = (0..entrants).any(|entrant| {
            let at = HEADER + ENTRANT * entrant;
            matches!(
                (spec.get(at), spec.get(at + 1)),
                (Some(&kind), Some(0)) if !NOT_BY_PLACE.contains(&kind.into())
            )
        });
        lower.push(!by_place);
    }
    let mut titles = 0;
    let mut champions = Vec::new();
    for result in knockouts.results() {
        if result.kind != Some(ResultKind::Title) {
            continue;
        }
        if titles < lower.len() {
            titles += 1;
            if lower[titles - 1] {
                continue;
            }
        }
        champions.push(result.team[0]);
    }
    champions
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::PlayoffLeague;

    use super::super::tests::{Numbered, league};
    use super::*;
    use crate::rules_library::FixedTiers;
    use crate::running::StandingsRow;
    use crate::table::Line;

    /// The country here (`Numbered`'s team file).
    const COUNTRY: u8 = 31;

    /// Its first global number (`Numbered`'s).
    const BASE: u16 = 100;

    /// The global numbers the season's tables hold.
    const GLOBALS: usize = 200;

    /// A division's clubs here.
    const CLUBS_HERE: usize = 4;

    /// The bytes of a standings row (`DIYTeamStats`).
    const ROW_BYTES: u16 = 18;

    /// The lower tier's groups past the fixed tiers' 4.
    const GROUPS_PAST: u8 = 5;

    /// A table's leader's points here.
    const TOP_POINTS: u16 = 300;

    /// The fixed tiers' league's divisions: the top, the upper tier, three groups.
    const FIXED_DIVISIONS: u8 = 5;

    /// The clubs of a fixed tiers' division here (the upper tier's, each group's).
    const TIER_CLUBS_HERE: usize = 20;

    /// The group round's flag (`SR_ROUND_GROUP`).
    const GROUP: u8 = 0x80;

    /// A play-off's flag: played as a Super Cup (`SR_FLAG_SUPERCUP`).
    const SUPERCUP_FLAG: u8 = 4;

    /// A member of a round: a placing of the group before it (`SR_MEMBER_PLACINGS`).
    const PLACINGS: u8 = 0x40;

    /// Country 31's play-off rules: `divisions` divisions, one up and one down each by place,
    /// `spec`.
    fn rules(divisions: u8, spec: Option<Vec<u8>>) -> PlayoffRules {
        by_place(divisions, 1, spec)
    }

    /// Country 31's play-off rules: `divisions` divisions, `moved` up and down each by place,
    /// `spec`.
    fn by_place(divisions: u8, moved: u8, spec: Option<Vec<u8>>) -> PlayoffRules {
        PlayoffRules::of(
            PlayoffLeague {
                country: COUNTRY,
                divisions,
                promoted: vec![moved; usize::from(divisions)],
                relegated: vec![moved; usize::from(divisions)],
                fixed_tiers: None,
                spec,
                second_teams: Vec::new(),
                second_top: None,
                second_play_offs: false,
                second_leave_lowest: false,
                play_offs: Vec::new(),
                combined: None,
                winners: Vec::new(),
                promedio: Vec::new(),
            },
            BASE,
        )
    }

    /// Division `division`'s league of [`CLUBS_HERE`] clubs, identities from
    /// `division * CLUBS_HERE`, placed as they come.
    fn division(division: u16) -> RunningCompetition {
        standings(division, CLUBS_HERE, 0)
    }

    /// Division `division`'s league of `clubs` clubs, identities from `division * clubs`,
    /// placed as they come, `step` points apart from [`TOP_POINTS`] down.
    fn standings(division: u16, clubs: usize, step: u16) -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        competition.set_num_teams(i16::try_from(clubs).expect("a few"));
        let count = u16::try_from(clubs).expect("a few");
        for (row, at) in (0..clubs).zip(0..count) {
            competition.set_row(
                row,
                StandingsRow {
                    team: i32::from(division * count + at),
                    line: Line {
                        played: 0,
                        won: 0,
                        drawn: 0,
                        lost: 0,
                        goals_for: 0,
                        goals_against: 0,
                        points: TOP_POINTS - step * at,
                    },
                },
            );
            competition.set_team_entry_offset(row, at * ROW_BYTES);
        }
        competition
    }

    /// The fixed tiers' league (the Italian rules): 5 divisions, the upper tier division 1,
    /// `lower_groups` groups from division 2, none moved by place.
    fn italian(lower_groups: u8) -> PlayoffRules {
        let mut rules = by_place(FIXED_DIVISIONS, 0, None);
        rules.league.fixed_tiers = Some(FixedTiers {
            upper: 1,
            lower_first: 2,
            lower_groups,
        });
        rules
    }

    /// The fixed tiers' final tables: 20 clubs a division, the upper tier's 15 points apart
    /// (neither its play-off nor its play-out held by the points), the groups' 2.
    fn italian_finals() -> FinalTables {
        let mut finals = FinalTables::default();
        for (index, step) in [(0, 3), (1, 15), (2, 2), (3, 2), (4, 2)] {
            finals
                .keep_table(&standings(index, TIER_CLUBS_HERE, step), &Numbered, index)
                .expect("numbered");
        }
        finals
    }

    /// The identity of the fixed tiers' division `division`'s place `place` (from 0).
    fn tier_club(division: u16, place: u16) -> u16 {
        division * u16::try_from(TIER_CLUBS_HERE).expect("20") + place
    }

    /// Each club moved in `scratch`, by identity, and its move.
    fn moved(scratch: &[i8]) -> Vec<(u16, i8)> {
        (BASE..)
            .zip(&scratch[usize::from(BASE)..])
            .filter(|&(_, &offset)| offset != 0)
            .map(|(global, &offset)| (global - BASE, offset))
            .collect()
    }

    /// The final tables of `divisions` divisions.
    fn finals(divisions: u16) -> FinalTables {
        let mut finals = FinalTables::default();
        finals.begin();
        for index in 0..divisions {
            finals
                .keep_table(&division(index), &Numbered, index)
                .expect("numbered");
        }
        finals
    }

    /// Team file 31's team word of identity `identity`.
    fn word(identity: u16) -> u16 {
        u16::from(COUNTRY) << u8::BITS | identity
    }

    /// The season end of `rules` over `finals`, the game's new offsets `scratch`: its decision.
    fn decided(
        end: SeasonEnd<'_>,
        finals: &FinalTables,
        (pools, entering): (&mut TeamPools, &mut Entering),
        table: &[i8],
        scratch: &mut [i8],
    ) -> Result<Option<Decision>, DecideError> {
        decide(
            end,
            finals,
            (&mut SeasonEndState::default(), &mut StageBanks::default()),
            (pools, entering),
            table,
            scratch,
        )
    }

    /// A season end of `rules`, the career club `career_global`'s, the pools `pools`.
    fn end<'a>(
        rules: &'a PlayoffRules,
        pools: &'a [TeamPool],
        career_global: u16,
    ) -> SeasonEnd<'a> {
        SeasonEnd {
            rules,
            groups: None,
            pools,
            base: BASE,
            manager: 0,
            career_global,
            test_held: false,
            played: PlayedContests::default(),
            host: None,
        }
    }

    /// Each club's offset: division 0's from [`BASE`] 0, division 1's 1.
    fn offsets() -> Vec<i8> {
        let mut table = vec![0; GLOBALS];
        let lower = usize::from(BASE) + CLUBS_HERE;
        table[lower..lower + CLUBS_HERE].fill(1);
        table
    }

    #[test]
    fn a_division_s_final_table_is_kept_its_top_s_words_read() {
        let mut finals = FinalTables::default();
        finals
            .keep_table(&division(1), &Numbered, 1)
            .expect("numbered");
        assert_eq!(
            (finals.divisions, finals.counts[..2].to_vec()),
            (2, vec![0, 4])
        );
        assert!(finals.top_table().is_empty(), "no top division kept");
        finals
            .keep_table(&division(0), &Numbered, 0)
            .expect("numbered");
        assert_eq!(finals.divisions, 2);
        assert_eq!(finals.top_table(), (0..4).map(word).collect::<Vec<_>>());
        assert_eq!(finals.tables().row(1, 0).glob, BASE + 4);
        // Past the tables, or no league: nothing.
        let mut cup = division(2);
        cup.set_kind(CompetitionType::Cup);
        let before = finals.clone();
        finals.keep_table(&cup, &Numbered, 2).expect("none");
        finals
            .keep_table(
                &division(2),
                &Numbered,
                u16::try_from(DIVISIONS).expect("16"),
            )
            .expect("none");
        assert_eq!(finals, before);
        // A new season end: none gathered, the rows kept.
        finals.begin();
        assert_eq!((finals.divisions, finals.counts), (0, [0; DIVISIONS]));
        assert!(finals.top_table().is_empty());
        assert_eq!(finals.rows, before.rows);
    }

    #[test]
    fn a_kept_table_s_clubs_need_their_numbers() {
        let mut finals = FinalTables::default();
        let unnumbered = |_: i32| Some(b"NAME".to_vec());
        assert!(finals.keep_table(&division(0), &unnumbered, 0).is_err());
        // At most 32 clubs, their count a word: -1 is 65535.
        let mut big = league(&[(0, 0, 0, 0); CLUBS + 1], &[0; CLUBS + 1]);
        big.set_num_teams(-1);
        finals.keep_table(&big, &Numbered, 0).expect("numbered");
        assert_eq!(usize::from(finals.counts[0]), CLUBS);
    }

    #[test]
    fn no_season_end_before_every_division_is_kept() {
        let rules = rules(2, None);
        let mut scratch = offsets();
        let decision = decided(
            end(&rules, &[], 0),
            &finals(1),
            (&mut TeamPools::new(), &mut Entering::new()),
            &offsets(),
            &mut scratch,
        );
        assert_eq!(decision, Ok(None));
        assert_eq!(scratch, offsets());
        // A division of none, or more divisions than the league's: none either.
        let mut empty = finals(2);
        let mut none = division(1);
        none.set_num_teams(0);
        empty.keep_table(&none, &Numbered, 1).expect("none");
        for finals in [empty, finals(3)] {
            let decision = decided(
                end(&rules, &[], 0),
                &finals,
                (&mut TeamPools::new(), &mut Entering::new()),
                &offsets(),
                &mut scratch,
            );
            assert_eq!(decision, Ok(None));
        }
    }

    #[test]
    fn each_club_moves_one_level_written_where_the_game_s_differs() {
        let rules = rules(2, None);
        let table = offsets();
        let mut scratch = table.clone();
        // The game already moved division 0's last down (two divisions: kept); it moved
        // division 0's first wrongly.
        let at = |global: u16| usize::from(global);
        scratch[at(BASE + 3)] = 2;
        scratch[at(BASE)] = 1;
        let decision = decided(
            end(&rules, &[], BASE + 4),
            &finals(2),
            (&mut TeamPools::new(), &mut Entering::new()),
            &table,
            &mut scratch,
        )
        .expect("within the tables")
        .expect("every division kept");
        let mut expected = table.clone();
        expected[at(BASE + 3)] = 2;
        expected[at(BASE + 4)] = 0;
        assert_eq!(scratch, expected);
        assert_eq!(decision.career, Some(-1), "promoted");
        assert_eq!(decision.places.len(), 2 * CLUBS_HERE);
        assert_eq!(
            decision.places[5],
            KeptPlace {
                division: 1,
                team: word(5),
                place: 1,
                clubs: 4
            }
        );
        assert_eq!(decision.refused, None);
        assert!(decision.swaps.is_empty() && decision.refresh.is_empty());
    }

    #[test]
    fn a_slot_relegated_out_of_the_lowest_division_takes_its_pool_s_next() {
        let rules = rules(2, None);
        let pools = [TeamPool {
            country: COUNTRY,
            file: 194,
            roster: "POOL.json".to_owned(),
            areas: vec![[0xFF, 0xFF]; 2],
        }];
        let table = offsets();
        let lowest_last = BASE + 7;
        for (career, swapped) in [(0, true), (lowest_last, false)] {
            let mut scratch = table.clone();
            let mut entering = Entering::new();
            let mut state = TeamPools::new();
            let decision = decided(
                end(&rules, &pools, career),
                &finals(2),
                (&mut state, &mut entering),
                &table,
                &mut scratch,
            )
            .expect("within the tables")
            .expect("every division kept");
            assert_eq!(
                scratch[usize::from(lowest_last)],
                1,
                "it keeps its division"
            );
            if swapped {
                let identity = u16::try_from(POOL_SLOTS).expect("512");
                assert_eq!(decision.swaps, [(7, identity)]);
                assert_eq!(entering.slots(), [lowest_last]);
                assert_eq!(
                    decision.refresh,
                    [Refresh {
                        country: COUNTRY,
                        slots: vec![7]
                    }]
                );
            } else {
                assert_eq!(decision.career, Some(0), "the career club's never");
                assert!(decision.swaps.is_empty() && entering.slots().is_empty());
            }
        }
    }

    #[test]
    fn slots_relegated_out_of_the_lowest_division_swap_in_their_order() {
        // The lowest division's last two places its last two clubs the other way round.
        let rules = by_place(2, 2, None);
        let pools = [TeamPool {
            country: COUNTRY,
            file: 194,
            roster: "POOL.json".to_owned(),
            areas: vec![[0xFF, 0xFF]; 2],
        }];
        let mut finals = finals(2);
        let mut reversed = division(1);
        reversed.set_team_entry_offset(2, 3 * ROW_BYTES);
        reversed.set_team_entry_offset(3, 2 * ROW_BYTES);
        finals
            .keep_table(&reversed, &Numbered, 1)
            .expect("numbered");
        let table = offsets();
        let mut entering = Entering::new();
        let decision = decided(
            end(&rules, &pools, 0),
            &finals,
            (&mut TeamPools::new(), &mut entering),
            &table,
            &mut table.clone(),
        )
        .expect("within the tables")
        .expect("every division kept");
        let identity = u16::try_from(POOL_SLOTS).expect("512");
        assert_eq!(decision.swaps, [(6, identity), (7, identity + 1)]);
        assert_eq!(entering.slots(), [BASE + 6, BASE + 7]);
    }

    #[test]
    fn another_country_s_swaps_under_way_are_done_first() {
        let rules = rules(2, None);
        let other = COUNTRY + 1;
        let pool = |country: u8| TeamPool {
            country,
            file: 194,
            roster: "POOL.json".to_owned(),
            areas: vec![[0xFF, 0xFF]; 2],
        };
        let pools = [pool(COUNTRY), pool(other)];
        let mut state = TeamPools::new();
        let identity = u16::try_from(POOL_SLOTS).expect("512");
        assert_eq!(state.assign(&pools, other, 3, identity), None);
        let table = offsets();
        let decision = decided(
            end(&rules, &pools, 0),
            &finals(2),
            (&mut state, &mut Entering::new()),
            &table,
            &mut table.clone(),
        )
        .expect("within the tables")
        .expect("every division kept");
        assert_eq!(
            decision.refresh,
            [
                Refresh {
                    country: other,
                    slots: vec![3]
                },
                Refresh {
                    country: COUNTRY,
                    slots: vec![7]
                }
            ]
        );
    }

    #[test]
    fn a_slot_relegated_twice_is_swapped_once() {
        // The lowest division's last two places both its last club.
        let rules = by_place(2, 2, None);
        let pools = [TeamPool {
            country: COUNTRY,
            file: 194,
            roster: "POOL.json".to_owned(),
            areas: vec![[0xFF, 0xFF]; 2],
        }];
        let mut finals = finals(2);
        let mut twice = division(1);
        twice.set_team_entry_offset(2, 3 * ROW_BYTES);
        finals.keep_table(&twice, &Numbered, 1).expect("numbered");
        let table = offsets();
        let decision = decided(
            end(&rules, &pools, 0),
            &finals,
            (&mut TeamPools::new(), &mut Entering::new()),
            &table,
            &mut table.clone(),
        )
        .expect("within the tables")
        .expect("every division kept");
        let identity = u16::try_from(POOL_SLOTS).expect("512");
        assert_eq!(decision.swaps, [(7, identity)]);
    }

    #[test]
    fn a_club_past_the_season_s_tables_cannot_be_decided() {
        let rules = rules(2, None);
        let table = offsets();
        let short = table[..usize::from(BASE) + 2].to_vec();
        for (old, mut new) in [(short.clone(), table.clone()), (table.clone(), short)] {
            assert_eq!(
                decided(
                    end(&rules, &[], 0),
                    &finals(2),
                    (&mut TeamPools::new(), &mut Entering::new()),
                    &old,
                    &mut new,
                ),
                Err(DecideError::GlobalPastTables(BASE + 2))
            );
        }
    }

    #[test]
    fn a_league_whose_rules_are_unsound_moves_by_place_only() {
        let mut rules = rules(2, Some(vec![0xEE, 0]));
        let table = offsets();
        let mut scratch = table.clone();
        let decision = decided(
            end(&rules, &[], 0),
            &finals(2),
            (&mut TeamPools::new(), &mut Entering::new()),
            &table,
            &mut scratch,
        )
        .expect("within the tables")
        .expect("every division kept");
        assert!(decision.refused.is_some());
        assert_eq!(scratch[usize::from(BASE + 4)], 0, "promoted by place");
        // Fewer counts by place than divisions: no moves at all.
        rules.league.promoted.pop();
        assert!(matches!(
            decided(
                end(&rules, &[], 0),
                &finals(2),
                (&mut TeamPools::new(), &mut Entering::new()),
                &table,
                &mut table.clone(),
            ),
            Err(DecideError::Moves(RulesError::CountsPastLeague(2)))
        ));
    }

    #[test]
    fn the_career_club_s_tie_is_played_as_it_played_it() {
        // Division 0's 4th v division 1's 1st, the winner to division 0.
        let mut spec = vec![
            PlayOffKind::Promotion.into(),
            2,
            1,
            0,
            1,
            0,
            0,
            0,
            4,
            0,
            0,
            1,
            1,
            0,
        ];
        spec.extend([1, 1, 0, 0, 0, 0, 0, 1, 0]);
        let rules = by_place(2, 0, Some(spec));
        let table = offsets();
        let (upper, lower) = (word(3), word(4));
        for (winner, moved) in [(upper, 0), (lower, 1)] {
            let mut end = end(&rules, &[], 0);
            end.played.group_tie = Some(PlayedTie {
                a: upper,
                b: lower,
                winner,
            });
            let mut scratch = table.clone();
            decided(
                end,
                &finals(2),
                (&mut TeamPools::new(), &mut Entering::new()),
                &table,
                &mut scratch,
            )
            .expect("within the tables")
            .expect("every division kept");
            let at = |identity: u16| usize::from(BASE + identity);
            assert_eq!((scratch[at(3)], scratch[at(4)]), (moved, 1 - moved));
        }
    }

    #[test]
    fn a_round_not_played_read_is_noted() {
        // A title of a group then a final of its placings, as a Super Cup: not played.
        let mut spec = vec![
            PlayOffKind::Title.into(),
            2,
            2,
            0,
            0,
            SUPERCUP_FLAG,
            0,
            0,
            1,
            0,
            0,
            0,
            2,
            0,
        ];
        spec.extend([2, GROUP | 1, 0, 0, 0, 0, 0, 1, 0, 0]);
        spec.extend([1, 1, 0, 0, 0, 0, PLACINGS, PLACINGS | 1, 0]);
        let rules = by_place(2, 0, Some(spec));
        let table = offsets();
        let decision = decided(
            end(&rules, &[], 0),
            &finals(2),
            (&mut TeamPools::new(), &mut Entering::new()),
            &table,
            &mut table.clone(),
        )
        .expect("within the tables")
        .expect("every division kept");
        assert!(decision.read_unplayed);
    }

    #[test]
    fn the_fixed_tiers_are_played_with_the_career_club_s_results() {
        let rules = italian(3);
        let table = vec![0; GLOBALS];
        let mut end = end(&rules, &[], 0);
        // Held whatever the points: the play-off won by the 7th, the play-out by the 17th, the
        // lower tier's play-off by group 1's 5th.
        end.test_held = true;
        end.played = PlayedContests {
            cup_winner: 0,
            lower_play_off: word(tier_club(2, 4)),
            upper_play_out: word(tier_club(1, 16)),
            upper_play_off: word(tier_club(1, 6)),
            group_tie: None,
        };
        let mut scratch = table.clone();
        let decision = decided(
            end,
            &italian_finals(),
            (&mut TeamPools::new(), &mut Entering::new()),
            &table,
            &mut scratch,
        )
        .expect("within the tables")
        .expect("every division kept");
        assert_eq!(decision.refused, None);
        assert_eq!(
            moved(&scratch),
            [
                (tier_club(1, 6), -1),
                (tier_club(1, 15), 1),
                (tier_club(2, 4), -1)
            ]
        );
    }

    #[test]
    fn the_lower_tier_s_cup_winner_is_the_brackets_own() {
        // The brackets' own outcome for each cup winner (its place is a seed's of the lower
        // tier's first round; the brackets' generator rarely lets that slot win through).
        let rules = italian(3);
        let finals = italian_finals();
        let table = vec![0; GLOBALS];
        for cup_winner in [0, word(tier_club(3, 12))] {
            let season = FixedTiersSeason {
                upper_play_off: 0,
                upper_play_out: 0,
                lower_play_off: 0,
                cup_winner,
                test_held: false,
            };
            let moves =
                fixed_tier_brackets(&finals.tables(), rules.league(), &season).expect("played");
            let mut expected = table.clone();
            for played in &moves {
                expected[usize::from(played.glob)] = played.delta;
            }
            let mut end = end(&rules, &[], 0);
            end.played.cup_winner = cup_winner;
            let mut scratch = table.clone();
            decided(
                end,
                &finals,
                (&mut TeamPools::new(), &mut Entering::new()),
                &table,
                &mut scratch,
            )
            .expect("within the tables")
            .expect("every division kept");
            assert_eq!(scratch, expected);
        }
    }

    #[test]
    fn unsound_fixed_tiers_are_refused_their_moves_by_place_only() {
        let rules = italian(GROUPS_PAST);
        let table = vec![0; GLOBALS];
        let mut scratch = table.clone();
        let decision = decided(
            end(&rules, &[], 0),
            &italian_finals(),
            (&mut TeamPools::new(), &mut Entering::new()),
            &table,
            &mut scratch,
        )
        .expect("within the tables")
        .expect("every division kept");
        assert!(matches!(decision.refused, Some(RulesError::Check(_))));
        assert!(moved(&scratch).is_empty());
    }

    /// A title play-off of a group of division `division`'s first three.
    fn title(division: u8) -> Vec<u8> {
        title_of(&[1, 2, 3].map(|place| [0, division, place, 0]))
    }

    /// A title play-off of a group of three `entrants`.
    fn title_of(entrants: &[[u8; 4]; 3]) -> Vec<u8> {
        let mut bytes = vec![PlayOffKind::Title.into(), 3, 1, 0, 0, 0];
        bytes.extend(entrants.iter().flatten());
        bytes.extend([3, GROUP | 1, 0, 0, 0, 0, 0, 1, 2, 0, 0, 0]);
        bytes
    }

    #[test]
    fn a_lower_tier_s_title_is_no_champion_for_the_qualifiers() {
        // A lower tier's title by place, or by its clubs' team words.
        let by_team =
            title_of(&[4, 5, 6].map(|identity| [EntrantSource::Team.into(), 0, COUNTRY, identity]));
        for lower in [title(1), by_team] {
            lower_title(lower);
        }
    }

    /// A season end of the title play-offs `lower` then division 0's.
    fn lower_title(lower: Vec<u8>) {
        let mut spec = lower;
        spec.extend(title(0));
        spec.push(0);
        let rules = rules(2, Some(spec));
        let mut state = SeasonEndState::default();
        let table = offsets();
        let decision = decide(
            end(&rules, &[], 0),
            &finals(2),
            (&mut state, &mut StageBanks::default()),
            (&mut TeamPools::new(), &mut Entering::new()),
            &table,
            &mut table.clone(),
        )
        .expect("within the tables")
        .expect("every division kept");
        assert_eq!(decision.refused, None);
        let titles: Vec<u16> = state
            .knockouts
            .results()
            .iter()
            .filter(|result| result.kind == Some(ResultKind::Title))
            .map(|result| result.team[0])
            .collect();
        assert_eq!(titles.len(), 2, "both played");
        assert_eq!(decision.champions, titles[1..]);
        assert!((0..3).map(word).any(|top| decision.champions == [top]));
    }
}
