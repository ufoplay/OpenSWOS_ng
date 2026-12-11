//! A world's cups of the career's play-offs' slot, together (docs/PLAN.md M8 #6e4a; upstream
//! src/career_teams.c `Career_AdvanceToNextTeamSelectionKeyCacheEntry`'s `CupD_Step`,
//! `SuperCup_Step`, `Ic2026_Step`; src/career_init.c's `CupD_SeasonStart`,
//! `SuperCup_SeasonStart` and its slots' restore, `CupD_RestoreSlot`, `SuperCup_RestoreSlot`,
//! `Ic2026_RestoreSlot`; src/world_cups.c `WorldCups_RoundStringIndex`'s; src/diy_competition.c's
//! decided tie, `CupD_TieDecided`, `SuperCup_TieDecided`, `Ic2026_TieDecided`): the level cup,
//! the Super Cups and the first season's cup share the play-offs' slot. Each builds the career
//! club's tie there when the slot is free of the others' (a decided tie giving way), in
//! upstream's order; the slot's holder is the session's, a load restoring it in that order.

use openswos_rng::Rng;

use super::first_season_cup::{FirstSeasonCareer, FirstSeasonCup, FirstSeasonCupState, ResultLine};
use super::level_cup::{
    LevelCup, LevelCupBuild, LevelCupCareer, LevelCupError, LevelCupSession, LevelCupState,
};
use super::rules_library::Winners;
use super::slot_cup::{SlotCup, SlotTie};
use super::super_cup::{LoadedSlot, SuperCupCareer, SuperCupState, SuperCups};

/// What holds the career's play-offs' slot (upstream `_diyCompetitionPtr`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PlayOffsHolder {
    /// Nothing.
    #[default]
    Empty,
    /// The level cup's tie.
    LevelCup,
    /// A Super Cup's tie.
    SuperCup,
    /// The first season's cup's tie.
    FirstSeasonCup,
    /// Another contest: a play-off.
    Other,
}

/// What holds the career's league cup's slot (upstream `_tertiaryCompetitionPtr`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum LeagueCupHolder {
    /// Nothing.
    #[default]
    Empty,
    /// The rest of the level cup, from its round of 64.
    LevelCup,
    /// Another contest.
    Other,
}

/// The slots' holders, the session's (not saved: a load restores them, [`SlotCups::restore`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct SlotHolders {
    /// The play-offs' slot's.
    pub play_offs: PlayOffsHolder,
    /// The league cup's slot's.
    pub league_cup: LeagueCupHolder,
}

/// The cups' states, the career's (`g_worldCupD`, `g_worldSuperCup`, `g_ic2026`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotCupsState {
    /// The level cup's.
    pub level_cup: LevelCupState,
    /// The Super Cups'.
    pub super_cup: SuperCupState,
    /// The first season's cup's.
    pub first_season_cup: FirstSeasonCupState,
}

impl SlotCupsState {
    /// The tie of the cup whose record the play-offs' slot holds (`holder`: `CupD_InSlot4`,
    /// `SuperCup_InSlot4`, `Ic2026_InSlot4`, at most one of them not 0); none for none.
    #[must_use]
    pub fn slot_tie(&self, holder: PlayOffsHolder) -> Option<SlotTie> {
        match holder {
            PlayOffsHolder::LevelCup => self.level_cup.slot_tie(true),
            PlayOffsHolder::SuperCup => self.super_cup.slot_tie(true),
            PlayOffsHolder::FirstSeasonCup => self.first_season_cup.slot_tie(true),
            PlayOffsHolder::Empty | PlayOffsHolder::Other => None,
        }
    }

    /// Whether the play-offs' slot held by `holder` is free for `cup`'s tie (each cup's
    /// `slot4_free` but the world play-off's check): empty, the cup's own, or another cup's tie
    /// decided and giving way.
    fn free_for(&self, holder: PlayOffsHolder, cup: PlayOffsHolder) -> bool {
        holder == PlayOffsHolder::Empty
            || holder == cup
            || self.slot_tie(holder) == Some(SlotTie::Decided)
    }
}

/// The career's facts the cups read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotCupsCareer {
    /// The career club's team word, its file high (`_careerTeam`'s, `_selTeamNumber`).
    pub club: u16,
    /// A club's career, not a national team's (`_gameType` 4, `_isNationalSelector` clear).
    pub plays: bool,
    /// The world's seasons ended (`g_worldCups.seasons`).
    pub seasons: u8,
    /// A world play-off is under way (`g_worldPlayoff.kind`): the level cup and the Super Cups
    /// leave the slot to it.
    pub world_playoff: bool,
}

/// What the cups read of the season: the level cup's session and the season's league offsets,
/// the SEASON WINNERS page.
#[derive(Debug, Clone, Copy)]
pub struct SlotCupsSeason<'s> {
    /// The level cup's session.
    pub session: &'s LevelCupSession,
    /// The season's league offsets (`_diyLeagueSeasonStateTable`).
    pub offsets: &'s [i8],
    /// The SEASON WINNERS page.
    pub winners: &'s Winners,
}

/// A cup of the play-offs' slot's day, in upstream's order of steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotCupKind {
    /// The level cup (`CupD_Step`).
    LevelCup,
    /// The Super Cups (`SuperCup_Step`).
    SuperCups,
    /// The first season's cup (`Ic2026_Step`).
    FirstSeasonCup,
}

impl SlotCupKind {
    /// The day's steps, in upstream's order.
    pub const DAY: &[Self] = &[Self::LevelCup, Self::SuperCups, Self::FirstSeasonCup];
}

/// A contest a cup built into one of the career's slots (upstream's
/// `Career_SetCurrentCompetitionSlot`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotBuild {
    /// The career club's tie, into the play-offs' slot.
    PlayOffs(SlotCup),
    /// The rest of the level cup, into the league cup's slot.
    LeagueCup(SlotCup),
}

/// The records a loaded career's slots get back, each the last restored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotRestore {
    /// The league cup's slot's.
    pub league_cup: Option<SlotCup>,
    /// The play-offs' slot's.
    pub play_offs: Option<SlotCup>,
}

/// A world's cups of the play-offs' slot, each none in a world without it.
#[derive(Debug, Clone, Copy, Default)]
pub struct SlotCups<'a> {
    /// The level cup.
    pub level_cup: Option<LevelCup<'a>>,
    /// The Super Cups.
    pub super_cups: Option<SuperCups<'a>>,
    /// The first season's cup.
    pub first_season_cup: Option<FirstSeasonCup<'a>>,
}

impl SlotHolders {
    /// `build` set into its slot: the slot's holder the level cup.
    fn level_cup_built(&mut self, build: LevelCupBuild) -> SlotBuild {
        match build {
            LevelCupBuild::Tie(cup) => {
                self.play_offs = PlayOffsHolder::LevelCup;
                SlotBuild::PlayOffs(cup)
            }
            LevelCupBuild::RoundOf64(cup) => {
                self.league_cup = LeagueCupHolder::LevelCup;
                SlotBuild::LeagueCup(cup)
            }
        }
    }
}

impl SlotCups<'_> {
    /// The level cup's facts: its slot free with no world play-off, the league cup's slot taken
    /// by anything.
    fn level_cup_career(
        state: &SlotCupsState,
        holders: SlotHolders,
        career: &SlotCupsCareer,
    ) -> LevelCupCareer {
        LevelCupCareer {
            club: career.club.swap_bytes(),
            play_offs_slot_free: !career.world_playoff
                && state.free_for(holders.play_offs, PlayOffsHolder::LevelCup),
            league_cup_slot_taken: holders.league_cup != LeagueCupHolder::Empty,
        }
    }

    /// The Super Cups' facts: the slot free with no world play-off.
    fn super_cup_career(
        state: &SlotCupsState,
        holders: SlotHolders,
        career: &SlotCupsCareer,
    ) -> SuperCupCareer {
        let [country, _] = career.club.to_be_bytes();
        SuperCupCareer {
            plays: career.plays,
            seasons: career.seasons,
            club: career.club,
            country,
            slot_free: !career.world_playoff
                && state.free_for(holders.play_offs, PlayOffsHolder::SuperCup),
        }
    }

    /// The first season's cup's facts: it plays in a club's career's first season (upstream's
    /// `on`, its world's check the cup's data); the slot free whatever the world play-off,
    /// faithful to the original.
    fn first_season_career(
        state: &SlotCupsState,
        holders: SlotHolders,
        career: &SlotCupsCareer,
    ) -> FirstSeasonCareer {
        FirstSeasonCareer {
            plays: career.plays && career.seasons == 0,
            club: career.club,
            slot_free: state.free_for(holders.play_offs, PlayOffsHolder::FirstSeasonCup),
        }
    }

    /// The calendar has played the entry of key `key` (`Career_AdvanceToNextTeamSelectionKeyCacheEntry`):
    /// the level cup's step, the Super Cups', the first season's cup's (drawn by `rng`, its
    /// lines into `lines`), in turn ([`Self::step`]); each sees the slot as those before left it.
    /// The contests built, in turn, their slots' holders set.
    ///
    /// # Errors
    ///
    /// The level cup's [`LevelCupError`], the cups after it not stepped.
    pub fn day(
        &self,
        (state, holders): (&mut SlotCupsState, &mut SlotHolders),
        (career, season): (&SlotCupsCareer, &SlotCupsSeason<'_>),
        key: u8,
        (rng, lines): (&mut Rng, &mut Vec<ResultLine>),
    ) -> Result<Vec<SlotBuild>, LevelCupError> {
        let mut builds = Vec::new();
        for &cup in SlotCupKind::DAY {
            builds.extend(self.step(
                cup,
                (&mut *state, &mut *holders),
                (career, season),
                key,
                (&mut *rng, &mut *lines),
            )?);
        }
        Ok(builds)
    }

    /// Cup `cup`'s step of the day of key `key` (`CupD_Step`, `SuperCup_Step`, `Ic2026_Step`):
    /// none for a cup the world does not play. The contests built, their slots' holders set;
    /// the first season's cup's draws `rng`'s, its lines into `lines`.
    ///
    /// # Errors
    ///
    /// The level cup's [`LevelCupError`].
    pub fn step(
        &self,
        cup: SlotCupKind,
        (state, holders): (&mut SlotCupsState, &mut SlotHolders),
        (career, season): (&SlotCupsCareer, &SlotCupsSeason<'_>),
        key: u8,
        (rng, lines): (&mut Rng, &mut Vec<ResultLine>),
    ) -> Result<Vec<SlotBuild>, LevelCupError> {
        let week = u16::from(key);
        let mut builds = Vec::new();
        match cup {
            SlotCupKind::LevelCup => {
                if let Some(level_cup) = &self.level_cup {
                    let facts = Self::level_cup_career(state, *holders, career);
                    let built = level_cup.step(
                        &mut state.level_cup,
                        (season.session, season.offsets),
                        &facts,
                        week,
                    )?;
                    builds.extend(built.map(|build| holders.level_cup_built(build)));
                }
            }
            SlotCupKind::SuperCups => {
                if let Some(super_cups) = &self.super_cups {
                    let facts = Self::super_cup_career(state, *holders, career);
                    if let Some(cup) =
                        super_cups.step(&mut state.super_cup, (&facts, season.winners), week)
                    {
                        holders.play_offs = PlayOffsHolder::SuperCup;
                        builds.push(SlotBuild::PlayOffs(cup));
                    }
                }
            }
            SlotCupKind::FirstSeasonCup => {
                if let Some(first_season_cup) = &self.first_season_cup {
                    let facts = Self::first_season_career(state, *holders, career);
                    if let Some(cup) = first_season_cup.step(
                        &mut state.first_season_cup,
                        &facts,
                        week,
                        (rng, lines),
                    ) {
                        holders.play_offs = PlayOffsHolder::FirstSeasonCup;
                        builds.push(SlotBuild::PlayOffs(cup));
                    }
                }
            }
        }
        Ok(builds)
    }

    /// The season's calendar made, its first entry's key `first_key` (none: an empty calendar):
    /// the level cup's rounds before it (`CupD_SeasonStart`), then a Super Cup built early
    /// (`SuperCup_SeasonStart`). The contests built, in turn, their slots' holders set.
    ///
    /// # Errors
    ///
    /// The level cup's [`LevelCupError`], the Super Cups not stepped.
    pub fn season_start(
        &self,
        (state, holders): (&mut SlotCupsState, &mut SlotHolders),
        (career, season): (&SlotCupsCareer, &SlotCupsSeason<'_>),
        first_key: Option<u8>,
    ) -> Result<Vec<SlotBuild>, LevelCupError> {
        let mut builds = Vec::new();
        if let (Some(level_cup), Some(key)) = (&self.level_cup, first_key) {
            let facts = Self::level_cup_career(state, *holders, career);
            let built = level_cup.season_start(
                &mut state.level_cup,
                (season.session, season.offsets),
                &facts,
                key,
            )?;
            builds.extend(built.map(|build| holders.level_cup_built(build)));
        }
        if let Some(super_cups) = &self.super_cups {
            let facts = Self::super_cup_career(state, *holders, career);
            if let Some(cup) =
                super_cups.season_start(&mut state.super_cup, (&facts, season.winners), first_key)
            {
                holders.play_offs = PlayOffsHolder::SuperCup;
                builds.push(SlotBuild::PlayOffs(cup));
            }
        }
        Ok(builds)
    }

    /// A loaded career's slots (`holders` as the load left them: a play-off in the play-offs'
    /// slot, or nothing) given back their cups' records: the level cup's (its rest in the league
    /// cup's slot; its tie under way, or decided this season with the slot empty and its game in
    /// the season's list, `tie_in_calendar`), then a Super Cup's, then the first season's cup's,
    /// each later one taking the slot. The world's seasons ended `seasons`.
    pub fn restore(
        &self,
        state: &SlotCupsState,
        holders: &mut SlotHolders,
        (seasons, tie_in_calendar): (u8, bool),
    ) -> SlotRestore {
        let mut restored = SlotRestore::default();
        let mut decided_week = None;
        if let Some(level_cup) = &self.level_cup {
            let found = level_cup.restore_slots(
                &state.level_cup,
                holders.play_offs != PlayOffsHolder::Empty,
                tie_in_calendar,
            );
            if let Some(cup) = found.league_cup {
                holders.league_cup = LeagueCupHolder::LevelCup;
                restored.league_cup = Some(cup);
            }
            if let Some(cup) = found.play_offs {
                holders.play_offs = PlayOffsHolder::LevelCup;
                restored.play_offs = Some(cup);
            }
            decided_week = level_cup.decided_week(&state.level_cup);
        }
        if let Some(super_cups) = &self.super_cups {
            let slot = match holders.play_offs {
                PlayOffsHolder::Empty => LoadedSlot::Empty,
                PlayOffsHolder::LevelCup
                    if state.slot_tie(PlayOffsHolder::LevelCup) == Some(SlotTie::Decided) =>
                {
                    LoadedSlot::LevelCupDecided(decided_week)
                }
                PlayOffsHolder::LevelCup
                | PlayOffsHolder::SuperCup
                | PlayOffsHolder::FirstSeasonCup
                | PlayOffsHolder::Other => LoadedSlot::Taken,
            };
            if let Some(cup) = super_cups.restore_slot(&state.super_cup, seasons, slot) {
                holders.play_offs = PlayOffsHolder::SuperCup;
                restored.play_offs = Some(cup);
            }
        }
        if let Some(first_season_cup) = &self.first_season_cup
            && let Some(cup) = first_season_cup.restore_slot(&state.first_season_cup)
        {
            holders.play_offs = PlayOffsHolder::FirstSeasonCup;
            restored.play_offs = Some(cup);
        }
        restored
    }

    /// A round's name's index for contest `comp_id`'s round `round`, the first cup's of its
    /// contest (the level cup's, a Super Cup's, the first season's cup's:
    /// `WorldCups_RoundStringIndex`'s); none for another contest.
    #[must_use]
    pub fn round_name_index(&self, state: &SlotCupsState, comp_id: u8, round: u16) -> Option<u8> {
        self.level_cup
            .and_then(|level_cup| level_cup.round_name_index(&state.level_cup, comp_id, round))
            .or_else(|| {
                self.super_cups
                    .and_then(|super_cups| super_cups.round_name_index(&state.super_cup, comp_id))
            })
            .or_else(|| {
                self.first_season_cup.and_then(|first_season_cup| {
                    first_season_cup.round_name_index(&state.first_season_cup, comp_id)
                })
            })
    }

    /// A tie decided in the contest under way `comp_id` (`team1` against `team2`, `{file,
    /// ordinal}` words, the second winning or not), told to each cup in turn; the first
    /// season's cup's lines into `lines`.
    pub fn tie_decided(
        &self,
        state: &mut SlotCupsState,
        (career, comp_id): (&SlotCupsCareer, u8),
        tie: (u16, u16, bool),
        lines: &mut Vec<ResultLine>,
    ) {
        if let Some(level_cup) = &self.level_cup {
            level_cup.tie_decided(&mut state.level_cup, comp_id, tie);
        }
        if let Some(super_cups) = &self.super_cups {
            let facts = (career.seasons, career.club, comp_id);
            super_cups.tie_decided(&mut state.super_cup, facts, tie);
        }
        if let Some(first_season_cup) = &self.first_season_cup {
            first_season_cup.tie_decided(
                &mut state.first_season_cup,
                comp_id,
                tie,
                career.club,
                lines,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::SuperCups as SuperCupsData;

    use super::*;
    use crate::competition::first_season_cup::tests::{
        COMP_ID as FIRST_SEASON_COMP_ID, club as first_season_club, data as first_season_data,
    };
    use crate::competition::level_cup::tests::{cup, data, numbering};
    use crate::competition::super_cup::{NationalRound, TieKind, test_cups};
    use crate::competition::team_pool::TeamPools;

    /// The Italian clubs' file (the level cup's country, a Super Cup's league).
    const ITALY: u8 = 20;

    /// The level cup's tie's competition id in its tests.
    const LEVEL_CUP_TIE: u8 = 201;

    /// The level cup's first round's week, its second's (the tests' cup).
    const LEVEL_CUP_WEEKS: [u8; 2] = [10, 30];

    /// The Italian Super Cup's week (the tests' cups).
    const ITALIAN_WEEK: u8 = 93;

    /// A club's career in the world's first season, club `club`, no world play-off.
    fn career(club: u16) -> SlotCupsCareer {
        SlotCupsCareer {
            club,
            plays: true,
            seasons: 0,
            world_playoff: false,
        }
    }

    /// An Italian club's team word.
    fn italian(ordinal: u8) -> u16 {
        u16::from_be_bytes([ITALY, ordinal])
    }

    /// A step of `cups` at key `key`, `state` and `holders` as they are.
    fn day(
        cups: &SlotCups<'_>,
        (state, holders): (&mut SlotCupsState, &mut SlotHolders),
        career: &SlotCupsCareer,
        key: u8,
    ) -> Vec<SlotBuild> {
        let (session, winners) = (LevelCupSession::default(), Winners::default());
        let offsets = vec![0; 2000];
        let season = SlotCupsSeason {
            session: &session,
            offsets: &offsets,
            winners: &winners,
        };
        let (mut rng, mut lines) = (Rng::default(), Vec::new());
        cups.day(
            (state, holders),
            (career, &season),
            key,
            (&mut rng, &mut lines),
        )
        .expect("the level cup steps")
    }

    #[test]
    fn the_slot_is_free_but_for_a_live_tie_or_another_contest() {
        let mut state = SlotCupsState::default();
        let level = PlayOffsHolder::LevelCup;
        let free = |state: &SlotCupsState, holder| {
            [
                PlayOffsHolder::LevelCup,
                PlayOffsHolder::SuperCup,
                PlayOffsHolder::FirstSeasonCup,
            ]
            .map(|cup| state.free_for(holder, cup))
        };
        assert_eq!(free(&state, PlayOffsHolder::Empty), [true; 3]);
        assert_eq!(free(&state, PlayOffsHolder::Other), [false; 3]);
        assert_eq!(state.slot_tie(level), Some(SlotTie::Decided));
        assert_eq!(free(&state, level), [true; 3], "a decided tie gives way");
        state.level_cup.built = true;
        assert_eq!(state.slot_tie(level), Some(SlotTie::Live));
        assert_eq!(free(&state, level), [true, false, false]);
        state.super_cup.built = Some(TieKind::National);
        assert_eq!(free(&state, PlayOffsHolder::SuperCup), [false, true, false]);
        state.first_season_cup.built = true;
        let first = PlayOffsHolder::FirstSeasonCup;
        assert_eq!(free(&state, first), [false, false, true]);
        assert_eq!(state.slot_tie(PlayOffsHolder::Other), None);
    }

    #[test]
    fn a_world_play_off_keeps_the_slot_but_from_the_first_season_s_cup() {
        let state = SlotCupsState::default();
        let holders = SlotHolders::default();
        let mut facts = career(italian(1));
        facts.world_playoff = true;
        assert!(!SlotCups::level_cup_career(&state, holders, &facts).play_offs_slot_free);
        assert!(!SlotCups::super_cup_career(&state, holders, &facts).slot_free);
        assert!(SlotCups::first_season_career(&state, holders, &facts).slot_free);
        facts.seasons = 1;
        assert!(!SlotCups::first_season_career(&state, holders, &facts).plays);
        let taken = SlotHolders {
            league_cup: LeagueCupHolder::Other,
            ..holders
        };
        assert!(SlotCups::level_cup_career(&state, taken, &facts).league_cup_slot_taken);
        let own = SlotHolders {
            league_cup: LeagueCupHolder::LevelCup,
            ..holders
        };
        assert!(SlotCups::level_cup_career(&state, own, &facts).league_cup_slot_taken);
        assert_eq!(
            SlotCups::level_cup_career(&state, holders, &facts).club,
            u16::from_le_bytes([ITALY, 1]),
            "the level cup's words are file low"
        );
    }

    #[test]
    fn the_level_cup_builds_first_and_keeps_the_slot_while_live() {
        let (level, numbering, pools) = (data(), numbering(), TeamPools::new());
        let super_cups = test_cups();
        let cups = SlotCups {
            level_cup: Some(cup(&level, &numbering, &pools)),
            super_cups: Some(SuperCups { data: &super_cups }),
            first_season_cup: None,
        };
        let (mut state, mut holders) = (SlotCupsState::default(), SlotHolders::default());
        let facts = career(italian(1));
        let key = LEVEL_CUP_WEEKS[0] - 1;
        let builds = day(&cups, (&mut state, &mut holders), &facts, key);
        let ours = cups
            .level_cup
            .map(|level_cup| level_cup.tie_record(&state.level_cup));
        assert_eq!(
            builds,
            ours.into_iter()
                .map(SlotBuild::PlayOffs)
                .collect::<Vec<_>>()
        );
        assert_eq!(holders.play_offs, PlayOffsHolder::LevelCup);
        assert!(state.level_cup.built);
        // Its tie decided, it gives way; the Super Cup's tie is not its career club's.
        let [home, away] = state.level_cup.teams;
        let tie = (home, away, false);
        let mut lines = Vec::new();
        cups.tie_decided(&mut state, (&facts, LEVEL_CUP_TIE), tie, &mut lines);
        assert!(!state.level_cup.built);
        assert_eq!(state.slot_tie(holders.play_offs), Some(SlotTie::Decided));
    }

    #[test]
    fn a_super_cup_takes_a_decided_tie_s_slot_not_a_live_one() {
        let super_cups = test_cups();
        let first = first_season_data();
        let cups = SlotCups {
            level_cup: None,
            super_cups: Some(SuperCups { data: &super_cups }),
            first_season_cup: Some(FirstSeasonCup { data: &first }),
        };
        let facts = career(italian(0));
        let live = SlotCupsState {
            level_cup: LevelCupState {
                built: true,
                ..LevelCupState::default()
            },
            ..SlotCupsState::default()
        };
        let mut holders = SlotHolders {
            play_offs: PlayOffsHolder::LevelCup,
            ..SlotHolders::default()
        };
        let mut state = live.clone();
        let builds = day(&cups, (&mut state, &mut holders), &facts, ITALIAN_WEEK - 1);
        assert!(builds.is_empty());
        assert_eq!(state.super_cup.season, 0, "the cup waits for the slot");
        let mut state = SlotCupsState::default();
        let builds = day(&cups, (&mut state, &mut holders), &facts, ITALIAN_WEEK - 1);
        assert_eq!(holders.play_offs, PlayOffsHolder::SuperCup);
        assert_eq!(state.super_cup.built, Some(TieKind::National));
        let [SlotBuild::PlayOffs(built)] = builds.as_slice() else {
            panic!("one tie built: {builds:?}");
        };
        assert_eq!(built.teams, [italian(0), italian(8)]);
    }

    #[test]
    fn the_first_season_s_cup_builds_last_when_the_slot_is_free() {
        let super_cups = test_cups();
        let first = first_season_data();
        let cups = SlotCups {
            level_cup: None,
            super_cups: Some(SuperCups { data: &super_cups }),
            first_season_cup: Some(FirstSeasonCup { data: &first }),
        };
        let club = first_season_club(1);
        let mut facts = career(u16::from_be_bytes([club.file, club.ordinal]));
        let (mut state, mut holders) = (
            SlotCupsState::default(),
            SlotHolders {
                play_offs: PlayOffsHolder::Other,
                ..SlotHolders::default()
            },
        );
        let week = first.rounds[0].week;
        assert!(day(&cups, (&mut state, &mut holders), &facts, week - 1).is_empty());
        assert!(!state.first_season_cup.built, "a play-off holds the slot");
        facts.world_playoff = true;
        holders.play_offs = PlayOffsHolder::Empty;
        let builds = day(&cups, (&mut state, &mut holders), &facts, week - 1);
        assert_eq!(builds.len(), 1, "a world play-off does not keep it");
        assert_eq!(holders.play_offs, PlayOffsHolder::FirstSeasonCup);
        let mut lines = Vec::new();
        let [home, away] = state.first_season_cup.teams;
        cups.tie_decided(
            &mut state,
            (&facts, FIRST_SEASON_COMP_ID),
            (home, away, false),
            &mut lines,
        );
        assert!(!state.first_season_cup.built);
    }

    /// The tests' Super Cups' state of the Italian one decided this season, at its week.
    fn italian_decided(super_cups: &SuperCupsData) -> SuperCupState {
        SuperCupState {
            season: 1,
            entry: 0,
            round: NationalRound::Done,
            last: Some(TieKind::National),
            teams: [italian(0), italian(8)],
            week: super_cups.cups[0].week,
            ..SuperCupState::default()
        }
    }

    #[test]
    fn a_load_restores_the_level_cup_then_a_later_super_cup_then_the_first_season_s() {
        let (level, numbering, pools) = (data(), numbering(), TeamPools::new());
        let super_cups = test_cups();
        let first = first_season_data();
        let cups = SlotCups {
            level_cup: Some(cup(&level, &numbering, &pools)),
            super_cups: Some(SuperCups { data: &super_cups }),
            first_season_cup: Some(FirstSeasonCup { data: &first }),
        };
        let level_decided = LevelCupState {
            season: 1,
            teams: [italian(1), italian(2)],
            weeks: [LEVEL_CUP_WEEKS[1], 0],
            legs: 1,
            ..LevelCupState::default()
        };
        let mut state = SlotCupsState {
            level_cup: level_decided,
            ..SlotCupsState::default()
        };
        let mut holders = SlotHolders::default();
        let restored = cups.restore(&state, &mut holders, (0, true));
        assert_eq!(holders.play_offs, PlayOffsHolder::LevelCup);
        let level_cup = cups.level_cup.expect("the level cup");
        assert_eq!(
            restored.play_offs,
            Some(level_cup.tie_record(&state.level_cup))
        );
        // A Super Cup decided after it takes the slot back.
        state.super_cup = italian_decided(&super_cups);
        let mut holders = SlotHolders::default();
        let restored = cups.restore(&state, &mut holders, (0, true));
        assert_eq!(holders.play_offs, PlayOffsHolder::SuperCup);
        let italian_names = super_cups.cups[0].names.clone();
        assert_eq!(restored.play_offs.map(|cup| cup.names), Some(italian_names));
        // Decided before it, not.
        state.super_cup.week = LEVEL_CUP_WEEKS[1];
        let mut holders = SlotHolders::default();
        cups.restore(&state, &mut holders, (0, true));
        assert_eq!(holders.play_offs, PlayOffsHolder::LevelCup);
        // A play-off's slot keeps it; the first season's cup's tie under way takes any.
        let mut holders = SlotHolders {
            play_offs: PlayOffsHolder::Other,
            ..SlotHolders::default()
        };
        assert_eq!(
            cups.restore(&state, &mut holders, (0, true)).play_offs,
            None
        );
        // So does any other holder of the slot.
        let level_only = SlotCups {
            level_cup: cups.level_cup,
            super_cups: None,
            first_season_cup: None,
        };
        let mut held = SlotHolders {
            play_offs: PlayOffsHolder::FirstSeasonCup,
            ..SlotHolders::default()
        };
        assert_eq!(
            level_only.restore(&state, &mut held, (0, true)).play_offs,
            None
        );
        state.first_season_cup.built = true;
        let restored = cups.restore(&state, &mut holders, (0, true));
        assert_eq!(holders.play_offs, PlayOffsHolder::FirstSeasonCup);
        assert!(restored.play_offs.is_some());
    }

    #[test]
    fn a_round_s_name_is_its_contest_s_cup_s() {
        let (level, numbering, pools) = (data(), numbering(), TeamPools::new());
        let super_cups = test_cups();
        let first = first_season_data();
        let cups = SlotCups {
            level_cup: Some(cup(&level, &numbering, &pools)),
            super_cups: Some(SuperCups { data: &super_cups }),
            first_season_cup: Some(FirstSeasonCup { data: &first }),
        };
        let state = SlotCupsState::default();
        let level_cup = cups.level_cup.expect("the level cup");
        let names = [LEVEL_CUP_TIE, super_cups.comp_id, FIRST_SEASON_COMP_ID]
            .map(|comp_id| cups.round_name_index(&state, comp_id, 0));
        assert_eq!(
            names,
            [
                level_cup.round_name_index(&state.level_cup, LEVEL_CUP_TIE, 0),
                SuperCups { data: &super_cups }
                    .round_name_index(&state.super_cup, super_cups.comp_id),
                FirstSeasonCup { data: &first }
                    .round_name_index(&state.first_season_cup, FIRST_SEASON_COMP_ID),
            ]
        );
        assert!(names.iter().all(Option::is_some));
        assert_eq!(cups.round_name_index(&state, 1, 0), None);
        assert_eq!(
            SlotCups::default().round_name_index(&state, LEVEL_CUP_TIE, 0),
            None
        );
    }

    #[test]
    fn a_season_start_builds_an_early_super_cup() {
        let super_cups = test_cups();
        let cups = SlotCups {
            super_cups: Some(SuperCups { data: &super_cups }),
            ..SlotCups::default()
        };
        let spanish = u16::from_be_bytes([35, 0]);
        let (session, winners) = (LevelCupSession::default(), Winners::default());
        let season = SlotCupsSeason {
            session: &session,
            offsets: &[],
            winners: &winners,
        };
        let (mut state, mut holders) = (SlotCupsState::default(), SlotHolders::default());
        let facts = career(spanish);
        let builds = cups
            .season_start((&mut state, &mut holders), (&facts, &season), Some(1))
            .expect("no level cup");
        assert_eq!(builds.len(), 1, "Spain's final four is early");
        assert_eq!(holders.play_offs, PlayOffsHolder::SuperCup);
        let mut none = SlotCupsState::default();
        let built = cups
            .season_start((&mut none, &mut holders), (&facts, &season), None)
            .expect("no level cup");
        assert!(built.is_empty(), "an empty calendar starts nothing");
    }
}
