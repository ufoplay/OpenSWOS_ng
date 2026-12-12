//! A national coach's finals' qualifiers at the season's end, none of them the career's own
//! (docs/PLAN.md M7 #8h3b; upstream src/career_eurocups.c
//! `Career_UpdateEuropeanChampionshipCompetitions`, `Career_UpdateWorldCupCompetitions`,
//! `updateECSlot`, `updateWCSlot`, their automatic branches; src/diy_competition.c
//! `DIY_BuildQualifiedTeamListFromSortedTable`, `DIY_BuildQualifiedTeamListFromDiyFileBuffer`,
//! `DIY_SyncCompetitionTeamGridOrBuildBracket`): in a finals' season, each qualifier's career
//! copy advanced from its record, its qualified teams (a group's table's first, a tournament's
//! order's first) into the finals' copy's list after its host or qualified team. A world's own
//! national competitions' cycle (`WorldNationals_Cycle`) qualifies its groups' first instead,
//! the World Cup's holder and host first, its non-European qualifiers last (none in World
//! 1996-97).

use openswos_competitions_json_resource::CompetitionType;
use openswos_rng::Rng;
use openswos_world_rules_resource::CompetitionCycle;

use super::country::{Advancing, SeasonEndError, load_own};
use super::menus::{edit_slot, show_table, sort};
use crate::career::auto_advance::{Running, Show};
use crate::career::from_record::{CareerLoads, FromRecord, Held, RecordPlay, RecordStart};
use crate::career::match_stats::Game;
use crate::career::national_cycles::{CYCLE_SEASONS, NationalCycles, NationalFinals};
use crate::career::national_season::GROUPS;
use crate::career::season_scratch::looped;
use crate::career::selection::Spec;
use crate::career::state::CareerState;
use crate::career::state_hooks::StateHost;
use crate::career::team_file::TeamFiles;
use crate::competition::league::{GroupRules, WorldDivision};
use crate::competition::running::{RunningCompetition, TeamBytes};
use crate::competition::slot::SlotBuffer;
use crate::competition::start::Pitch;
use crate::competition::tournament::{TournamentState, WorldTournament, end_stage};
use crate::world::{CompetitionRef, Source, World};

/// The championship's finals' season (`_someTeamFlags` bit 0).
const CHAMPIONSHIP_SEASON: u8 = 0x01;

/// The World Cup's finals' season (`_someTeamFlags` bit 6).
const WORLD_CUP_SEASON: u8 = 0x40;

/// The World Cup's host this season the primary slot's winner (`_someTeamFlags` bit 7).
const HOST_THE_WINNER: u8 = 0x80;

/// Upstream's halt for a World Cup qualifier neither a group nor a tournament (`0x1992`), the
/// career's own (`0x1991`).
const NEITHER: u16 = 0x1992;

/// See [`NEITHER`].
const OWN_NEITHER: u16 = 0x1991;

/// A standings row's bytes: an entry's offset by row.
const ROW_BYTES: u32 = 18;

/// A cycle's World Cup's host of none (upstream's `0xFFFF`).
const NO_HOST: u16 = u16::MAX;

/// A finals' qualifier: the career contest it is played in, the teams it qualifies, the count of
/// its teams the career keeps when it does
/// ([`Contests::dynamic`](crate::career::state::Contests::dynamic)'s index).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Qualifier {
    /// The career contest.
    pub contest: usize,
    /// The teams it qualifies.
    pub places: u16,
    /// The count of its teams the career keeps, else its record's.
    pub counted: Option<usize>,
}

/// A finals' qualifiers: the finals' career contest (its copy's list the qualified teams') and
/// its qualifiers in their order.
#[derive(Debug, Clone, Copy)]
pub struct Finals<'a> {
    /// The finals' career contest.
    pub contest: usize,
    /// Its qualifiers.
    pub qualifiers: &'a [Qualifier],
}

/// What the national qualifiers' updates read: the world, the finals and their qualifiers
/// (World 1996-97's upstream's lists: the championship's eight groups, the World Cup's eight
/// groups and five regions' qualifications), the pitch.
#[derive(Clone, Copy)]
pub struct NationalEnd<'a> {
    /// The world.
    pub world: &'a World,
    /// The European Championship.
    pub championship: Finals<'a>,
    /// The World Cup.
    pub world_cup: Finals<'a>,
    /// The pitch.
    pub pitch: Pitch,
    /// The career's own qualifier (upstream's `_currentCompetitionPtr` its copy), played in the
    /// primary slot: its career contest.
    pub own: Option<usize>,
    /// The world's own national competitions' cycles (none: the finals' qualifiers').
    pub cycles: Option<NationalCycles<'a>>,
    /// Whether a team file is a national teams' (upstream's 0x50 to 0x55).
    pub national: &'a dyn Fn(u8) -> bool,
}

/// The championship's qualifiers at the season's end
/// (`Career_UpdateEuropeanChampionshipCompetitions`): in its finals' season, its qualified team
/// first, then each group advanced as a division of its own (`updateECSlot`), its table's first
/// as many as it qualifies, into the finals' copy's list. A world's own cycle's groups instead
/// (their copies' rules refreshed: [`NationalCycles::refresh`]), each of places and teams.
///
/// # Errors
///
/// [`SeasonEndError`]'s: the state is left part changed, as upstream's halts leave it.
pub fn update_championship<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    end: &NationalEnd<'_>,
    (play, results): (&mut RecordPlay<'_, F, S>, &mut R),
    (running, game): (Running, Game),
    show: Show<'_>,
    rng: &mut Rng,
) -> Result<(), SeasonEndError> {
    if state.scalars.some_team_flags & CHAMPIONSHIP_SEASON == 0 {
        return Ok(());
    }
    let mut advancing = Advancing {
        competition,
        tournament,
        play,
        results,
        running,
        game,
        show,
        rng,
    };
    let mut qualified = vec![state.scalars.euro_championship_qual_team.to_be_bytes()];
    let cycle = end
        .cycles
        .and_then(|cycles| Some((cycles, cycles.refresh(state, NationalFinals::Championship)?)));
    if let Some((cycles, rules)) = cycle {
        for (contest, rules) in cycle_groups(&cycles.championship_groups, &rules) {
            let qualifier = Qualifier {
                contest,
                places: u16::from(rules.places),
                counted: None,
            };
            let first = championship_group(state, &mut advancing, (end, &qualifier, Some(rules)))?;
            qualified.extend(first);
        }
        return write_list(state, end.championship.contest, &qualified);
    }
    for qualifier in end.championship.qualifiers {
        let first = championship_group(state, &mut advancing, (end, qualifier, None))?;
        qualified.extend(first);
    }
    write_list(state, end.championship.contest, &qualified)
}

/// A championship's qualifying group's qualified teams (`updateECSlot`): the career's own its
/// slot's, its table's menu shown; another advanced as a division of its own (of a cycle's
/// `rules`, if any); its table's first as many as it qualifies.
fn championship_group<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
    (end, qualifier, rules): (&NationalEnd<'_>, &Qualifier, Option<GroupRules>),
) -> Result<Vec<TeamBytes>, SeasonEndError> {
    if end.own == Some(qualifier.contest) {
        // The career's own: its slot, its table's menu.
        load_primary(state, advancing)?;
        show_table(state, advancing)?;
        let first = table_first(state, advancing, qualifier.places)?;
        state.park_selected();
        return Ok(first);
    }
    advance_group(state, advancing, (end, qualifier, rules))?;
    table_first(state, advancing, qualifier.places)
}

/// A cycle's groups played: each's career contest and rules, those of no places or no teams
/// left out.
fn cycle_groups<'r>(
    contests: &'r [u8; GROUPS],
    rules: &'r [GroupRules; GROUPS],
) -> impl Iterator<Item = (usize, GroupRules)> + 'r {
    contests
        .iter()
        .zip(rules)
        .filter(|(_, rules)| rules.places != 0 && rules.teams != 0)
        .map(|(&contest, &rules)| (usize::from(contest), rules))
}

/// The World Cup's qualifiers at the season's end (`Career_UpdateWorldCupCompetitions`): its
/// host the primary slot's winner when the season says so; in its finals' season, its host
/// first, then each qualifier advanced (`updateWCSlot`: a group as a division of its own, its
/// table's first; a tournament from its record, its last stage ended, its order's first; else a
/// halt), as many as it qualifies, into the finals' copy's list. A world's own cycle's instead
/// ([`cycle_world_cup`]).
///
/// # Errors
///
/// [`SeasonEndError`]'s: the state is left part changed, as upstream's halts leave it.
pub fn update_world_cup<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    end: &NationalEnd<'_>,
    (play, results): (&mut RecordPlay<'_, F, S>, &mut R),
    (running, game): (Running, Game),
    show: Show<'_>,
    rng: &mut Rng,
) -> Result<(), SeasonEndError> {
    let flags = state.scalars.some_team_flags;
    if flags & HOST_THE_WINNER != 0 {
        let image = state
            .scalars
            .primary_competition_context
            .as_slice()
            .try_into()
            .map_err(|_| SeasonEndError::Record)?;
        state.scalars.world_cup_host_team =
            SlotBuffer::from_image(image).tournament().winner_team();
    }
    if flags & WORLD_CUP_SEASON == 0 {
        return Ok(());
    }
    let mut advancing = Advancing {
        competition,
        tournament,
        play,
        results,
        running,
        game,
        show,
        rng,
    };
    if let Some(cycles) = end.cycles
        && let Some(cycle) = cycles.cycle(state.scalars.current_season_showing)
    {
        let qualified = cycle_world_cup(state, &mut advancing, end, (cycles, cycle))?;
        return write_list(state, end.world_cup.contest, &qualified);
    }
    let mut qualified = vec![state.scalars.world_cup_host_team.to_be_bytes()];
    for qualifier in end.world_cup.qualifiers {
        qualified.extend(world_cup_qualifier(
            state,
            &mut advancing,
            (end, qualifier, None),
        )?);
    }
    write_list(state, end.world_cup.contest, &qualified)
}

/// A world's own cycle's World Cup's qualified teams (careerworld.py `w_wcfill`): in its first
/// cycle the world's holder the World Cup's; the holder (a national team's: a coach hired in a
/// World Cup's season took his primary competition's winner, left out), the host (unless none or
/// the holder), each of the cycle's groups of places and teams (their copies' rules refreshed:
/// [`NationalCycles::refresh`]) its first, then its non-European qualifiers in their order, each
/// not in yet, until the World Cup is full.
fn cycle_world_cup<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
    end: &NationalEnd<'_>,
    (cycles, cycle): (NationalCycles<'_>, &CompetitionCycle),
) -> Result<Vec<TeamBytes>, SeasonEndError> {
    let competitions = cycles.competitions;
    let scalars = &mut state.scalars;
    if scalars.current_season_showing < CYCLE_SEASONS {
        scalars.world_cup_host_team = competitions.holder;
    }
    let (holder, host) = (
        scalars.world_cup_host_team,
        scalars.world_cup_qualifying_team,
    );
    let mut qualified = Vec::new();
    if (end.national)(holder.to_be_bytes()[0]) {
        qualified.push(holder.to_be_bytes());
    }
    if host != NO_HOST && host != holder {
        qualified.push(host.to_be_bytes());
    }
    let rules = cycles
        .refresh(state, NationalFinals::WorldCup)
        .ok_or(SeasonEndError::Record)?;
    for (contest, rules) in cycle_groups(&cycles.world_cup_groups, &rules) {
        let qualifier = Qualifier {
            contest,
            places: u16::from(rules.places),
            counted: None,
        };
        qualified.extend(world_cup_qualifier(
            state,
            advancing,
            (end, &qualifier, Some(rules)),
        )?);
    }
    for team in cycle.direct.iter().map(|team| team.to_be_bytes()) {
        if qualified.len() >= usize::from(competitions.world_cup_teams) {
            break;
        }
        if !qualified.contains(&team) {
            qualified.push(team);
        }
    }
    Ok(qualified)
}

/// A World Cup's qualifier's qualified teams (`updateWCSlot`): the career's own its slot's (a
/// tournament's edited, a group's table shown); another advanced (a tournament from its record,
/// a group as a division of its own, of a cycle's `rules` if any); a tournament's order's first,
/// a group's table's, as many as it qualifies; else a halt.
fn world_cup_qualifier<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
    (end, qualifier, rules): (&NationalEnd<'_>, &Qualifier, Option<GroupRules>),
) -> Result<Vec<TeamBytes>, SeasonEndError> {
    let world = end.world;
    let contest = contest_of(world, qualifier.contest)?;
    if end.own == Some(qualifier.contest) {
        // The career's own: its slot, its menu.
        load_primary(state, advancing)?;
        let first = match world.header(contest).kind {
            CompetitionType::Tournament => {
                edit_slot(state, advancing)?;
                order_first(state, advancing, (end, qualifier))?
            }
            CompetitionType::League => {
                show_table(state, advancing)?;
                table_first(state, advancing, qualifier.places)?
            }
            CompetitionType::Cup => return Err(SeasonEndError::Halt(OWN_NEITHER)),
        };
        state.park_selected();
        return Ok(first);
    }
    match world.header(contest).kind {
        CompetitionType::Tournament => {
            advance_tournament(state, advancing, (end, qualifier.contest))?;
            order_first(state, advancing, (end, qualifier))
        }
        CompetitionType::League => {
            advance_group(state, advancing, (end, qualifier, rules))?;
            table_first(state, advancing, qualifier.places)
        }
        CompetitionType::Cup => Err(SeasonEndError::Halt(NEITHER)),
    }
}

/// The career's own qualifier's slot loaded, the parked selection back first
/// (`Career_CopyCompetitionFileBufferToOrFromActive`: the primary slot).
fn load_primary<F, S, R>(
    state: &mut CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
) -> Result<(), SeasonEndError> {
    load_own(state, advancing, |state| {
        &state.scalars.primary_competition_context
    })
}

/// The competition of career contest `contest`.
fn contest_of(world: &World, contest: usize) -> Result<CompetitionRef, SeasonEndError> {
    world
        .career()
        .get(contest)
        .and_then(|contest| contest.competition)
        .ok_or(SeasonEndError::Record)
}

/// The numbers of career contest `contest`'s copy's list, the first `count` (a signed byte's:
/// none below 1).
fn copy_list(state: &CareerState, contest: usize, count: i8) -> Vec<u16> {
    let list = state
        .contests
        .team_lists
        .get(contest)
        .map_or(&[][..], Vec::as_slice);
    let (pairs, _) = list.as_chunks::<2>();
    pairs
        .iter()
        .map(|&pair| u16::from_be_bytes(pair))
        .take(usize::try_from(count).unwrap_or_default())
        .collect()
}

/// A group's career copy advanced as a division of its own
/// (`Career_AutoAdvanceInternationalCompetitionFixtures`, its division 0): its rules a cycle's
/// `rules`, if any; else its teams the count the career keeps for it, if any; its teams its
/// copy's list, as many as its division counts; else its file's.
fn advance_group<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
    (end, qualifier, rules): (&NationalEnd<'_>, &Qualifier, Option<GroupRules>),
) -> Result<(), SeasonEndError> {
    let world = end.world;
    let contest = qualifier.contest;
    let competition = contest_of(world, contest)?;
    let mut resolved = WorldDivision::resolve(world, competition, Source::CareerCopy, 0)
        .map_err(|_| SeasonEndError::Record)?;
    if let Some(rules) = rules {
        resolved = resolved.with_group(rules);
    } else if let Some(counted) = qualifier.counted {
        let count = *state
            .contests
            .dynamic
            .get(counted)
            .ok_or(SeasonEndError::Past)?;
        resolved = resolved.with_teams(count.cast_signed());
    }
    let start = resolved.start(end.pitch);
    let header = world.header(competition);
    let [teams, ..] = start.record.divisions.first().copied().unwrap_or_default();
    let listed = copy_list(state, contest, teams);
    let spec = if header.team_list_offset.byte() == 0 {
        Spec::Division {
            file: header.team_number.byte(),
            division: 0,
            teams: i16::from(teams),
        }
    } else {
        Spec::Listed(&listed)
    };
    advancing.advance(
        state,
        &FromRecord {
            start: RecordStart::Division(&start),
            spec,
            comp_id: header.comp_id.byte(),
        },
    )?;
    Ok(())
}

/// A tournament's career copy advanced from its record
/// (`Career_AutoAdvanceLeagueCompetitionFromRecord`): its teams and seeds its copy's list, as
/// many as its first stage holds; else its file's.
fn advance_tournament<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
    (end, contest): (&NationalEnd<'_>, usize),
) -> Result<(), SeasonEndError> {
    let world = end.world;
    let competition = contest_of(world, contest)?;
    let CompetitionRef::Tournament(tournament) = competition else {
        return Err(SeasonEndError::Record);
    };
    let teams = world
        .tournament(tournament)
        .record
        .rounds
        .first()
        .map_or(0, |round| round.team_count.byte().cast_signed());
    let listed = copy_list(state, contest, teams);
    let seeds: Vec<TeamBytes> = copy_list(state, contest, i8::MAX)
        .iter()
        .map(|team| team.to_be_bytes())
        .collect();
    let resolved = WorldTournament::resolve(world, competition, Source::CareerCopy)
        .map_err(|_| SeasonEndError::Record)?
        .with_seeds(&seeds);
    let start = resolved.start(end.pitch);
    let header = world.header(competition);
    let spec = if header.team_list_offset.byte() == 0 {
        Spec::Tournament {
            file: header.team_number.byte(),
            teams: i16::from(teams),
        }
    } else {
        Spec::Listed(&listed)
    };
    advancing.advance(
        state,
        &FromRecord {
            start: RecordStart::Tournament(&start),
            spec,
            comp_id: header.comp_id.byte(),
        },
    )?;
    Ok(())
}

/// The first `count` teams of the competition's table (`DIY_BuildQualifiedTeamListFromSortedTable`):
/// the table sorted, each place's row's team. Faithful to the original: an entry's offset a
/// signed word divided unsigned.
fn table_first<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
    count: u16,
) -> Result<Vec<TeamBytes>, SeasonEndError> {
    sort(state, advancing)?;
    let competition = &*advancing.competition;
    (0..looped(count))
        .map(|place| {
            if !RunningCompetition::has_team_entry(place) {
                return Err(SeasonEndError::Past);
            }
            let entry = i32::from(competition.team_entry_offset(place).cast_signed());
            let row = usize::try_from(entry.cast_unsigned() / ROW_BYTES)
                .map_err(|_| SeasonEndError::Past)?;
            if !RunningCompetition::has_league_team(row) {
                return Err(SeasonEndError::Past);
            }
            Ok(competition.league_team(row))
        })
        .collect()
}

/// The first `qualifier.places` teams of the tournament's order
/// (`DIY_BuildQualifiedTeamListFromDiyFileBuffer`): its current stage ended
/// (`DIY_SyncCompetitionTeamGridOrBuildBracket`, [`end_stage`]), each place's index's team.
fn order_first<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
    (end, qualifier): (&NationalEnd<'_>, &Qualifier),
) -> Result<Vec<TeamBytes>, SeasonEndError> {
    let world = end.world;
    let competition = contest_of(world, qualifier.contest)?;
    let resolved = WorldTournament::resolve(world, competition, Source::CareerCopy)
        .map_err(|_| SeasonEndError::Record)?;
    let start = resolved.start(end.pitch);
    let held = Held::new(state, advancing.running.career, advancing.play.phases);
    end_stage(
        advancing.tournament,
        advancing.competition,
        &start.stage_rules(),
        (&held, &mut StateHost::new(&mut *advancing.play.host, state)),
        advancing.rng,
    )?;
    let tournament = &*advancing.tournament;
    (0..looped(qualifier.places))
        .map(|place| {
            if !TournamentState::has_team_index(place) {
                return Err(SeasonEndError::Past);
            }
            let index = i16::from(tournament.team_index(place).cast_signed());
            tournament.team_signed(index).ok_or(SeasonEndError::Past)
        })
        .collect()
}

/// `qualified` written at the start of career contest `contest`'s copy's list.
fn write_list(
    state: &mut CareerState,
    contest: usize,
    qualified: &[TeamBytes],
) -> Result<(), SeasonEndError> {
    let list = state
        .contests
        .team_lists
        .get_mut(contest)
        .ok_or(SeasonEndError::Past)?;
    let bytes: Vec<u8> = qualified.iter().flatten().copied().collect();
    list.get_mut(..bytes.len())
        .ok_or(SeasonEndError::Past)?
        .copy_from_slice(&bytes);
    Ok(())
}
