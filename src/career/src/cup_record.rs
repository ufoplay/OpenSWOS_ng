//! What a world's career keeps of its cup matches for the cups' summary (upstream
//! src/cup_record.c, include/cup_record.h; the SWOS 96/97 Mod 4.1's STAT > SUMMARY, its
//! `ctview` record): the career club's European cup of a league phase this season (the phase's
//! final table, every knockout match after it), and the other confederations' cups' matches the
//! game played this edition (the career club's group and ties: their scores, which the
//! confederations' engine does not have). Kept with the career. A world whose career keeps none
//! has no summary: upstream's `World_Current` checks, World 1996-97 records nothing.

use openswos_sim::record_number;
use openswos_world_rules_resource::ContinentalCups;
use thiserror::Error;

use super::state::CareerState;
use super::state_hooks::CareerPhaseHost;
use openswos_competition::conti::{Conti, EDITION_MARK};
use openswos_competition::cup::ResultFlags;
use openswos_competition::league_phase::PhaseContests;
use openswos_sim::Squads;

/// The career club's identity in a match (`&_careerTeam`).
const CAREER_CLUB: i32 = -1;

/// The league phase's final table's rows kept at most (`CUP_RECORD_TABLE`).
pub const TABLE_ROWS: usize = 36;

/// The European cup's matches kept at most (`CUP_RECORD_GAMES`; its knockouts play 45 at
/// most).
pub const EURO_MATCHES: usize = 96;

/// The other confederations' cups' matches kept at most (`CUP_RECORD_CONTI`; a main round's
/// groups play 96, its knockouts the rest).
pub const CONTI_MATCHES: usize = 160;

/// A side's goals or penalties kept at most (`> 99 ? 99`).
const MOST_GOALS: u16 = 99;

/// The European cup's first knockout stage (a kept match's `round`).
const FIRST_STAGE: u8 = 1;

/// Where a confederation's match's cup sits in its kept round (`cup << 4`).
const CUP_SHIFT: u8 = 4;

/// The bits of its round a confederation's match keeps (`round & 15`).
const ROUND_MASK: u8 = 0x0F;

/// A kept match's flags (upstream's `CUPREC_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SummaryFlags;

impl SummaryFlags {
    /// A tie's second leg (`CUPREC_LEG2`).
    pub(crate) const SECOND_LEG: u8 = 0x01;
    /// Extra time played (`CUPREC_ET`).
    pub(crate) const EXTRA_TIME: u8 = 0x02;
    /// Penalties, the match's `penalties` (`CUPREC_PENS`).
    pub(crate) const PENALTIES: u8 = 0x04;
    /// The tie was decided by this match (`CUPREC_DECIDED`).
    pub(crate) const DECIDED: u8 = 0x08;
    /// The second side went through (`CUPREC_T2WON`).
    pub(crate) const SECOND_WON: u8 = 0x10;
    /// A group or league match, not a tie's (`CUPREC_LEAGUE`).
    pub(crate) const LEAGUE: u8 = 0x20;
}

/// A match kept (`CupRecGame`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct SummaryMatch {
    /// European: its knockout stage, 1 the first; a confederation's: its cup `<< 4 |` its
    /// round (`round`).
    pub round: u8,
    /// Its [`SummaryFlags`] (`flags`).
    pub flags: u8,
    /// Its goals, extra time's in, the first side's first, each 99 at most (`g1`, `g2`).
    pub goals: [u8; 2],
    /// Its shoot-out's penalties, each 99 at most, else none (`p1`, `p2`).
    pub penalties: [u8; 2],
    /// Its sides' team words `{country, ordinal}`, the first at home (`t1`, `t2`).
    pub teams: [u16; 2],
}

/// A row of the league phase's final table kept (`table`, `points`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct SummaryRow {
    /// Its club's team word.
    pub team: u16,
    /// Its points, 255 at most.
    pub points: u8,
}

/// A match the engine played or simulated, as the summary hears it (`CupRecord_Match`'s
/// arguments).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HeardMatch {
    /// Its sides' team words, the first at home (`t1`, `t2`).
    pub teams: [u16; 2],
    /// Its goals, extra time's in (`g1`, `g2`).
    pub goals: [u16; 2],
    /// A tie's flags byte ([`ResultFlags`]; a league match's its own, `flags`).
    pub flags: u8,
    /// Its shoot-out's penalties (`p1`, `p2`).
    pub penalties: [u16; 2],
    /// A group or league match, not a tie's (`league`).
    pub league: bool,
}

/// A match's side of no selected team (upstream reads past the selection).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Error)]
#[error("a side {0} of no selected team")]
pub(crate) struct UnknownSide(pub i32);

/// A match a career's game played or simulated, its sides the career's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct CareerMatch {
    /// Its sides' identities, the home side first (the career club's `-1`, a selected team's
    /// index).
    pub sides: [i32; 2],
    /// Its goals, extra time's in.
    pub goals: [u16; 2],
    /// Its flags byte (a tie's [`ResultFlags`], a league match's).
    pub flags: u8,
    /// Its shoot-out's penalties (a league match's none).
    pub penalties: [u8; 2],
    /// A league match (a group's or a league phase's among them), not a tie's.
    pub league: bool,
}

impl CareerMatch {
    /// The match as the summary hears it: its sides' team words `{country, ordinal}`, the
    /// club's record's or a selected team's of `squads`.
    ///
    /// # Errors
    ///
    /// [`UnknownSide`] for a side of no selected team.
    pub(crate) fn heard(
        &self,
        state: &CareerState,
        squads: &Squads,
    ) -> Result<HeardMatch, UnknownSide> {
        let word = |identity: i32| -> Result<u16, UnknownSide> {
            if identity == CAREER_CLUB {
                let [country, ordinal, ..] = &*state.club;
                return Ok(u16::from_be_bytes([*country, *ordinal]));
            }
            let team = usize::try_from(identity)
                .ok()
                .and_then(|index| squads.selected.get(index))
                .ok_or(UnknownSide(identity))?;
            let record = team.image();
            Ok(record_number(record))
        };
        Ok(HeardMatch {
            teams: [word(self.sides[0])?, word(self.sides[1])?],
            goals: self.goals,
            flags: self.flags,
            penalties: self.penalties.map(u16::from),
            league: self.league,
        })
    }

    /// The match, played in contest `comp_id`, told the career's world `host`
    /// ([`CareerPhaseHost::match_heard`]): upstream's `CupRecord_Match` of every result of a
    /// career's game, the club's or not.
    ///
    /// # Errors
    ///
    /// [`UnknownSide`] for a side of no selected team.
    pub(crate) fn tell(
        &self,
        host: &mut dyn CareerPhaseHost,
        (state, squads): (&mut CareerState, &Squads),
        comp_id: u8,
    ) -> Result<(), UnknownSide> {
        let heard = self.heard(state, squads)?;
        host.match_heard(state, comp_id, &heard);
        Ok(())
    }
}

/// Where a match was played, as the summary reads it.
#[derive(Debug, Clone, Copy)]
pub struct MatchContest<'a> {
    /// The contest under way's id (`_diyCompetitionStart`'s `field_2E`).
    pub comp_id: u8,
    /// The contests the world plays as league phases (`LeaguePhase_IsCup`).
    pub phases: &'a PhaseContests,
    /// The world's other confederations' cups and their engine, none in a world of none.
    pub continental: Option<(&'a ContinentalCups, &'a Conti)>,
}

/// The cups' summary (`CupRecordState`, `g_cupRecord`): a new career's or a load's is empty
/// ([`Default`]: `CupRecord_Reset`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct CupSummary {
    /// The season its European table was kept in (the world's seasons ended + 1), 0 none
    /// (`euroSeason`).
    pub euro_season: u8,
    /// The European contest's id (`euroComp`).
    pub euro_comp: u8,
    /// The league phase's final order, at most [`TABLE_ROWS`] (`table`, `points`, `nTable`).
    pub table: Vec<SummaryRow>,
    /// The European cup's knockout matches, at most [`EURO_MATCHES`] (`games`, `nGames`).
    pub euro: Vec<SummaryMatch>,
    /// The confederations' edition it is of (the editions built + 1), 0 none
    /// (`contiEdition`).
    pub conti_edition: u8,
    /// The confederations' cups' matches, at most [`CONTI_MATCHES`] (`conti`, `nConti`).
    pub conti: Vec<SummaryMatch>,
}

impl CupSummary {
    /// A season's start (`CupRecord_SeasonStart`): the European record begins again.
    pub fn season_start(&mut self) {
        self.euro_season = 0;
        self.euro_comp = 0;
        self.table.clear();
        self.euro.clear();
    }

    /// A league phase's final table (`CupRecord_LeaguePhaseEnd`): contest `comp_id`'s order
    /// `teams` and their `points`, kept (the first [`TABLE_ROWS`]) when the career club `club`
    /// is among them (none: a national team's manager), of the season after the world's
    /// `seasons` ended; its knockout matches begun again.
    pub fn league_phase_ended(
        &mut self,
        (comp_id, seasons): (u8, u8),
        (teams, points): (&[u16], &[u16]),
        club: Option<u16>,
    ) {
        let Some(club) = club else {
            return;
        };
        let rows: Vec<SummaryRow> = teams
            .iter()
            .zip(points)
            .take(TABLE_ROWS)
            .map(|(&team, &points)| SummaryRow {
                team,
                points: u8::try_from(points).unwrap_or(u8::MAX),
            })
            .collect();
        // Only the career club's own European cup, as the Mod's.
        if !rows.iter().any(|row| row.team == club) {
            return;
        }
        self.euro_season = seasons.wrapping_add(1);
        self.euro_comp = comp_id;
        self.euro.clear();
        self.table = rows;
    }

    /// A match the engine played or simulated in `contest` (`CupRecord_Match`): a knockout
    /// match of the career club's league-phase cup kept at its stage; any match of the other
    /// confederations' cups' contests while an edition is under way and the club has a game
    /// in it, at its cup's round (the record begun again for a new edition).
    pub fn record_match(&mut self, contest: &MatchContest<'_>, heard: &HeardMatch) {
        let id = contest.comp_id;
        if contest.phases.format(id).is_some() {
            // The league phase itself is its final table's; another club's cup is not kept.
            if heard.league || self.table.is_empty() || self.euro_comp != id {
                return;
            }
            if self.euro.len() < EURO_MATCHES {
                let stage = self.stage_of(heard);
                self.euro.push(kept(heard, stage));
            }
            return;
        }
        let Some((cups, conti)) = contest.continental else {
            return;
        };
        if id != cups.tie_comp_id && id != cups.main_comp_id || conti.edition.mark != EDITION_MARK {
            return;
        }
        let Some(segment) = &conti.segment else {
            return;
        };
        let edition = edition_now(conti);
        if self.conti_edition != edition {
            self.conti_edition = edition;
            self.conti.clear();
        }
        if self.conti.len() < CONTI_MATCHES {
            // Faithful to the original: the cup's high bits are shifted out of the byte.
            let round = segment.cup << CUP_SHIFT | segment.round & ROUND_MASK;
            self.conti.push(kept(heard, round));
        }
    }

    /// The European record (`CupRecord_Euro`): this, once a league phase's table is kept.
    #[must_use]
    pub fn euro_record(&self) -> Option<&Self> {
        (!self.table.is_empty()).then_some(self)
    }

    /// The confederations' record (`CupRecord_Conti`): this, when it is of the edition `conti`
    /// builds now and keeps a match.
    #[must_use]
    pub fn conti_record(&self, conti: &Conti) -> Option<&Self> {
        (self.conti_edition != 0
            && self.conti_edition == edition_now(conti)
            && !self.conti.is_empty())
        .then_some(self)
    }

    /// A European knockout match's stage: the last kept's, the next once that one has had a
    /// second leg or already has one of the match's clubs (a first leg or a single match
    /// opening it); the first for the first.
    fn stage_of(&self, heard: &HeardMatch) -> u8 {
        let Some(last) = self.euro.last() else {
            return FIRST_STAGE;
        };
        let stage = last.round;
        if heard.flags & ResultFlags::RETURN_LEG != 0 {
            return stage;
        }
        let [a, b] = heard.teams;
        let next = self.euro.iter().any(|game| {
            game.round == stage
                && (game.flags & SummaryFlags::SECOND_LEG != 0
                    || game.teams.contains(&a)
                    || game.teams.contains(&b))
        });
        stage.wrapping_add(u8::from(next))
    }
}

/// The confederations' edition under way (`CT_ST.season + 1`, a byte).
fn edition_now(conti: &Conti) -> u8 {
    conti.holders.season.wrapping_add(1).to_le_bytes()[0]
}

/// `heard` kept at `round` (`put`): its goals and penalties at most 99, a group or league
/// match's flags its own; a tie's from its flags byte, its penalties a shoot-out's.
fn kept(heard: &HeardMatch, round: u8) -> SummaryMatch {
    let most = |value: u16| value.min(MOST_GOALS).to_le_bytes()[0];
    let mut game = SummaryMatch {
        round,
        flags: 0,
        goals: heard.goals.map(most),
        penalties: [0, 0],
        teams: heard.teams,
    };
    if heard.league {
        game.flags = SummaryFlags::LEAGUE;
        return game;
    }
    let flags = heard.flags;
    if flags & ResultFlags::RETURN_LEG != 0 {
        game.flags |= SummaryFlags::SECOND_LEG;
    }
    if flags & ResultFlags::EXTRA_TIME != 0 {
        game.flags |= SummaryFlags::EXTRA_TIME;
    }
    if flags & ResultFlags::DECIDED != 0 {
        game.flags |= SummaryFlags::DECIDED;
        if flags & ResultFlags::AWAY_WON != 0 {
            game.flags |= SummaryFlags::SECOND_WON;
        }
    }
    if flags & ResultFlags::PENALTIES != 0 {
        game.flags |= SummaryFlags::PENALTIES;
        game.penalties = heard.penalties.map(most);
    }
    game
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::auto_advance::tests::squads;
    use crate::roster::tests::career;
    use openswos_competition::conti::Segment;
    use openswos_competition::conti::fixture::cups;
    use openswos_competition::league_phase::{CLUBS, Cards, CareerResult, Format, PhaseError};
    use openswos_competition::running::RunningCompetition;
    use openswos_competition::states::ContestHost;
    use openswos_competition::table::{Score, TableTeams};
    use openswos_competition::tournament::TournamentState;
    use openswos_world_rules_resource::{RoundKind, TieLevel};

    /// A career's world that keeps the matches it hears, each with its contest's id, and
    /// answers the rest as a world of no league phase.
    #[derive(Debug, Default)]
    pub(crate) struct Hearing(pub(crate) Vec<(u8, HeardMatch)>);

    impl CareerPhaseHost for Hearing {
        fn file_country(&self, _: &CareerState, file: u8) -> u8 {
            file
        }

        fn season(&self, _: &CareerState) -> u8 {
            0
        }

        fn pot_key(&mut self, _: &mut CareerState, _: u8, _: u16, value: u32) -> u32 {
            value
        }

        fn stage_started(&mut self, _: &mut CareerState, _: u8, _: &[u16; CLUBS]) {}

        fn played_cards(&mut self, _: &mut CareerState, _: u16, _: u16) -> Option<[Cards; 2]> {
            None
        }

        fn result(&mut self, _: &mut CareerState, _: u8, _: (u16, u16), _: Score) {}

        fn prized_club(&self, _: &CareerState) -> Option<u16> {
            None
        }

        fn career_result(&mut self, _: &mut CareerState, _: CareerResult<'_>) {}

        fn phase_ended(&mut self, _: &mut CareerState, _: u8, _: (&[u16; CLUBS], &[u16; CLUBS])) {}

        fn knockout_drawn(&mut self, _: &mut CareerState, _: u8, _: i16, _: &[u16]) {}

        fn match_heard(&mut self, _: &mut CareerState, competition: u8, heard: &HeardMatch) {
            self.0.push((competition, *heard));
        }

        fn state_contest<'s>(&'s mut self, _: &'s mut CareerState) -> Option<ContestHost<'s>> {
            None
        }

        fn groups_ending(
            &mut self,
            _: &mut CareerState,
            _: &RunningCompetition,
            _: &dyn TableTeams,
        ) -> Result<(), PhaseError> {
            Ok(())
        }

        fn groups_ended(&mut self, _: &mut CareerState, _: u8, _: &mut TournamentState) {}
    }

    #[test]
    fn a_match_is_told_with_the_club_s_and_the_selected_teams_words() {
        let (mut state, squads) = (career(), squads(None));
        state.club[..2].copy_from_slice(&[0x0B, 0x01]);
        let game = CareerMatch {
            sides: [CAREER_CLUB, 2],
            goals: [3, 1],
            flags: 0x82,
            penalties: [4, 5],
            league: false,
        };
        let mut world = Hearing::default();
        assert_eq!(game.tell(&mut world, (&mut state, &squads), PHASE), Ok(()));
        let heard = HeardMatch {
            teams: [0x0B01, 0x0002],
            goals: [3, 1],
            flags: 0x82,
            penalties: [4, 5],
            league: false,
        };
        assert_eq!(world.0, [(PHASE, heard)]);
        let missing = CareerMatch {
            sides: [9, CAREER_CLUB],
            ..game
        };
        assert_eq!(
            missing.tell(&mut world, (&mut state, &squads), PHASE),
            Err(UnknownSide(9))
        );
        assert_eq!(world.0.len(), 1, "none told");
    }

    /// The career club.
    const CLUB: u16 = 0x0B01;

    /// The league-phase contest.
    const PHASE: u8 = 0x30;

    /// A league phase of `PHASE`.
    fn phases() -> PhaseContests {
        PhaseContests::new(vec![(PHASE, Format::FourPots)])
    }

    /// A tie's match of `teams`, `flags`, 1-0, penalties 5-4.
    fn tie(teams: [u16; 2], flags: u8) -> HeardMatch {
        HeardMatch {
            teams,
            goals: [1, 0],
            flags,
            penalties: [5, 4],
            league: false,
        }
    }

    /// A summary of the club's league phase kept.
    fn kept_phase() -> CupSummary {
        let mut summary = CupSummary::default();
        summary.league_phase_ended((PHASE, 2), (&[0x0101, CLUB], &[20, 300]), Some(CLUB));
        summary
    }

    /// An engine of an edition under way, its segment cup `cup`, round `round`, editions
    /// built `season`.
    fn conti(cup: u8, round: u8, season: u16) -> Conti {
        let mut conti = Conti::new();
        conti.edition.mark = EDITION_MARK;
        conti.holders.season = season;
        conti.segment = Some(Segment {
            cup,
            round,
            kind: RoundKind::Knockout,
            main: false,
            live: false,
            legs: 0,
            level: TieLevel::Penalties,
            month: 0,
            position: 0,
            clubs: Vec::new(),
        });
        conti
    }

    #[test]
    fn the_club_s_league_phase_table_is_kept_with_its_points_capped() {
        let summary = kept_phase();
        assert_eq!(summary.euro_season, 3);
        assert_eq!(summary.euro_comp, PHASE);
        assert_eq!(
            summary.table,
            [
                SummaryRow {
                    team: 0x0101,
                    points: 20
                },
                SummaryRow {
                    team: CLUB,
                    points: 255
                }
            ]
        );
        assert_eq!(summary.euro_record(), Some(&summary));
        let mut other = CupSummary::default();
        other.league_phase_ended((PHASE, 2), (&[0x0101], &[3]), Some(CLUB));
        other.league_phase_ended((PHASE, 2), (&[CLUB], &[3]), None);
        assert_eq!(other, CupSummary::default());
        assert_eq!(other.euro_record(), None);
    }

    #[test]
    fn only_the_first_rows_are_kept_and_the_club_looked_for_among_them() {
        let teams: Vec<u16> = (1..=40).collect();
        let points = vec![1; 40];
        let mut summary = CupSummary::default();
        summary.league_phase_ended((PHASE, 0), (&teams, &points), Some(38));
        assert_eq!(summary, CupSummary::default());
        summary.league_phase_ended((PHASE, 0), (&teams, &points), Some(36));
        assert_eq!(summary.table.len(), TABLE_ROWS);
    }

    #[test]
    fn knockout_stages_follow_second_legs_and_clubs_seen() {
        let mut summary = kept_phase();
        let contest = MatchContest {
            comp_id: PHASE,
            phases: &phases(),
            continental: None,
        };
        let leg2 = ResultFlags::RETURN_LEG | ResultFlags::DECIDED | ResultFlags::PLAYED;
        for (teams, flags) in [
            ([1, 2], ResultFlags::PLAYED),
            ([3, 4], ResultFlags::PLAYED),
            ([2, 1], leg2),
            ([4, 3], leg2),
            ([1, 3], ResultFlags::PLAYED),
            ([5, 6], ResultFlags::PLAYED),
        ] {
            summary.record_match(&contest, &tie(teams, flags));
        }
        let stages: Vec<u8> = summary.euro.iter().map(|game| game.round).collect();
        assert_eq!(stages, [1, 1, 1, 1, 2, 2]);
        let mut fresh = kept_phase();
        fresh.record_match(&contest, &tie([1, 2], ResultFlags::PLAYED));
        fresh.record_match(&contest, &tie([2, 3], ResultFlags::PLAYED));
        assert_eq!(fresh.euro[1].round, 2);
    }

    #[test]
    fn a_tie_s_flags_and_penalties_are_kept_and_its_goals_capped() {
        let mut summary = kept_phase();
        let contest = MatchContest {
            comp_id: PHASE,
            phases: &phases(),
            continental: None,
        };
        let all = ResultFlags::RETURN_LEG
            | ResultFlags::EXTRA_TIME
            | ResultFlags::DECIDED
            | ResultFlags::AWAY_WON
            | ResultFlags::PENALTIES;
        let mut heard = tie([1, 2], all);
        heard.goals = [150, 3];
        heard.penalties = [100, 4];
        summary.record_match(&contest, &heard);
        summary.record_match(&contest, &tie([3, 4], ResultFlags::AWAY_WON));
        assert_eq!(
            summary.euro,
            [
                SummaryMatch {
                    round: 1,
                    flags: 0x1F,
                    goals: [99, 3],
                    penalties: [99, 4],
                    teams: [1, 2],
                },
                // The first's second leg opens the next stage.
                SummaryMatch {
                    round: 2,
                    flags: 0,
                    goals: [1, 0],
                    penalties: [0, 0],
                    teams: [3, 4],
                }
            ]
        );
    }

    #[test]
    fn league_matches_other_cups_and_no_table_keep_nothing() {
        let phases = phases();
        let contest = |comp_id| MatchContest {
            comp_id,
            phases: &phases,
            continental: None,
        };
        let mut summary = kept_phase();
        let before = summary.clone();
        let mut league = tie([1, 2], ResultFlags::PLAYED);
        league.league = true;
        summary.record_match(&contest(PHASE), &league);
        summary.record_match(&contest(PHASE + 1), &tie([1, 2], 0));
        assert_eq!(summary, before);
        let mut empty = CupSummary::default();
        empty.record_match(&contest(PHASE), &tie([1, 2], 0));
        assert_eq!(empty, CupSummary::default());
        let mut other = kept_phase();
        other.euro_comp = PHASE + 1;
        let others = PhaseContests::new(vec![
            (PHASE, Format::FourPots),
            (PHASE + 1, Format::SixPots),
        ]);
        other.record_match(
            &MatchContest {
                comp_id: PHASE,
                phases: &others,
                continental: None,
            },
            &tie([1, 2], 0),
        );
        assert!(other.euro.is_empty());
    }

    #[test]
    fn the_european_matches_stop_at_their_room() {
        let mut summary = kept_phase();
        let contest = MatchContest {
            comp_id: PHASE,
            phases: &phases(),
            continental: None,
        };
        for _ in 0..=EURO_MATCHES {
            summary.record_match(&contest, &tie([1, 2], ResultFlags::RETURN_LEG));
        }
        assert_eq!(summary.euro.len(), EURO_MATCHES);
        summary.season_start();
        assert_eq!(summary, CupSummary::default());
    }

    #[test]
    fn a_confederation_s_matches_are_kept_by_edition_at_their_cup_s_round() {
        let cups = cups();
        let phases = PhaseContests::none();
        let engine = conti(0x13, 0x25, 0x01FF);
        let contest = |comp_id, engine| MatchContest {
            comp_id,
            phases: &phases,
            continental: Some((&cups, engine)),
        };
        let mut summary = CupSummary::default();
        let mut league = tie([1, 2], ResultFlags::PLAYED | ResultFlags::DECIDED);
        league.league = true;
        summary.record_match(&contest(cups.main_comp_id, &engine), &league);
        summary.record_match(&contest(cups.tie_comp_id, &engine), &tie([3, 4], 0));
        assert_eq!(summary.conti_edition, 0);
        assert_eq!(
            summary.conti,
            [
                SummaryMatch {
                    round: 0x35,
                    flags: SummaryFlags::LEAGUE,
                    goals: [1, 0],
                    penalties: [0, 0],
                    teams: [1, 2],
                },
                SummaryMatch {
                    round: 0x35,
                    flags: 0,
                    goals: [1, 0],
                    penalties: [0, 0],
                    teams: [3, 4],
                }
            ]
        );
        assert_eq!(summary.conti_record(&engine), None);
        let next = conti(1, 2, 1);
        summary.record_match(&contest(cups.tie_comp_id, &next), &tie([5, 6], 0));
        assert_eq!(summary.conti_edition, 2);
        assert_eq!(summary.conti.len(), 1);
        assert_eq!(summary.conti[0].round, 0x12);
        assert_eq!(summary.conti_record(&next), Some(&summary));
        assert_eq!(summary.conti_record(&conti(1, 2, 2)), None);
    }

    #[test]
    fn a_confederation_s_matches_need_its_contests_an_edition_and_a_game() {
        let cups = cups();
        let phases = PhaseContests::none();
        let mut ended = conti(0, 0, 0);
        ended.edition.mark = 0;
        let mut no_game = conti(0, 0, 0);
        no_game.segment = None;
        let engine = conti(0, 0, 0);
        let mut summary = CupSummary::default();
        for (comp_id, engine) in [
            (cups.tie_comp_id, &ended),
            (cups.main_comp_id, &no_game),
            (cups.tie_comp_id.wrapping_add(cups.main_comp_id), &engine),
        ] {
            let contest = MatchContest {
                comp_id,
                phases: &phases,
                continental: Some((&cups, engine)),
            };
            summary.record_match(&contest, &tie([1, 2], 0));
        }
        let none = MatchContest {
            comp_id: cups.tie_comp_id,
            phases: &phases,
            continental: None,
        };
        summary.record_match(&none, &tie([1, 2], 0));
        assert_eq!(summary, CupSummary::default());
        let contest = MatchContest {
            comp_id: cups.tie_comp_id,
            phases: &phases,
            continental: Some((&cups, &engine)),
        };
        for _ in 0..=CONTI_MATCHES {
            summary.record_match(&contest, &tie([1, 2], 0));
        }
        assert_eq!(summary.conti.len(), CONTI_MATCHES);
    }
}
