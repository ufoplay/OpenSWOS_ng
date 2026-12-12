//! The B team's call-ups (docs/PLAN.md M8 #6d3; upstream src/bteam.c, ported from the SWOS 96/97
//! Mod 4.1's tools/bteam.py (4.0.6), Copyright (c) 2026 Davide Lorigliola, MIT licence:
//! "Permission is hereby granted, free of charge, to any person obtaining a copy of this software
//! and associated documentation files (the "Software"), to deal in the Software without
//! restriction, including without limitation the rights to use, copy, modify, merge, publish,
//! distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
//! Software is furnished to do so, subject to the following conditions: The above copyright
//! notice and this permission notice shall be included in all copies or substantial portions of
//! the Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND.").
//!
//! A career club with a B team (the world's `competitions/bteams.json`: its second team or its
//! under-23 side) calls the B team's players up into its squad:
//! - for the next match only ([`CallUpKind::NextMatch`]): back at the calendar's next day, paid
//!   nothing. Under 23 by year of birth, and goalkeepers where the country lets a keeper of any
//!   age play; an older player only up to the country's over-age cap; at most 4 a match. A
//!   player of no known year counts as under 23.
//! - for the season ([`CallUpKind::Season`]): in the country's transfer windows only, at most 3 a
//!   window; the game's wage; the B team gets the game's generated player in his place. Back at
//!   the season's end, or at a job elsewhere, as he is then (his form, his value).
//!
//! A called-up player is on loan; the squad holds 30 at most. The call-ups are the career's
//! ([`BTeamCalls`]), saved with it; a player called up is found in the squad by his name, as the
//! club's records do not move but what a record holds may.
//!
//! Upstream's squad screen's button and call-up page (`BTeam_SquadMenuInit`, `BTeamSquadButton`,
//! `BTeam_PickPlayer`, `BTeam_Browsing`, `BTeam_BrowseTeam`; `BTeam_CodeText`'s texts are the
//! refusals' [`Display`](std::fmt::Display)) are the view's; `BTeam_SelfTest` and
//! `BTeam_TestShowCalled` tests' hooks, `BTeam_TestRequests` the golden careers' (M8 #6m).

use openswos_rng::Rng;
use openswos_team_resource::layout::player_at;
use openswos_team_resource::{PLAYER_NAME_LEN, POSITION_MASK, PlayerFlags, PlayerValues};
use openswos_world_package_resource::bteams::MAX_TEAMS;
use openswos_world_package_resource::{BTeams, CallUpRules};
use thiserror::Error;

use super::{FIRST_EXTRA, SQUAD_MOST, TeamExtras, WorldSquads, name_of};
use crate::career_start::FIRST_YEAR;
use crate::match_stats::Game;
use crate::params::CareerParams;
use crate::pool::{PoolError, write_team_player};
use crate::roster::removal::remove_from_roster;
use crate::roster::{
    Roster, RosterError, WorldSquad, checked, free_squad_number, insert_place, record_of,
};
use crate::squads::{BTeamCall, BTeamCalls, CALL_KIND, CALL_UPS_MAX, Name, SquadsState, same_name};
use crate::state::{CareerState, CareerStateError, HeldTeam};
use crate::team_file::{
    PlayerRef, TeamFileError, TeamFiles, TeamReader, player_of, player_record, player_record_mut,
};
use crate::transfer::{TransferError, remove_from_team, set_bench_numbers};
use crate::trialist::{TrialistError, convert_other_to_trialist};
use crate::wages::{WageError, update_wage};
use openswos_sim::{CAREER_LINE_UP, PLAYER_LEN, PLAYERS};
use openswos_world::{TeamNumbering, World};

/// A call-up's kind (`kind & 3`): for the next match.
const NEXT_MATCH: u8 = 1;

/// See [`NEXT_MATCH`]: for the season.
const SEASON: u8 = 2;

/// The call-ups of one match at most (`BTEAM_MAX_MATCH`).
const MATCH_CALL_UPS: usize = 4;

/// The season's call-ups of one window at most (`BTEAM_MAX_WINDOW`).
const WINDOW_CALL_UPS: usize = 3;

/// The shift of a call-up's kind's bit of an over-age player (`kind` bit 3).
const OVER_AGE_SHIFT: u8 = 3;

/// The shift of a season call-up's window in its kind (`kind` bits 4..: the window, from 1).
const WINDOW_SHIFT: u8 = 4;

/// The bits of a call-up's kind a window's count compares (`kind & 0x33`: the kind and the
/// window's two low bits).
const WINDOW_KIND_MASK: u8 = 0x33;

/// No week of the calendar: no key left (`week_now`'s `0xFF`).
const NO_WEEK: u8 = 0xFF;

/// A key cache entry's byte of its week (`sortKey`).
const SORT_KEY: usize = 1;

/// The bytes of a player's name a call-up copies (`memcpy(c->name, tmp.playerName, 22)`): as
/// they are, past the name's 0 too; the last 0.
const NAME_COPIED: usize = 22;

/// The century the game's season byte counts its years from (`World_SeasonYear`: 1900 + the
/// byte).
const CENTURY: u16 = 1900;

/// A century's years: a season byte below the game's first season's reads the next century's.
const CENTURY_YEARS: u16 = 100;

/// A call-up's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallUpKind {
    /// For the next match only (`kind` 1).
    NextMatch,
    /// For the season (`kind` 2).
    Season,
}

impl CallUpKind {
    /// Its bits of a call-up's kind.
    fn bits(self) -> u8 {
        match self {
            Self::NextMatch => NEXT_MATCH,
            Self::Season => SEASON,
        }
    }
}

/// Why a player is not called up (`BTeam_Can`'s codes), with the texts the game shows
/// (`BTeam_CodeText`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CallUpRefused {
    /// Four called up for the next match already (`BTEAM_MAX4_MATCH`).
    #[error("AT MOST 4 A MATCH")]
    MatchFull,
    /// An over-age player past the country's cap (`BTEAM_OVER_AGE`).
    #[error("TOO MANY OVER-AGE PLAYERS")]
    OverAge,
    /// For the season out of the country's windows (`BTEAM_WINDOW_CLOSED`).
    #[error("TRANSFER WINDOW CLOSED")]
    WindowClosed,
    /// The squad of 30 full (`BTEAM_SQUAD_FULL`).
    #[error("SQUAD FULL (30)")]
    SquadFull,
    /// Three called up for the season in the window already (`BTEAM_MAX3_WINDOW`).
    #[error("AT MOST 3 A WINDOW")]
    WindowFull,
    /// The player called up already (`BTEAM_ALREADY`).
    #[error("ALREADY CALLED UP")]
    Already,
    /// No B team: none for the club, a national team's career or a season's game
    /// (`BTEAM_NO_BTEAM`).
    #[error("NO B TEAM")]
    NoBTeam,
    /// No such player in the B team, or gone (`BTEAM_NO_PLAYER`).
    #[error("NOT A VALID PLAYER")]
    NoPlayer,
    /// The call-ups' list full (`BTEAM_LIST_FULL`).
    #[error("TOO MANY CALLED UP")]
    ListFull,
}

/// Why the B team's call-ups cannot be played as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum BTeamError {
    /// The calendar's key past its cache (upstream reads past it).
    #[error("the calendar's key's week at {0} past its cache")]
    Key(usize),
    /// A player's record past the club's.
    #[error("record {0} past the club's")]
    Record(usize),
    /// A team read.
    #[error(transparent)]
    TeamFile(#[from] TeamFileError),
    /// The club's squad.
    #[error(transparent)]
    Roster(#[from] RosterError),
    /// The markets' lists.
    #[error(transparent)]
    Transfer(#[from] TransferError),
    /// The B team's trialist made.
    #[error(transparent)]
    Trialist(#[from] TrialistError),
    /// A wage reckoned.
    #[error(transparent)]
    Wage(#[from] WageError),
    /// The career pool.
    #[error(transparent)]
    Pool(#[from] PoolError),
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
}

/// What the B team's call-ups read of a world (upstream `B`, `World_FirstYear`): its B teams and
/// their countries' rules (`competitions/bteams.json`, none for none), its first season's year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BTeamWorld<'a> {
    /// Its B teams, none for none.
    pub b_teams: Option<&'a BTeams>,
    /// The year its first season starts.
    pub first_year: u16,
}

impl<'a> BTeamWorld<'a> {
    /// `world`'s.
    #[must_use]
    pub fn of(world: &'a World) -> Self {
        Self {
            b_teams: world.b_teams(),
            first_year: world.first_year(),
        }
    }

    /// Club `parent`'s B team and its country's rules (`row_of`): the first of the B teams the
    /// game reads (those whose rules it reads, the first [`MAX_TEAMS`] of them) with that parent.
    fn row_of(&self, parent: u16) -> Option<(u16, &'a CallUpRules)> {
        let b_teams = self.b_teams?;
        b_teams
            .teams
            .iter()
            .filter_map(|team| b_teams.rules_of(team).map(|rules| (team, rules)))
            .take(MAX_TEAMS)
            .find(|(team, _)| u16::from_be_bytes(team.parent.to_bytes()) == parent)
            .map(|(team, rules)| (u16::from_be_bytes(team.b.to_bytes()), rules))
    }

    /// Club `parent`'s B team (`BTeam_Of`), none without one.
    #[must_use]
    pub(crate) fn b_team_of(&self, parent: u16) -> Option<u16> {
        self.row_of(parent).map(|(team, _)| team)
    }

    /// Whether the squad screen offers the career club's B team (`BTeam_Shown`): a club's
    /// career's game, the club with one.
    #[must_use]
    pub fn shown(&self, state: &CareerState, game: Game) -> bool {
        game == Game::Career
            && state.scalars.is_national_selector == 0
            && self.b_team_of(state.scalars.sel_team_number).is_some()
    }

    /// The year of the season of the game's season byte `season_playing` (`World_SeasonYear`):
    /// the world's first year for the game's first season's byte, on from it (a byte below it
    /// the next century's), in a word that wraps as upstream's.
    fn season_year(&self, season_playing: u8) -> u16 {
        let first = CENTURY + u16::from(FIRST_YEAR);
        let year = CENTURY + u16::from(season_playing);
        let year = if year < first {
            year + CENTURY_YEARS
        } else {
            year
        };
        year.wrapping_add(self.first_year).wrapping_sub(first)
    }
}

/// What a call-up allowed found (`BTeam_Can`'s `s_over`, `s_window`): the B team, its player,
/// whether he is over age, the season's window (from 1; 0 for the next match).
struct Allowed {
    /// The B team.
    team: u16,
    /// Its player's record.
    player: [u8; PLAYER_LEN],
    /// Whether he is over age.
    over: bool,
    /// The window.
    window: u8,
}

/// What the call-ups' returns take: the career's params, the world's numbering.
pub type ReturnContext<'a> = (&'a CareerParams, &'a TeamNumbering);

impl<X: TeamExtras> WorldSquads<'_, X> {
    /// A new career, or a save without the call-ups (`BTeam_Reset`): nobody called up.
    pub(crate) fn reset_call_ups(&mut self, squads: &mut SquadsState) {
        squads.b_team = BTeamCalls::default();
        self.changed();
    }

    /// Team `team`'s player `index`'s year of birth (`BTeam_Born`): its team file's, 0 when
    /// unknown or past its 30.
    #[must_use]
    pub fn born(&self, team: u16, index: u16) -> u16 {
        if index >= SQUAD_MOST {
            return 0;
        }
        let [number, ordinal] = team.to_be_bytes();
        self.extras
            .born(number, ordinal)
            .get(usize::from(index))
            .copied()
            .unwrap_or(0)
    }

    /// The career club's B team's player `index` (0..15 its record's, 16.. its players past
    /// them) called up for `kind` (`BTeam_Add`), refused as the game refuses him
    /// ([`CallUpRefused`]; the teams read for it kept). Else his record, marked on loan and his
    /// goals cleared, into the club's first record its line-up does not field (always the club's
    /// own record), kept for the training match, placed after the starters and the primary
    /// slot's bench (at most last); the call-up listed (his name's first 22 bytes as they are);
    /// the bench's numbers given, one more player, a free squad number, his wage (none for the
    /// next match); the B team's player off the markets, and, for the season, one of its 16 made
    /// the game's trialist in his place. The club's values to be reckoned again. The B team's
    /// players are read where upstream's `GetPlayer` reaches them, by `reader`. The club's
    /// record.
    ///
    /// # Errors
    ///
    /// A [`BTeamError`]; the state is left (the generator moved).
    pub fn call_up<F: TeamFiles>(
        &mut self,
        state: &mut CareerState,
        (reader, params, world): (&TeamReader<'_, F>, &CareerParams, &BTeamWorld<'_>),
        (kind, index): (CallUpKind, u16),
        rng: &mut Rng,
    ) -> Result<Result<usize, CallUpRefused>, BTeamError> {
        let mut next = state.clone();
        let allowed = match self.can(&mut next, (reader, world), (kind, index))? {
            Ok(allowed) => allowed,
            Err(refused) => {
                *state = next;
                return Ok(Err(refused));
            }
        };
        let Allowed {
            team,
            mut player,
            over,
            window,
        } = allowed;
        let players = checked(&next)?;
        let count = next.scalars.career_num_players;
        let fielded = &next.scalars.current_match_players[..players];
        let free = (0..=u8::MAX)
            .find(|record| !fielded.contains(record))
            .expect("a byte the line-up does not hold");
        let slot = record_of(free)?;
        *next
            .scalars
            .training_match_saved_players
            .get_mut(players)
            .ok_or(RosterError::Players(count))? = free;
        player[player_at::POSITION_AND_FACE] |= PlayerFlags::ON_LOAN.bits();
        player[player_at::GOALS_BYTES].fill(0);
        let own = PlayerRef {
            team: HeldTeam::Club,
            record: slot,
        };
        *player_record_mut(&mut next, own).ok_or(BTeamError::Record(slot))? = player;
        let place = usize::from(insert_place(&next)?.min(count));
        let line_up = &mut next.scalars.current_match_players;
        line_up.copy_within(place..players, place + 1);
        line_up[place] = free;
        let mut name = [0; PLAYER_NAME_LEN];
        name[..NAME_COPIED].copy_from_slice(&player[player_at::NAME_BYTES][..NAME_COPIED]);
        let place_in_team = u8::try_from(index).expect("a place of the B team's 30");
        next.world.squads.b_team.push(BTeamCall {
            kind: kind.bits() | (window << WINDOW_SHIFT) | (u8::from(over) << OVER_AGE_SHIFT),
            index: place_in_team,
            team,
            name,
        });
        set_bench_numbers(&mut next, reader)?;
        next.scalars.career_num_players = count + 1;
        free_squad_number(&mut next, reader.numbering, slot)?;
        let facts = self.wage_facts(&next, slot);
        update_wage(&mut next, params, slot, facts)?;
        remove_from_team(&mut next, (team, place_in_team))?;
        if kind == CallUpKind::Season && usize::from(index) < PLAYERS {
            convert_other_to_trialist(&mut next, reader, (team, usize::from(index)), rng)?;
        }
        mark_club_values(&mut next)?;
        self.changed();
        *state = next;
        Ok(Ok(slot))
    }

    /// Whether the career club's B team's player `index` may be called up for `kind`
    /// (`BTeam_Can`), in upstream's order: a club's career's game, the club with a B team, the
    /// player one of its 16 and its players past them, not called up, there (named), the squad
    /// short of 30, the list short of [`CALL_UPS_MAX`]. Over age when his year of birth is known,
    /// before the season's year less the country's age (a goalkeeper of any age where the
    /// country lets him). For the next match, fewer than four called up for it, and an over-age
    /// player's fewer than the country's cap; for the season, the week of the calendar's key in
    /// one of the country's windows (the first), fewer than three called up for the season in
    /// it.
    fn can<F: TeamFiles>(
        &mut self,
        state: &mut CareerState,
        (reader, world): (&TeamReader<'_, F>, &BTeamWorld<'_>),
        (kind, index): (CallUpKind, u16),
    ) -> Result<Result<Allowed, CallUpRefused>, BTeamError> {
        if state.scalars.is_national_selector != 0 || reader.game != Game::Career {
            return Ok(Err(CallUpRefused::NoBTeam));
        }
        let Some((team, rules)) = world.row_of(state.scalars.sel_team_number) else {
            return Ok(Err(CallUpRefused::NoBTeam));
        };
        if usize::from(index) >= PLAYERS + self.count(state, team) {
            return Ok(Err(CallUpRefused::NoPlayer));
        }
        if state.world.squads.b_team.holds(team, index) {
            return Ok(Err(CallUpRefused::Already));
        }
        let Some(player) = self.source(state, reader, (team, index))? else {
            return Ok(Err(CallUpRefused::NoPlayer));
        };
        if state.scalars.career_num_players >= SQUAD_MOST {
            return Ok(Err(CallUpRefused::SquadFull));
        }
        let called = state.world.squads.b_team.called();
        if called.len() >= CALL_UPS_MAX {
            return Ok(Err(CallUpRefused::ListFull));
        }
        let born = self.born(team, index);
        let keeper = player[player_at::POSITION_AND_FACE] & POSITION_MASK == 0;
        let year = i32::from(world.season_year(state.scalars.season_playing));
        // (born before: 23 or older this season)
        let over = born != 0
            && !(rules.effective_gk_any_age() && keeper)
            && i32::from(born) < year - i32::from(rules.effective_under_age());
        let window = match kind {
            CallUpKind::NextMatch => {
                let for_match = called
                    .iter()
                    .filter(|call| call.kind & CALL_KIND == NEXT_MATCH);
                let over_age = for_match
                    .clone()
                    .filter(|call| (call.kind >> OVER_AGE_SHIFT) & 1 != 0)
                    .count();
                if for_match.count() >= MATCH_CALL_UPS {
                    return Ok(Err(CallUpRefused::MatchFull));
                }
                if over && over_age >= usize::from(rules.effective_over_age_cap()) {
                    return Ok(Err(CallUpRefused::OverAge));
                }
                0
            }
            CallUpKind::Season => {
                let now = week_now(state)?;
                let Some(at) = rules
                    .effective_windows()
                    .iter()
                    .position(|window| (window.first..=window.last).contains(&now))
                else {
                    return Ok(Err(CallUpRefused::WindowClosed));
                };
                let window = u8::try_from(at + 1).expect("a window of the four read");
                // Faithful to the original: a fourth window's bit is past the mask, its
                // call-ups never counted.
                let in_window = called
                    .iter()
                    .filter(|call| {
                        call.kind & WINDOW_KIND_MASK == (window << WINDOW_SHIFT) | SEASON
                    })
                    .count();
                if in_window >= WINDOW_CALL_UPS {
                    return Ok(Err(CallUpRefused::WindowFull));
                }
                window
            }
        };
        Ok(Ok(Allowed {
            team,
            player,
            over,
            window,
        }))
    }

    /// The B team `team`'s player `index` (`source`): its record's where upstream's `GetPlayer`
    /// reaches it (the career's changes applied) below 16, else its player past them still
    /// there; none unnamed.
    fn source<F: TeamFiles>(
        &mut self,
        state: &mut CareerState,
        reader: &TeamReader<'_, F>,
        (team, index): (u16, u16),
    ) -> Result<Option<[u8; PLAYER_LEN]>, BTeamError> {
        let player = if index < FIRST_EXTRA {
            let record = usize::from(index);
            let found = player_of(state, reader, team, record)?;
            *player_record(state, found).ok_or(TeamFileError::Record(record, team))?
        } else {
            match self.player(state, team, index) {
                Some(player) => *player,
                None => return Ok(None),
            }
        };
        Ok((player[player_at::NAME_BYTES.start] != 0).then_some(player))
    }

    /// The call-ups for the next match back to their B team (`BTeam_ReturnMatch`: the
    /// calendar's step), as [`Self::return_all`]'s.
    ///
    /// # Errors
    ///
    /// A [`BTeamError`]; the state is left (the generator moved).
    pub fn return_match(
        &mut self,
        state: &mut CareerState,
        context: ReturnContext<'_>,
        rng: &mut Rng,
    ) -> Result<(), BTeamError> {
        self.return_kinds(state, context, NEXT_MATCH, rng)
    }

    /// Every call-up back to its B team (`BTeam_ReturnAll`: the season's end, a job elsewhere),
    /// the last first: off the list; then, if his name is in the club's squad (its line-up's
    /// last such place), a season's call-up of the B team's 16 written back into its record as
    /// he is now (his loan's mark cleared: [`write_team_player`], the params' pool capacity), and
    /// he out of the club's squad (`remove_from_roster`), the club's values to be reckoned again.
    ///
    /// # Errors
    ///
    /// A [`BTeamError`]; the state is left (the generator moved).
    pub fn return_all(
        &mut self,
        state: &mut CareerState,
        context: ReturnContext<'_>,
        rng: &mut Rng,
    ) -> Result<(), BTeamError> {
        self.return_kinds(state, context, CALL_KIND, rng)
    }

    /// The call-ups of a kind of `kinds` back (`return_kinds`), the last first.
    fn return_kinds(
        &mut self,
        state: &mut CareerState,
        context: ReturnContext<'_>,
        kinds: u8,
        rng: &mut Rng,
    ) -> Result<(), BTeamError> {
        let mut next = state.clone();
        for at in (0..next.world.squads.b_team.called().len()).rev() {
            let kind = next.world.squads.b_team.called()[at].kind;
            if kind & CALL_KIND & kinds != 0 {
                self.back(&mut next, context, at, rng)?;
            }
        }
        *state = next;
        Ok(())
    }

    /// The call-up `at` back to its B team (`back`).
    fn back(
        &mut self,
        state: &mut CareerState,
        (params, numbering): ReturnContext<'_>,
        at: usize,
        rng: &mut Rng,
    ) -> Result<(), BTeamError> {
        let call = state.world.squads.b_team.remove(at);
        if let Some(slot) = slot_of(state, &call.name)? {
            if call.kind & CALL_KIND == SEASON && usize::from(call.index) < PLAYERS {
                let own = PlayerRef {
                    team: HeldTeam::Club,
                    record: slot,
                };
                let mut player = *player_record(state, own).ok_or(BTeamError::Record(slot))?;
                player[player_at::POSITION_AND_FACE] &= !PlayerFlags::ON_LOAN.bits();
                write_team_player(state, params, (call.team, u16::from(call.index)), &player)?;
            }
            let mut roster = Roster {
                params,
                numbering,
                world: &mut *self,
            };
            remove_from_roster(state, &mut roster, slot, rng)?;
            mark_club_values(state)?;
        }
        self.changed();
        Ok(())
    }
}

/// The week of the calendar's key now (`week_now`: the Mod's scale, eight a month from January of
/// the season's first year), [`NO_WEEK`] past the last.
fn week_now(state: &CareerState) -> Result<u8, BTeamError> {
    if state.scalars.team_selection_key_cache_count == 0 {
        return Ok(NO_WEEK);
    }
    let at = usize::from(state.scalars.team_selection_key_cache_offset) + SORT_KEY;
    state
        .scalars
        .team_selection_key_cache
        .get(at)
        .copied()
        .ok_or(BTeamError::Key(at))
}

/// The club's record named `name` (`slot_of`): its line-up's last place of a record of its 32
/// so named, none.
fn slot_of(state: &CareerState, name: &Name) -> Result<Option<usize>, RosterError> {
    let players = checked(state)?;
    Ok(state.scalars.current_match_players[..players]
        .iter()
        .rev()
        .map(|&record| usize::from(record))
        .find(|&record| {
            record < CAREER_LINE_UP
                && player_record(
                    state,
                    PlayerRef {
                        team: HeldTeam::Club,
                        record,
                    },
                )
                .is_some_and(|player| same_name(&name_of(player), name))
        }))
}

/// The club's values to be reckoned again (`_careerTeam.team.playerValuesDirty`).
fn mark_club_values(state: &mut CareerState) -> Result<(), CareerStateError> {
    let mut club = state.club_team()?;
    club.set_values_dirty(PlayerValues::Dirty.into());
    state.set_club(&club)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::{CLUB, PLAYERS as CLUB_PLAYERS, career, fixed, numbering};
    use crate::squads::extras::ExtrasCache;
    use openswos_common::TeamId;
    use openswos_competition::team_pool::TeamPools;
    use openswos_sim::RECORD_LEN;
    use openswos_team_resource::POSITION_SHIFT;
    use openswos_team_resource::layout::team_at;
    use openswos_world_package_resource::{BTeam, CallUpWindow};

    /// The club's B team: the selected team of its country the shared career holds.
    const B_TEAM: u16 = 0x0A02;

    /// The career contest's and the foreign market's bytes.
    const MARKET_LEN: usize = 100;

    /// The world's first year.
    const WORLD_FIRST_YEAR: u16 = 2026;

    /// The calendar's week the career is at: in the country's first window.
    const WEEK: u8 = 50;

    /// The country's windows.
    const WINDOWS: [(u8, u8); 2] = [(48, 64), (96, 104)];

    /// Four windows, the career's week in the last.
    const FOUR_WINDOWS: [(u8, u8); 4] = [(1, 2), (3, 4), (5, 6), (48, 64)];

    /// Years of birth: under 23 in the first season, over.
    const YOUNG: u16 = 2005;

    /// See [`YOUNG`].
    const OLD: u16 = 2000;

    /// The country's over-age players a match may call up.
    const CAP: u8 = 1;

    /// The positions the B team's players cycle through.
    const POSITIONS: usize = 8;

    /// The B team's players past its 16 and their years, no team files.
    struct Files {
        /// Its players past its 16.
        extras: Vec<[u8; PLAYER_LEN]>,
        /// Its players' years of birth.
        born: Vec<u16>,
    }

    impl TeamExtras for Files {
        fn extras(&self, number: u8, ordinal: u8) -> Vec<[u8; PLAYER_LEN]> {
            if u16::from_be_bytes([number, ordinal]) == B_TEAM {
                self.extras.clone()
            } else {
                Vec::new()
            }
        }

        fn born(&self, number: u8, ordinal: u8) -> Vec<u16> {
            if u16::from_be_bytes([number, ordinal]) == B_TEAM {
                self.born.clone()
            } else {
                Vec::new()
            }
        }
    }

    impl TeamFiles for Files {
        fn records(&self, _: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            None
        }

        fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
    }

    /// A player record named `name`, of position `position`, with goals.
    fn player(name: &str, position: u8) -> [u8; PLAYER_LEN] {
        let mut record = [0; PLAYER_LEN];
        record[player_at::NAME_BYTES][..name.len()].copy_from_slice(name.as_bytes());
        record[player_at::POSITION_AND_FACE] = position << POSITION_SHIFT;
        record[player_at::GOALS_BYTES].fill(2);
        record
    }

    /// The B team's three players past its 16 (the last unnamed); its keeper (place 0), place 3
    /// and its 17th over age, place 7 of no known year, the others young.
    fn files() -> Files {
        let mut born = vec![YOUNG; PLAYERS + 3];
        born[0] = OLD;
        born[3] = OLD;
        born[7] = 0;
        born[PLAYERS] = OLD;
        Files {
            extras: vec![player("X0", 4), player("X1", 6), player("", 2)],
            born,
        }
    }

    /// The world's B teams: the club's, its country's rules of `windows`.
    fn b_teams(windows: &[(u8, u8)]) -> BTeams {
        BTeams {
            rules: vec![CallUpRules {
                over_age_cap: Some(CAP),
                u23: None,
                gk_any_age: Some(true),
                windows: Some(
                    windows
                        .iter()
                        .map(|&(first, last)| CallUpWindow { first, last })
                        .collect(),
                ),
            }],
            teams: vec![BTeam {
                b: TeamId::from_bytes(B_TEAM.to_be_bytes()),
                parent: TeamId::from_bytes(CLUB.to_be_bytes()),
                rules: 0,
            }],
        }
    }

    /// The shared career, its B team's 16 named `B0` to `B15` (positions cycling, goals) in
    /// their records' order, the game's first season, the calendar at [`WEEK`].
    fn state() -> CareerState {
        let mut state = career();
        let mut record = state.teams.selected[0];
        for slot in 0..PLAYERS {
            let at = team_at::PLAYERS + slot * PLAYER_LEN;
            let position = u8::try_from(slot % POSITIONS).expect("a position");
            record[at..at + PLAYER_LEN].copy_from_slice(&player(&format!("B{slot}"), position));
            record[team_at::LINE_UP + slot] = u8::try_from(slot).expect("a record");
        }
        state.teams.selected[0] = record;
        state.scalars.home_market_players = vec![0; MARKET_LEN];
        state.scalars.foreign_market_players = vec![0; MARKET_LEN];
        state.scalars.season_playing = FIRST_YEAR;
        state.scalars.team_selection_key_cache = vec![0, WEEK, 0, 0];
        state.scalars.team_selection_key_cache_count = 1;
        state
    }

    /// A call-up of kind `kind` of the B team's player `index`, named `name`.
    fn listed(kind: u8, index: u8, name: &str) -> BTeamCall {
        let mut bytes = [0; PLAYER_NAME_LEN];
        bytes[..name.len()].copy_from_slice(name.as_bytes());
        BTeamCall {
            kind,
            index,
            team: B_TEAM,
            name: bytes,
        }
    }

    /// The B team's player `index` called up for `kind` in a game `game`, the country's
    /// windows `windows`.
    fn call_in(
        state: &mut CareerState,
        (game, windows): (Game, &[(u8, u8)]),
        (kind, index): (CallUpKind, u16),
    ) -> Result<Result<usize, CallUpRefused>, BTeamError> {
        let files = files();
        let numbering = numbering(false);
        let reader = TeamReader {
            files: &files,
            numbering: &numbering,
            game,
            auto_advance: false,
        };
        let params = CareerParams::default();
        let b_teams = b_teams(windows);
        let world = BTeamWorld {
            b_teams: Some(&b_teams),
            first_year: WORLD_FIRST_YEAR,
        };
        let mut cache = ExtrasCache::default();
        WorldSquads::new(&files, &mut cache).call_up(
            state,
            (&reader, &params, &world),
            (kind, index),
            &mut fixed(0),
        )
    }

    /// [`call_in`] a career's game, the country's [`WINDOWS`].
    fn call(
        state: &mut CareerState,
        call: (CallUpKind, u16),
    ) -> Result<Result<usize, CallUpRefused>, BTeamError> {
        call_in(state, (Game::Career, &WINDOWS), call)
    }

    /// The call-ups back: all of them, else the next match's.
    fn back(state: &mut CareerState, all: bool) -> Result<(), BTeamError> {
        let files = files();
        let numbering = numbering(false);
        let params = CareerParams::default();
        let mut cache = ExtrasCache::default();
        let mut squads = WorldSquads::new(&files, &mut cache);
        if all {
            squads.return_all(state, (&params, &numbering), &mut fixed(0))
        } else {
            squads.return_match(state, (&params, &numbering), &mut fixed(0))
        }
    }

    /// The club's record `slot`.
    fn club_at(state: &CareerState, slot: usize) -> [u8; PLAYER_LEN] {
        *player_record(
            state,
            PlayerRef {
                team: HeldTeam::Club,
                record: slot,
            },
        )
        .expect("the club's")
    }

    /// The B team's player of record `slot`.
    fn b_team_at(state: &CareerState, slot: usize) -> [u8; PLAYER_LEN] {
        let at = team_at::PLAYERS + slot * PLAYER_LEN;
        state.teams.selected[0][at..at + PLAYER_LEN]
            .try_into()
            .expect("a player")
    }

    #[test]
    fn a_player_called_up_for_the_next_match_joins_on_loan_unpaid() {
        let mut state = state();
        let before = b_team_at(&state, 2);
        assert_eq!(call(&mut state, (CallUpKind::NextMatch, 2)), Ok(Ok(20)));
        let joined = club_at(&state, 20);
        assert_eq!(joined[player_at::NAME_BYTES], before[player_at::NAME_BYTES]);
        assert_eq!(
            joined[player_at::POSITION_AND_FACE] & PlayerFlags::ON_LOAN.bits(),
            PlayerFlags::ON_LOAN.bits()
        );
        assert_eq!(joined[player_at::GOALS_BYTES], [0; 4]);
        let scalars = &state.scalars;
        assert_eq!(scalars.career_num_players, CLUB_PLAYERS + 1);
        // Five legs past the eleven: his place 16.
        assert_eq!(scalars.current_match_players[16], 20);
        assert_eq!(scalars.training_match_saved_players[20], 20);
        assert_eq!(scalars.weekly_wage_by_player_index[20], 0, "unpaid");
        assert_eq!(
            state.world.squads.b_team.called().to_vec(),
            vec![listed(NEXT_MATCH, 2, "B2")]
        );
        assert_eq!(b_team_at(&state, 2), before, "the B team keeps him");
        assert_eq!(state.club_team().expect("the club").values_dirty(), 1);
        assert_eq!(
            call(&mut state, (CallUpKind::NextMatch, 2)),
            Ok(Err(CallUpRefused::Already))
        );
    }

    #[test]
    fn a_season_call_up_takes_a_window_s_place_and_leaves_a_trialist() {
        let mut state = state();
        assert_eq!(call(&mut state, (CallUpKind::Season, 5)), Ok(Ok(20)));
        assert_eq!(
            state.world.squads.b_team.called()[0].kind,
            (1 << WINDOW_SHIFT) | SEASON
        );
        assert_ne!(
            b_team_at(&state, 5)[player_at::NAME_BYTES],
            club_at(&state, 20)[player_at::NAME_BYTES]
        );
        assert_eq!(
            state.scalars.num_foreign_market_players_2, 1,
            "into the pool"
        );
        // One of its players past its 16: nobody in his place, gone from them.
        assert_eq!(call(&mut state, (CallUpKind::Season, 16)), Ok(Ok(21)));
        assert_eq!(club_at(&state, 21)[player_at::NAME_BYTES][..2], *b"X0");
        assert_eq!(
            state.world.squads.b_team.called()[1],
            listed(
                (1 << WINDOW_SHIFT) | (1 << OVER_AGE_SHIFT) | SEASON,
                16,
                "X0"
            )
        );
        assert_eq!(
            call(&mut state, (CallUpKind::Season, 16)),
            Ok(Err(CallUpRefused::Already))
        );
    }

    #[test]
    fn the_name_listed_is_the_record_s_first_22_bytes() {
        let mut state = state();
        let at = team_at::PLAYERS + 4 * PLAYER_LEN + player_at::NAME_BYTES.start;
        state.teams.selected[0][at..at + PLAYER_NAME_LEN].copy_from_slice(&[b'Z'; PLAYER_NAME_LEN]);
        state.teams.selected[0][at + 1] = 0;
        assert_eq!(call(&mut state, (CallUpKind::NextMatch, 4)), Ok(Ok(20)));
        let mut name = [b'Z'; PLAYER_NAME_LEN];
        name[1] = 0;
        name[NAME_COPIED] = 0;
        assert_eq!(state.world.squads.b_team.called()[0].name, name);
    }

    #[test]
    fn nobody_is_called_up_without_a_b_team_or_a_player_of_it() {
        let mut national = state();
        national.scalars.is_national_selector = 1;
        assert_eq!(
            call(&mut national, (CallUpKind::NextMatch, 2)),
            Ok(Err(CallUpRefused::NoBTeam))
        );
        let mut season = state();
        assert_eq!(
            call_in(
                &mut season,
                (Game::Season, &WINDOWS),
                (CallUpKind::NextMatch, 2)
            ),
            Ok(Err(CallUpRefused::NoBTeam))
        );
        let mut other = state();
        other.scalars.sel_team_number = B_TEAM;
        assert_eq!(
            call(&mut other, (CallUpKind::NextMatch, 2)),
            Ok(Err(CallUpRefused::NoBTeam))
        );
        let mut state = state();
        for index in [18, 19] {
            assert_eq!(
                call(&mut state, (CallUpKind::NextMatch, index)),
                Ok(Err(CallUpRefused::NoPlayer)),
                "unnamed, past its players"
            );
        }
    }

    #[test]
    fn the_squad_and_the_list_hold_so_many() {
        let mut full = state();
        full.scalars.career_num_players = SQUAD_MOST;
        assert_eq!(
            call(&mut full, (CallUpKind::NextMatch, 2)),
            Ok(Err(CallUpRefused::SquadFull))
        );
        let mut listed_full = state();
        listed_full.world.squads.b_team = BTeamCalls::new(
            (0..CALL_UPS_MAX)
                .map(|at| listed((2 << WINDOW_SHIFT) | SEASON, 20, &format!("L{at}")))
                .collect(),
        );
        assert_eq!(
            call(&mut listed_full, (CallUpKind::NextMatch, 2)),
            Ok(Err(CallUpRefused::ListFull))
        );
        let mut match_full = state();
        match_full.world.squads.b_team = BTeamCalls::new(
            (0..MATCH_CALL_UPS)
                .map(|at| listed(NEXT_MATCH, 20, &format!("M{at}")))
                .collect(),
        );
        assert_eq!(
            call(&mut match_full, (CallUpKind::NextMatch, 2)),
            Ok(Err(CallUpRefused::MatchFull))
        );
        assert_eq!(
            call(&mut match_full, (CallUpKind::Season, 2)),
            Ok(Ok(20)),
            "the season's apart"
        );
    }

    #[test]
    fn an_over_age_player_plays_up_to_the_cap_a_keeper_and_the_unknown_under_age() {
        let mut capped = state();
        capped.world.squads.b_team =
            BTeamCalls::new(vec![listed((1 << OVER_AGE_SHIFT) | NEXT_MATCH, 9, "O")]);
        assert_eq!(
            call(&mut capped.clone(), (CallUpKind::NextMatch, 3)),
            Ok(Err(CallUpRefused::OverAge))
        );
        for index in [0, 7, 2] {
            assert_eq!(
                call(&mut capped.clone(), (CallUpKind::NextMatch, index)),
                Ok(Ok(20)),
                "place {index}"
            );
        }
        let mut free = state();
        assert_eq!(call(&mut free, (CallUpKind::NextMatch, 3)), Ok(Ok(20)));
        assert_eq!(
            free.world.squads.b_team.called()[0].kind,
            (1 << OVER_AGE_SHIFT) | NEXT_MATCH
        );
    }

    #[test]
    fn a_season_s_call_up_waits_for_a_window_with_room() {
        let mut closed = state();
        closed.scalars.team_selection_key_cache[1] = WINDOWS[0].1 + 1;
        assert_eq!(
            call(&mut closed, (CallUpKind::Season, 2)),
            Ok(Err(CallUpRefused::WindowClosed))
        );
        let mut done = state();
        done.scalars.team_selection_key_cache_count = 0;
        assert_eq!(
            call(&mut done, (CallUpKind::Season, 2)),
            Ok(Err(CallUpRefused::WindowClosed)),
            "past the calendar"
        );
        let mut past = state();
        past.scalars.team_selection_key_cache_offset = 4;
        assert_eq!(
            call(&mut past, (CallUpKind::Season, 2)),
            Err(BTeamError::Key(5))
        );
        let window_calls = |window: u8| {
            BTeamCalls::new(
                (0..WINDOW_CALL_UPS)
                    .map(|at| listed((window << WINDOW_SHIFT) | SEASON, 20, &format!("W{at}")))
                    .collect(),
            )
        };
        let mut full = state();
        full.world.squads.b_team = window_calls(1);
        assert_eq!(
            call(&mut full, (CallUpKind::Season, 2)),
            Ok(Err(CallUpRefused::WindowFull))
        );
        let mut fourth = state();
        fourth.world.squads.b_team = window_calls(4);
        assert_eq!(
            call_in(
                &mut fourth,
                (Game::Career, &FOUR_WINDOWS),
                (CallUpKind::Season, 2)
            ),
            Ok(Ok(20)),
            "a fourth window's never counted"
        );
    }

    #[test]
    fn the_match_s_call_ups_go_back_at_the_next_day_all_at_the_season_s_end() {
        let mut state = state();
        let before = b_team_at(&state, 5);
        for (kind, index) in [
            (CallUpKind::NextMatch, 2),
            (CallUpKind::Season, 5),
            (CallUpKind::NextMatch, 16),
        ] {
            assert!(matches!(call(&mut state, (kind, index)), Ok(Ok(_))));
        }
        assert_eq!(state.scalars.career_num_players, CLUB_PLAYERS + 3);
        back(&mut state, false).expect("the match's back");
        let called = state.world.squads.b_team.called();
        assert_eq!(called.len(), 1);
        assert_eq!(called[0].index, 5);
        assert_eq!(state.scalars.career_num_players, CLUB_PLAYERS + 1);
        back(&mut state, true).expect("all back");
        assert!(state.world.squads.b_team.called().is_empty());
        assert_eq!(state.scalars.career_num_players, CLUB_PLAYERS);
        let returned = b_team_at(&state, 5);
        assert_eq!(
            returned[player_at::NAME_BYTES],
            before[player_at::NAME_BYTES],
            "back in his place"
        );
        assert_eq!(
            returned[player_at::POSITION_AND_FACE] & PlayerFlags::ON_LOAN.bits(),
            0
        );
        assert_eq!(returned[player_at::GOALS_BYTES], [0; 4], "as he is now");
    }

    #[test]
    fn a_call_up_not_in_the_squad_just_leaves_the_list() {
        let mut state = state();
        state.world.squads.b_team = BTeamCalls::new(vec![listed(SEASON, 5, "NOBODY")]);
        let before = state.clone();
        back(&mut state, true).expect("back");
        assert!(state.world.squads.b_team.called().is_empty());
        state.world.squads.b_team = before.world.squads.b_team.clone();
        assert_eq!(state, before);
    }

    #[test]
    fn the_season_s_year_counts_on_from_the_world_s_first() {
        let world = BTeamWorld {
            b_teams: None,
            first_year: WORLD_FIRST_YEAR,
        };
        assert_eq!(world.season_year(FIRST_YEAR), WORLD_FIRST_YEAR);
        assert_eq!(world.season_year(FIRST_YEAR + 1), WORLD_FIRST_YEAR + 1);
        assert_eq!(
            world.season_year(0),
            WORLD_FIRST_YEAR + 4,
            "the next century"
        );
        assert_eq!(
            world.season_year(FIRST_YEAR - 1),
            WORLD_FIRST_YEAR + CENTURY_YEARS - 1
        );
    }

    #[test]
    fn a_club_s_b_team_is_the_first_whose_rules_are_read() {
        let mut teams = b_teams(&WINDOWS);
        let row = |b: u16, rules: u8| BTeam {
            b: TeamId::from_bytes(b.to_be_bytes()),
            parent: TeamId::from_bytes(CLUB.to_be_bytes()),
            rules,
        };
        teams.teams = vec![row(0x0B01, 1), row(0x0B02, 0), row(0x0B03, 0)];
        let world = BTeamWorld {
            b_teams: Some(&teams),
            first_year: WORLD_FIRST_YEAR,
        };
        assert_eq!(world.b_team_of(CLUB), Some(0x0B02), "no rules 1");
        assert_eq!(world.b_team_of(B_TEAM), None);
        let state = state();
        assert!(world.shown(&state, Game::Career));
        assert!(!world.shown(&state, Game::Season));
        let none = BTeamWorld {
            b_teams: None,
            first_year: WORLD_FIRST_YEAR,
        };
        assert!(!none.shown(&state, Game::Career));
        let mut far = b_teams(&WINDOWS);
        far.teams = (0..=MAX_TEAMS)
            .map(|at| BTeam {
                b: TeamId::from_bytes(B_TEAM.to_be_bytes()),
                parent: TeamId::from_bytes(u16::try_from(at).expect("a few").to_be_bytes()),
                rules: 0,
            })
            .collect();
        let far = BTeamWorld {
            b_teams: Some(&far),
            first_year: WORLD_FIRST_YEAR,
        };
        let last = u16::try_from(MAX_TEAMS).expect("a few");
        assert_eq!(far.b_team_of(last - 1), Some(B_TEAM));
        assert_eq!(far.b_team_of(last), None, "past those read");
    }

    #[test]
    fn a_year_of_birth_is_the_team_file_s_none_past_the_30() {
        let files = files();
        let mut cache = ExtrasCache::default();
        let squads = WorldSquads::new(&files, &mut cache);
        assert_eq!(squads.born(B_TEAM, 3), OLD);
        assert_eq!(squads.born(B_TEAM, 7), 0);
        assert_eq!(squads.born(B_TEAM, 18), YOUNG);
        assert_eq!(squads.born(B_TEAM, 19), 0, "none of the place");
        assert_eq!(squads.born(CLUB, 3), 0);
        let mut many = files;
        many.born = vec![YOUNG; usize::from(SQUAD_MOST) + 1];
        let mut cache = ExtrasCache::default();
        let squads = WorldSquads::new(&many, &mut cache);
        assert_eq!(squads.born(B_TEAM, SQUAD_MOST - 1), YOUNG);
        assert_eq!(squads.born(B_TEAM, SQUAD_MOST), 0);
    }

    #[test]
    fn the_refusals_read_as_the_game_s() {
        assert_eq!(CallUpRefused::MatchFull.to_string(), "AT MOST 4 A MATCH");
        assert_eq!(CallUpRefused::SquadFull.to_string(), "SQUAD FULL (30)");
        assert_eq!(CallUpRefused::ListFull.to_string(), "TOO MANY CALLED UP");
    }
}
