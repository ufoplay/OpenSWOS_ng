//! The career's match day in turn (docs/PLAN.md M7 #8l2; upstream src/career_teams.c
//! `Career_OpenCompetitionSlotMenuAndApplyChanges`, `Career_PlayMatchMenuLoop`,
//! `Career_NextMatch`, `CareerPlayMatch`; src/diy_competition.c `DIY_EditCompetitionSlot` of a
//! career's game): the calendar's current slot's menu opened, its entries chosen by a driver
//! (the player through the view, or the autopilot), its matches up to and after the club's
//! played, the calendar moved on, the play-offs rebuilt at the league's end.

use openswos_rng::Rng;

use super::menus::{CupCommand, CupMenu, LeagueCommand, LeagueMenu, MenuFlow};
use super::slot::{
    AfterMatch, DayFlags, DayPlay, Kind, Playing, current_slot, kind, league_stage,
    play_after_match, put_back, ready, simulate_until_club, store,
};
use super::{ClubRecords, Day, MatchDayError};
use crate::career::calendar::{CalendarComponents, CalendarError, day, update_finished, walk};
use crate::career::finances::WorldMoney;
use crate::career::from_record::CareerLoads;
use crate::career::match_stats::Game;
use crate::career::play_offs::{PlayOffsError, PlayOffsWorld, rebuild_play_offs};
use crate::career::season_record::SeasonRecordError;
use crate::career::squad::{applies_random_status, build_unavailable, clear_status_buckets};
use crate::career::state::CareerState;
use crate::career::team_file::TeamFiles;
use crate::career::trophies::Played;
use crate::career::world_contest::CareerContest;
use crate::competition::running::RunningCompetition;
use crate::played::selector::MatchPlayer;

/// A calendar entry's bytes: its key (the day's month), its matches left (a signed byte).
const KEY_AT: usize = 1;

/// See [`KEY_AT`].
const REMAINING_AT: usize = 6;

/// The header's identity bytes a slot's menu copies from the tournament to its stage
/// (`DIY_EditCompetitionSlot`'s bytes 2 to 0x31, its name's pointer among them).
const IDENTITY: std::ops::RangeInclusive<usize> = 2..=0x31;

/// A stage's `hasGroups` in its menu: a stage's, the last stage's.
const STAGE: i16 = 1;

/// See [`STAGE`].
const LAST_STAGE: i16 = 2;

/// A finished stage's flag's low byte (`competitionFinished`'s, as upstream writes a byte).
const FINISHED: u8 = 0xFF;

/// A career's menu (`_diyTournamentType`, `_diyCupMenuArg0`: 1).
const CAREER_MENU: u16 = 1;

/// The menus' choices an advance of the career makes at most (upstream waits on the player
/// forever): past them, refused.
const MOST_CHOICES: usize = 100_000;

/// Upstream's halts: the match day's after the career's end, before it, the season's end.
const NOT_FINISHED: u16 = 0x8342;

/// See [`NOT_FINISHED`].
const FINISHED_CAREER: u16 = 0x8340;

/// See [`NOT_FINISHED`].
const SEASON_OVER: u16 = 0x8341;

/// Who chooses a menu's entries (the player through the view, or the autopilot) and plays the
/// matches the engine plays ([`MatchPlayer`]).
pub trait MenuDriver: MatchPlayer {
    /// The league's menu's next entry.
    fn league(&mut self, menu: &LeagueMenu, competition: &RunningCompetition) -> LeagueCommand;

    /// The cup's menu's next entry.
    fn cup(&mut self, menu: &CupMenu, competition: &RunningCompetition) -> CupCommand;
}

/// The career's play-offs on the caller's world: at the league's end, the career club's
/// contest, else the play-offs' caches rebuilt (`WorldPlayoff_CareerLeagueEnded`, then
/// `DIY_RebuildCompetitionAndTeamSelectionCaches`: [`rebuild_play_offs`]); the club's play-off
/// on the calendar's day (`WorldPlayoff_Advance`).
pub trait PlayOffs<R> {
    /// The league's end.
    ///
    /// # Errors
    ///
    /// [`CareerContest::league_ended`]'s and [`rebuild_play_offs`]'s.
    fn rebuild(
        &mut self,
        state: &mut CareerState,
        playing: Playing<'_>,
        results: (&mut R, DayFlags),
        rng: &mut Rng,
    ) -> Result<(), PlayOffsError>;

    /// The calendar's day of key `key`.
    ///
    /// # Errors
    ///
    /// [`CareerContest::day_played`]'s.
    fn contest_day(
        &mut self,
        state: &mut CareerState,
        playing: Playing<'_>,
        results: (&mut R, DayFlags),
        key: u8,
        rng: &mut Rng,
    ) -> Result<(), PlayOffsError>;
}

impl<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads> PlayOffs<R>
    for PlayOffsWorld<'_, '_, F, S>
{
    fn rebuild(
        &mut self,
        state: &mut CareerState,
        playing: Playing<'_>,
        (results, flags): (&mut R, DayFlags),
        rng: &mut Rng,
    ) -> Result<(), PlayOffsError> {
        let (competition, tournament) = playing;
        let rebuild = CareerContest::new(
            state,
            (&mut *competition, &mut *tournament),
            self,
            (&mut *results, flags.running, flags.game),
            rng,
        )
        .league_ended()?;
        if !rebuild {
            return Ok(());
        }
        // An international advance shows no menu.
        let mut show = |_: &mut RunningCompetition, _| {};
        rebuild_play_offs(
            state,
            (competition, tournament),
            self,
            (results, flags.running, flags.game),
            &mut show,
            rng,
        )
    }

    fn contest_day(
        &mut self,
        state: &mut CareerState,
        playing: Playing<'_>,
        (results, flags): (&mut R, DayFlags),
        key: u8,
        rng: &mut Rng,
    ) -> Result<(), PlayOffsError> {
        CareerContest::new(
            state,
            playing,
            self,
            (results, flags.running, flags.game),
            rng,
        )
        .day_played(key)?;
        Ok(())
    }
}

/// What a match day in turn calls on: what it plays with, the club's records' world, the
/// play-offs' rebuild, the menus' driver, the competitions the career plays, the calendar's
/// world (its money, its components, the season's record at its end).
pub struct DayCalls<'c, 'a, R> {
    /// What it plays with.
    pub play: &'c mut DayPlay<'a>,
    /// The club's records' world.
    pub records: &'c mut dyn ClubRecords,
    /// The play-offs' rebuild.
    pub play_offs: &'c mut dyn PlayOffs<R>,
    /// The menus' driver.
    pub driver: &'c mut dyn MenuDriver,
    /// The competitions the career plays.
    pub played: &'c Played,
    /// The calendar's world.
    pub calendar: &'c mut dyn CalendarWorld,
}

/// The calendar's world: the world's money, its components, the season's record at its end
/// ([`day`]'s, [`walk`]'s).
pub trait CalendarWorld {
    /// The day just played told to the world's components ([`day`]): its key, none for none.
    ///
    /// # Errors
    ///
    /// [`day`]'s.
    fn day(
        &mut self,
        state: &mut CareerState,
        playing: Playing<'_>,
        rng: &mut Rng,
    ) -> Result<Option<u8>, CalendarError>;

    /// The calendar walked on ([`walk`]).
    ///
    /// # Errors
    ///
    /// [`walk`]'s.
    fn walk(&mut self, state: &mut CareerState, game: Game) -> Result<(), CalendarError>;
}

/// A calendar's world of the world's money, its components and the season's record.
pub struct Calendar<'c, M> {
    /// The world's money.
    pub money: &'c mut M,
    /// The world's components.
    pub components: &'c mut dyn CalendarComponents,
    /// The season's record at its end.
    pub fill: &'c mut dyn FnMut(&mut CareerState) -> Result<(), SeasonRecordError>,
}

impl<M: WorldMoney> CalendarWorld for Calendar<'_, M> {
    fn day(
        &mut self,
        state: &mut CareerState,
        playing: Playing<'_>,
        rng: &mut Rng,
    ) -> Result<Option<u8>, CalendarError> {
        day(state, playing, &mut *self.components, rng)
    }

    fn walk(&mut self, state: &mut CareerState, game: Game) -> Result<(), CalendarError> {
        walk(state, (game, &mut *self.money), &mut *self.fill)
    }
}

/// The calendar's next day (`Career_AdvanceToNextTeamSelectionKeyCacheEntry`): the world's
/// components told of the day played ([`CalendarWorld::day`]), the career club's play-off's
/// day last of them ([`PlayOffs::contest_day`]), then the calendar walked on.
fn next_day<R>(
    state: &mut CareerState,
    (competition, tournament): Playing<'_>,
    calls: &mut DayCalls<'_, '_, R>,
    (results, flags): (&mut R, DayFlags),
    rng: &mut Rng,
) -> Result<(), MatchDayError> {
    let key = calls
        .calendar
        .day(state, (&mut *competition, &mut *tournament), rng)?;
    if let Some(key) = key {
        calls.play_offs.contest_day(
            state,
            (competition, tournament),
            (results, flags),
            key,
            rng,
        )?;
    }
    Ok(calls.calendar.walk(state, flags.game)?)
}

/// The calendar's current entry's byte at `at`.
fn entry_byte(state: &CareerState, at: usize) -> Result<u8, MatchDayError> {
    let offset = usize::from(state.scalars.team_selection_key_cache_offset);
    Ok(*state
        .scalars
        .team_selection_key_cache
        .get(offset + at)
        .ok_or(CalendarError::Past)?)
}

/// One choice more, refused past [`MOST_CHOICES`].
fn chosen(choices: &mut usize) -> Result<(), MatchDayError> {
    *choices += 1;
    if *choices > MOST_CHOICES {
        return Err(MatchDayError::Endless);
    }
    Ok(())
}

impl<R: CareerLoads> Day<'_, '_, R> {
    /// A league's menu shown (`ShowDiyLeaguesTournamentMenu(1, 0, _)`): opened, its entries
    /// chosen by the driver up to its exit.
    fn league_menu(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): Playing<'_>,
        driver: &mut dyn MenuDriver,
    ) -> Result<(), MatchDayError> {
        let mut menu = self.open_league(competition, (CAREER_MENU, false))?;
        let mut choices = 0;
        loop {
            chosen(&mut choices)?;
            let command = driver.league(&menu, competition);
            let flow = self.league_command(
                state,
                (&mut *competition, &mut *tournament),
                (&mut menu, &mut *driver),
                command,
            )?;
            if flow == MenuFlow::Exit {
                return Ok(());
            }
        }
    }

    /// A cup's menu shown (`ShowDIYCupMenuWithParams(1, 0, _)`): opened, its entries chosen by
    /// the driver up to its exit.
    fn cup_menu(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): Playing<'_>,
        driver: &mut dyn MenuDriver,
    ) -> Result<(), MatchDayError> {
        let mut menu = self.open_cup(competition, (CAREER_MENU, 0))?;
        let mut choices = 0;
        loop {
            chosen(&mut choices)?;
            let command = driver.cup(&menu, competition);
            let flow = self.cup_command(
                state,
                (&mut *competition, &mut *tournament),
                (&mut menu, &mut *driver),
                command,
            )?;
            if flow == MenuFlow::Exit {
                return Ok(());
            }
        }
    }

    /// A tournament's slot's menu in a career (`DIY_EditCompetitionSlot(1, 0, _)`): the stage's
    /// identity bytes the tournament's, the stage marked a stage (the last, the last) and its
    /// states the tournament's (a knockout its iterator too); its menu shown; the tournament's
    /// result, match and states the stage's (a knockout's iterator), its finished flag's byte
    /// the stage's finish (a knockout's) or its cycles' end; a knockout's next round arranged
    /// once a round is played ([`Day::next_round`]).
    fn stage_menu(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): Playing<'_>,
        driver: &mut dyn MenuDriver,
    ) -> Result<(), MatchDayError> {
        let current = tournament.round_complete();
        let knockout = !league_stage(tournament)?;
        let mut image = *competition.image();
        image[IDENTITY].copy_from_slice(&tournament.image()[IDENTITY]);
        *competition = RunningCompetition::from_image(&image);
        let last = u32::from(current.cast_unsigned()) + 1
            == u32::from(tournament.total_matches_in_round().cast_unsigned());
        competition.set_has_groups(if last { LAST_STAGE } else { STAGE });
        if knockout {
            competition.set_round_iterator(tournament.has_groups());
        }
        competition.set_slot_state_b(tournament.slot_state_b());
        competition.set_slot_state_a(tournament.slot_state_a());
        competition.set_slot_state_c(tournament.slot_state_c());
        if knockout {
            self.cup_menu(state, (&mut *competition, &mut *tournament), driver)?;
            tournament.set_has_groups(competition.round_iterator());
        } else {
            self.league_menu(state, (&mut *competition, &mut *tournament), driver)?;
        }
        tournament.set_result_code(competition.result_code());
        tournament.set_match_started(competition.match_started());
        tournament.set_career_team_involved(competition.career_team_involved());
        tournament.set_slot_state_b(competition.slot_state_b());
        tournament.set_slot_state_a(competition.slot_state_a());
        tournament.set_slot_state_c(competition.slot_state_c());
        let finished = if knockout {
            competition.competition_finished() != 0
        } else {
            competition.min_substitutes() == 0
        };
        let [_, high] = tournament.competition_finished().to_le_bytes();
        let low = if finished { FINISHED } else { 0 };
        tournament.set_competition_finished(i16::from_le_bytes([low, high]));
        if knockout && competition.round_complete() != 0 {
            self.next_round(state, (competition, &*tournament))?;
        }
        Ok(())
    }
}

/// The calendar's current slot's menu opened and its changes kept
/// (`Career_OpenCompetitionSlotMenuAndApplyChanges`): none of the club's matches simulated yet,
/// the view's phase the current entry's key; the slot loaded, the career's teams the results';
/// a cup's computer's ties simulated up to the player's (an entry of the player's matches) and
/// its menu shown (its next round arranged once its round is played); a tournament's stage's
/// menu ([`Day::stage_menu`]; its next stage once it is finished); a league's menu; the squads
/// back, the slot stored. The club's match simulated, its unavailable players listed, its match's
/// status buckets cleared unless a simulated match's random statuses apply
/// ([`applies_random_status`]: the caller's simulation answers its statuses the same). A league's slot of
/// no id whose cycles are done ends the league: the play-offs' caches rebuilt, unless a world's
/// competition holds their slot.
///
/// # Errors
///
/// [`MatchDayError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn open_slot_menu<R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): Playing<'_>,
    calls: &mut DayCalls<'_, '_, R>,
    (results, flags): (&mut R, DayFlags),
    rng: &mut Rng,
) -> Result<(), MatchDayError> {
    state.scalars.career_match_simulated_flag = 0;
    state.scalars.view_random_phase = entry_byte(state, KEY_AT)?;
    let slot = current_slot(state)?;
    let buffer = slot.buffer(state)?;
    buffer.load(competition, tournament);
    let held = ready(state, results, flags.running)?;
    let remaining = entry_byte(state, REMAINING_AT)?;
    let mut day = Day {
        play: &mut *calls.play,
        records: &mut *calls.records,
        results: &mut *results,
        flags,
        held: &held,
        rng: &mut *rng,
    };
    let driver = &mut *calls.driver;
    let played = (|| -> Result<(), MatchDayError> {
        match kind(&buffer) {
            Kind::Cup => {
                if remaining != 0 {
                    day.cup_until_club(state, (&mut *competition, &mut *tournament))?;
                }
                day.cup_menu(state, (&mut *competition, &mut *tournament), driver)?;
                if competition.round_complete() != 0 {
                    day.next_round(state, (&mut *competition, &*tournament))?;
                }
            }
            Kind::Tournament => {
                day.stage_menu(state, (&mut *competition, &mut *tournament), driver)?;
                if tournament.competition_finished() != 0 {
                    day.next_stage(state, (&mut *competition, &mut *tournament))?;
                }
            }
            Kind::League => {
                day.league_menu(state, (&mut *competition, &mut *tournament), driver)?
            }
        }
        Ok(())
    })();
    put_back(state, results)?;
    played?;
    store(state, (slot, buffer), (competition, tournament));
    if state.scalars.career_match_simulated_flag != 0 {
        build_unavailable(state, calls.played)?;
        if !applies_random_status(state, calls.played)? {
            clear_status_buckets(state)?;
        }
    }
    let stored = slot.buffer(state)?.competition();
    let ended = u16::from_le_bytes([stored.comp_slot(), stored.slot_id()]) == 0
        && stored.competition_type() == 0
        && stored.min_substitutes() == 0
        && !calls.play.components.league_ended();
    if ended {
        calls
            .play_offs
            .rebuild(state, (competition, tournament), (results, flags), rng)?;
    }
    Ok(())
}

/// The calendar's current slot's matches after the club's ([`play_after_match`]), the league's
/// end's play-offs rebuilt.
fn after_match<R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): Playing<'_>,
    calls: &mut DayCalls<'_, '_, R>,
    (results, flags): (&mut R, DayFlags),
    rng: &mut Rng,
) -> Result<(), MatchDayError> {
    let after = play_after_match(
        state,
        (&mut *competition, &mut *tournament),
        (&mut *calls.play, &mut *calls.records),
        (&mut *results, flags),
        rng,
    )?;
    match after {
        AfterMatch::Played => Ok(()),
        AfterMatch::LeagueEnded => {
            Ok(calls
                .play_offs
                .rebuild(state, (competition, tournament), (results, flags), rng)?)
        }
    }
}

/// The match day's end: on to the next match up to the club's when the entry has matches left,
/// else the day's matches after it and the calendar's next day; the career's finished flag,
/// the view's phase the current entry's key.
fn day_end<R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): Playing<'_>,
    calls: &mut DayCalls<'_, '_, R>,
    (results, flags): (&mut R, DayFlags),
    rng: &mut Rng,
) -> Result<(), MatchDayError> {
    if state.scalars.career_slot_processing_in_progress == 0 {
        if entry_byte(state, REMAINING_AT)?.cast_signed() > 0 {
            simulate_until_club(
                state,
                (&mut *competition, &mut *tournament),
                (&mut *calls.play, &mut *calls.records),
                (&mut *results, flags),
                rng,
            )?;
            update_finished(state)?;
            state.scalars.view_random_phase = entry_byte(state, KEY_AT)?;
            return Ok(());
        }
        after_match(
            state,
            (&mut *competition, &mut *tournament),
            calls,
            (&mut *results, flags),
            rng,
        )?;
    }
    next_day(
        state,
        (&mut *competition, &mut *tournament),
        calls,
        (&mut *results, flags),
        rng,
    )?;
    update_finished(state)?;
    state.scalars.view_random_phase = entry_byte(state, KEY_AT)?;
    Ok(())
}

/// The match day of PLAY MATCH (`Career_PlayMatchMenuLoop`): refused once the career is
/// finished (upstream's halt 0x8340); the entries of no match of the club's played through
/// ([`play_after_match`], the calendar on) to the season's end or one of the club's; its
/// matches up to the club's simulated, its slot's menu opened ([`open_slot_menu`]); then the
/// day's end.
///
/// # Errors
///
/// [`MatchDayError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn play_match_menu_loop<R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): Playing<'_>,
    calls: &mut DayCalls<'_, '_, R>,
    (results, flags): (&mut R, DayFlags),
    rng: &mut Rng,
) -> Result<(), MatchDayError> {
    if state.scalars.career_finished != 0 {
        return Err(MatchDayError::Halt(FINISHED_CAREER));
    }
    let mut days = 0;
    while entry_byte(state, REMAINING_AT)?.cast_signed() <= 0 {
        chosen(&mut days)?;
        after_match(
            state,
            (&mut *competition, &mut *tournament),
            calls,
            (&mut *results, flags),
            rng,
        )?;
        next_day(
            state,
            (&mut *competition, &mut *tournament),
            calls,
            (&mut *results, flags),
            rng,
        )?;
        if state.scalars.season_finished != 0 {
            return Ok(());
        }
    }
    simulate_until_club(
        state,
        (&mut *competition, &mut *tournament),
        (&mut *calls.play, &mut *calls.records),
        (&mut *results, flags),
        rng,
    )?;
    open_slot_menu(
        state,
        (&mut *competition, &mut *tournament),
        calls,
        (&mut *results, flags),
        rng,
    )?;
    day_end(
        state,
        (competition, tournament),
        calls,
        (results, flags),
        rng,
    )
}

/// The match day of NEXT MATCH (`Career_NextMatch`): refused once the season is over
/// (upstream's halt 0x8341); a league's slot of groups the menu loop's
/// ([`play_match_menu_loop`]); else its slot's menu opened ([`open_slot_menu`]), then the day's
/// end.
///
/// # Errors
///
/// [`MatchDayError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn next_match<R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): Playing<'_>,
    calls: &mut DayCalls<'_, '_, R>,
    (results, flags): (&mut R, DayFlags),
    rng: &mut Rng,
) -> Result<(), MatchDayError> {
    if state.scalars.season_finished != 0 {
        return Err(MatchDayError::Halt(SEASON_OVER));
    }
    let slot = current_slot(state)?.buffer(state)?.competition();
    if slot.competition_type() == 0 && slot.has_groups_diy() != 0 {
        return play_match_menu_loop(
            state,
            (competition, tournament),
            calls,
            (results, flags),
            rng,
        );
    }
    open_slot_menu(
        state,
        (&mut *competition, &mut *tournament),
        calls,
        (&mut *results, flags),
        rng,
    )?;
    day_end(
        state,
        (competition, tournament),
        calls,
        (results, flags),
        rng,
    )
}

/// The career's last matches played once it is finished (`CareerPlayMatch`): refused before
/// (upstream's halt 0x8342); the current slot's matches after the club's (unless a slot's
/// processing runs), the calendar on; then each day's to the season's end.
///
/// # Errors
///
/// [`MatchDayError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn play_career_match<R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): Playing<'_>,
    calls: &mut DayCalls<'_, '_, R>,
    (results, flags): (&mut R, DayFlags),
    rng: &mut Rng,
) -> Result<(), MatchDayError> {
    if state.scalars.career_finished == 0 {
        return Err(MatchDayError::Halt(NOT_FINISHED));
    }
    if state.scalars.career_slot_processing_in_progress == 0 {
        after_match(
            state,
            (&mut *competition, &mut *tournament),
            calls,
            (&mut *results, flags),
            rng,
        )?;
    }
    next_day(
        state,
        (&mut *competition, &mut *tournament),
        calls,
        (&mut *results, flags),
        rng,
    )?;
    let mut days = 0;
    while state.scalars.season_finished == 0 {
        chosen(&mut days)?;
        after_match(
            state,
            (&mut *competition, &mut *tournament),
            calls,
            (&mut *results, flags),
            rng,
        )?;
        next_day(
            state,
            (&mut *competition, &mut *tournament),
            calls,
            (&mut *results, flags),
            rng,
        )?;
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use openswos_team_resource::TeamControls;

    use super::*;
    use crate::career::auto_advance::tests::{HomeWins, started};
    use crate::career::calendar::NoCalendarComponents;
    use crate::career::finances::NoWorldMoney;
    use crate::career::match_day::slot::tests::{
        Counted, LEAGUE_DAYS, LEAGUE_SELECTED, career_of, flags, games, on_day,
    };
    use crate::career::slots::CareerSlot;
    use crate::career::trophies::Class;
    use crate::competition::tournament::TournamentState;

    /// No menu: none opened.
    struct NoMenus;

    impl MatchPlayer for NoMenus {
        fn play(
            &mut self,
            _asked: &crate::played::selector::MatchAsked,
            _squads: &mut crate::sim::Squads,
        ) -> Option<crate::competition::results::Played> {
            panic!("no match asked");
        }
    }

    impl MenuDriver for NoMenus {
        fn league(&mut self, _: &LeagueMenu, _: &RunningCompetition) -> LeagueCommand {
            panic!("no menu");
        }

        fn cup(&mut self, _: &CupMenu, _: &RunningCompetition) -> CupCommand {
            panic!("no menu");
        }
    }

    /// The autopilot's league choices: its next fixture viewed, its result (RESULT, VIEW RESULT),
    /// its exit once all are played; none of a cup's.
    struct Autopilot;

    impl MatchPlayer for Autopilot {
        fn play(
            &mut self,
            _asked: &crate::played::selector::MatchAsked,
            _squads: &mut crate::sim::Squads,
        ) -> Option<crate::competition::results::Played> {
            panic!("no match asked");
        }
    }

    impl MenuDriver for Autopilot {
        fn league(&mut self, menu: &LeagueMenu, _: &RunningCompetition) -> LeagueCommand {
            if menu.all_played() {
                LeagueCommand::Exit
            } else if menu.view_mode() != FIXTURE_VIEW {
                LeagueCommand::NextMatch
            } else {
                LeagueCommand::Result { entry: RESULT }
            }
        }

        fn cup(&mut self, _: &CupMenu, _: &RunningCompetition) -> CupCommand {
            CupCommand::Exit
        }
    }

    /// A menu left at once.
    struct LeftAtOnce;

    impl MatchPlayer for LeftAtOnce {
        fn play(
            &mut self,
            _asked: &crate::played::selector::MatchAsked,
            _squads: &mut crate::sim::Squads,
        ) -> Option<crate::competition::results::Played> {
            panic!("no match asked");
        }
    }

    impl MenuDriver for LeftAtOnce {
        fn league(&mut self, _: &LeagueMenu, _: &RunningCompetition) -> LeagueCommand {
            LeagueCommand::Exit
        }

        fn cup(&mut self, _: &CupMenu, _: &RunningCompetition) -> CupCommand {
            CupCommand::Exit
        }
    }

    /// A league's fixtures' view of its next fixture; RESULT's ordinal.
    const FIXTURE_VIEW: i16 = 1;

    /// See [`FIXTURE_VIEW`].
    const RESULT: u16 = 5;

    /// The club's unavailable players' list's bytes (4 entries of 4).
    const UNAVAILABLE_BYTES: usize = 16;

    /// No play-off: its rebuilds counted.
    struct Rebuilds(usize);

    impl<R> PlayOffs<R> for Rebuilds {
        fn rebuild(
            &mut self,
            _: &mut CareerState,
            _: Playing<'_>,
            _: (&mut R, DayFlags),
            _: &mut Rng,
        ) -> Result<(), PlayOffsError> {
            self.0 += 1;
            Ok(())
        }

        fn contest_day(
            &mut self,
            _: &mut CareerState,
            _: Playing<'_>,
            _: (&mut R, DayFlags),
            _: u8,
            _: &mut Rng,
        ) -> Result<(), PlayOffsError> {
            Ok(())
        }
    }

    /// The competitions of a club's league.
    const PLAYED: Played = Played {
        current: Class::Other,
        secondary: None,
        tertiary: None,
        european: None,
        conti_tier: None,
    };

    /// `call` on a sequence's calls of the league of four's day, the club the player's; the
    /// play-offs' rebuilds.
    fn with_calls(
        state: &mut CareerState,
        call: impl FnOnce(
            &mut CareerState,
            &mut DayCalls<'_, '_, HomeWins>,
            &mut HomeWins,
        ) -> Result<(), MatchDayError>,
    ) -> (Result<(), MatchDayError>, usize) {
        with_driver(state, &mut NoMenus, call)
    }

    /// [`with_calls`] of the menus' driver `driver`.
    pub(in crate::career) fn with_driver(
        state: &mut CareerState,
        driver: &mut dyn MenuDriver,
        call: impl FnOnce(
            &mut CareerState,
            &mut DayCalls<'_, '_, HomeWins>,
            &mut HomeWins,
        ) -> Result<(), MatchDayError>,
    ) -> (Result<(), MatchDayError>, usize) {
        let mut money = NoWorldMoney;
        let mut components = NoCalendarComponents;
        let mut fill = |_: &mut CareerState| Ok(());
        let mut calendar = Calendar {
            money: &mut money,
            components: &mut components,
            fill: &mut fill,
        };
        let mut rebuilds = Rebuilds(0);
        let (outcome, _) = on_day(false, |play, counted: &mut Counted, results| {
            let mut calls = DayCalls {
                play,
                records: counted,
                play_offs: &mut rebuilds,
                driver: &mut *driver,
                played: &PLAYED,
                calendar: &mut calendar,
            };
            call(state, &mut calls, results)
        });
        (outcome, rebuilds.0)
    }

    /// The league of four in the league's slot and the calendar, the club the player's.
    pub(in crate::career) fn league_career() -> CareerState {
        let mut competition = started();
        career_of(
            (&mut competition, None),
            CareerSlot::Primary,
            (LEAGUE_SELECTED, None, TeamControls::PlayerCoach),
        )
    }

    #[test]
    fn a_sequence_out_of_its_turn_halts() {
        let mut state = league_career();
        let (mut competition, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        state.scalars.career_finished = 1;
        let (outcome, _) = with_calls(&mut state, |state, calls, results| {
            play_match_menu_loop(
                state,
                (&mut competition, &mut tournament),
                calls,
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert_eq!(outcome, Err(MatchDayError::Halt(FINISHED_CAREER)));
        state.scalars.career_finished = 0;
        let (outcome, _) = with_calls(&mut state, |state, calls, results| {
            play_career_match(
                state,
                (&mut competition, &mut tournament),
                calls,
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert_eq!(outcome, Err(MatchDayError::Halt(NOT_FINISHED)));
        state.scalars.season_finished = 1;
        let (outcome, _) = with_calls(&mut state, |state, calls, results| {
            next_match(
                state,
                (&mut competition, &mut tournament),
                calls,
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert_eq!(outcome, Err(MatchDayError::Halt(SEASON_OVER)));
    }

    #[test]
    fn a_finished_career_plays_its_days_to_the_season_s_end_and_its_play_offs() {
        let mut state = league_career();
        state.scalars.career_finished = 1;
        let (mut competition, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        let (outcome, rebuilds) = with_calls(&mut state, |state, calls, results| {
            play_career_match(
                state,
                (&mut competition, &mut tournament),
                calls,
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert_eq!(outcome, Ok(()));
        assert_eq!(state.scalars.season_finished, 1);
        let played = CareerSlot::Primary
            .buffer(&state)
            .expect("the slot")
            .competition();
        let days = u16::try_from(LEAGUE_DAYS).expect("a few days");
        assert!(
            games(&played).iter().all(|&games| games == days),
            "every day played"
        );
        assert_eq!(rebuilds, 1, "the league's end's play-offs");
    }

    /// The offset of the calendar's entry `index`.
    fn entry_at(state: &CareerState, index: u16) -> usize {
        crate::career::calendar::list(state, index).expect("an entry")
    }

    #[test]
    fn the_club_s_match_in_its_menu_lists_its_unavailable_players_its_league_going_on() {
        let mut state = league_career();
        state.scalars.career_unavailable_player_list = vec![0; UNAVAILABLE_BYTES];
        let (mut competition, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        let (outcome, rebuilds) =
            with_driver(&mut state, &mut Autopilot, |state, calls, results| {
                open_slot_menu(
                    state,
                    (&mut competition, &mut tournament),
                    calls,
                    (results, flags()),
                    &mut Rng::default(),
                )
            });
        assert_eq!(outcome, Ok(()));
        assert_eq!(
            state.scalars.career_match_simulated_flag, 1,
            "the club's match"
        );
        assert_eq!(
            state.scalars.career_unavailable_player_list[..2],
            [0xFF, 0xFF],
            "its list emptied"
        );
        assert_eq!(rebuilds, 0, "its cycles left");
    }

    #[test]
    fn a_day_the_club_has_a_match_left_on_simulates_up_to_it_its_calendar_kept() {
        let mut state = league_career();
        let first = entry_at(&state, 0);
        state.scalars.team_selection_key_cache[first + REMAINING_AT] = 1;
        let (mut competition, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        let (outcome, _) = with_driver(&mut state, &mut LeftAtOnce, |state, calls, results| {
            next_match(
                state,
                (&mut competition, &mut tournament),
                calls,
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert_eq!(outcome, Ok(()));
        assert_eq!(
            state.scalars.team_selection_key_cache_index, 0,
            "its day kept"
        );
    }

    #[test]
    fn the_days_of_no_match_of_the_club_s_are_played_through_to_one_of_its() {
        let mut state = league_career();
        let (first, second) = (entry_at(&state, 0), entry_at(&state, 1));
        state.scalars.team_selection_key_cache[first + REMAINING_AT] = 0;
        state.scalars.team_selection_key_cache[second + REMAINING_AT] = 1;
        let (mut competition, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        let (outcome, _) = with_driver(&mut state, &mut LeftAtOnce, |state, calls, results| {
            play_match_menu_loop(
                state,
                (&mut competition, &mut tournament),
                calls,
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert_eq!(outcome, Ok(()));
        assert_eq!(
            state.scalars.team_selection_key_cache_index, 1,
            "the first day through"
        );
        assert_eq!(
            state.scalars.career_match_simulated_flag, 0,
            "the club's match of the first day before the next day's menu"
        );
    }

    #[test]
    fn a_slot_s_menu_opens_on_its_entry_s_day() {
        let mut state = league_career();
        let first = entry_at(&state, 0);
        let key = state.scalars.team_selection_key_cache[first + KEY_AT];
        state.scalars.view_random_phase = key.wrapping_add(1);
        let (mut competition, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        let (outcome, _) = with_driver(&mut state, &mut LeftAtOnce, |state, calls, results| {
            open_slot_menu(
                state,
                (&mut competition, &mut tournament),
                calls,
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert_eq!(outcome, Ok(()));
        assert_eq!(state.scalars.view_random_phase, key);
    }
}
