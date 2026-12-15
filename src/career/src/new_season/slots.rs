//! The season's competitions into the career's slots (docs/PLAN.md M7 #9b2; upstream
//! src/career_init.c `InitializeNewSeason`'s slots, `Career_TeamInEuroCup`,
//! `Career_SelectEuroCupSlotIfTeamParticipates`, `Career_SelectCopaLibertadoresSlotIfTeamParticipates`,
//! `DIY_SelectCompetitionSlot4FromCurrentDivision`): the league's slot's, the cups' and the
//! league cup's from the club's country's table (a national coach's pick list), a world's state
//! championship; a world's tie of the club's, else the first European cup that holds the club,
//! else the Copa; the division's play-off. Each slot's header states kept about its set-up, its
//! name the season's row's.

use openswos_rng::Rng;
use openswos_save_json_resource::SaveString;

use super::{NewSeasonComponents, NewSeasonError, NewSeasonWorld};
use crate::euro_slot::BuiltContest;
use crate::from_record::{FromRecord, RecordStart};
use crate::match_stats::Game;
use crate::play_offs::slot4_link;
use crate::retired_rows::HeldNames;
use crate::season_end::{InPlay, Quaternary};
use crate::season_start::{SlotStart, StartPlay, set_slot};
use crate::selection::Spec;
use crate::slots::CareerSlot;
use crate::state::{CareerState, CupPick};
use crate::team_file::TeamFiles;
use crate::world_contest::enter_world_cup;
use crate::world_new_season::WorldStartError;
use openswos_competition::running::RunningCompetition;
use openswos_competition::running::TeamBytes;
use openswos_competition::start::Pitch;
use openswos_competition::tournament::TournamentState;
use openswos_competitions_json_resource::CompetitionType;
use openswos_world::ContestSlot;
use openswos_world::WorldDivision;
use openswos_world::WorldKnockout;
use openswos_world::WorldTournament;
use openswos_world::{CompetitionRef, Source, TableContent, World};

/// The Copa Libertadores' European slot's index (`_euroCupSlotIndex` 3: the European cups' 0
/// to 2).
pub(crate) const COPA_INDEX: u16 = 3;

/// The table's entry of its first cup, past the primary's and the division's mark.
pub(crate) const FIRST_CUP: usize = 2;

/// A competition of the season's table: the world's record of one, a career contest's copy, the
/// primary's division's mark, the table's end, none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Entry {
    /// The world's record of a competition.
    Record(CompetitionRef),
    /// A career contest's copy, by its index in the career index.
    Contest(usize),
    /// The primary's division's mark (`-2`).
    Division,
    /// The table's end (`-1`).
    End,
    /// None (a null pointer).
    Empty,
}

/// A competition's record set into a slot: the competition, the source of its record (a career
/// contest's copy, its list the contest's), its division.
#[derive(Debug, Clone, Copy)]
struct Placed {
    /// The competition.
    competition: CompetitionRef,
    /// The career contest whose copy it is, none for the world's record.
    contest: Option<usize>,
    /// Its division.
    division: u16,
    /// Whether the slot's header states are kept about its set-up (but the play-offs').
    keep: bool,
    /// Whether its teams are the selection's (a season game's league).
    selected: bool,
}

/// What the slots' set-up plays with: the world, the records' play, the components, the game.
pub(super) struct Slotting<'w, 'a, 'p, F, S, N> {
    /// The world.
    pub(super) world: &'w NewSeasonWorld<'w, N>,
    /// The records' play.
    pub(super) play: &'w mut StartPlay<'a, 'p, F, S>,
    /// The components.
    pub(super) components: &'w mut dyn NewSeasonComponents,
    /// The game.
    pub(super) game: Game,
}

impl<'a, 'p, F, S, N> Slotting<'_, 'a, 'p, F, S, N> {
    /// What a slot's record is set with.
    fn placing(&mut self) -> Placing<'_, 'a, 'p, F, S> {
        Placing {
            world: self.world.world,
            pitch: self.world.pitch,
            play: &mut *self.play,
            game: self.game,
        }
    }
}

/// What a slot's record is set with: the world, the session's pitch, the records' play, the
/// game.
pub struct Placing<'w, 'a, 'p, F, S> {
    /// The world.
    pub world: &'w World,
    /// The session's pitch.
    pub pitch: Pitch,
    /// The records' play.
    pub play: &'w mut StartPlay<'a, 'p, F, S>,
    /// The game.
    pub game: Game,
}

/// The season's table: a club coach's country's (its league, the division's mark, its cups, the
/// end), a national coach's pick list.
pub(super) fn table(state: &CareerState, world: &openswos_world::World, country: u8) -> Vec<Entry> {
    if state.scalars.is_national_selector != 0 {
        return state
            .contests
            .pick_list
            .iter()
            .map(|pick| match *pick {
                CupPick::Contest(contest) => Entry::Contest(usize::from(contest)),
                CupPick::Division => Entry::Division,
                CupPick::End => Entry::End,
                CupPick::Empty => Entry::Empty,
            })
            .collect();
    }
    country_table(world, country)
}

/// Country `country`'s table: its league, the division's mark, its cups, the end; none for no
/// table of its own (upstream reads a competition there).
pub(super) fn country_table(world: &openswos_world::World, country: u8) -> Vec<Entry> {
    let own = world
        .country_tables()
        .iter()
        .find(|table| table.number.0 == country)
        .map(|table| &table.content);
    let Some(TableContent::Own { leagues, cups, .. }) = own else {
        return vec![Entry::Empty];
    };
    let mut entries = Vec::with_capacity(leagues.len() + cups.len() + 2);
    entries.extend(
        leagues
            .first()
            .map(|&league| Entry::Record(CompetitionRef::League(league))),
    );
    entries.push(Entry::Division);
    entries.extend(
        cups.iter()
            .map(|&cup| Entry::Record(CompetitionRef::Cup(cup))),
    );
    entries.push(Entry::End);
    entries
}

/// The slots' competitions set (`InitializeNewSeason`'s): the table's first the league's slot's
/// (of the club's division), past the division's mark the next two, when the world says the club
/// plays them (`WorldCups_Plays`), the cups' and the league cup's; a world's state championship
/// in the league cup's slot when none is; the European cups' slot ([`european`]); the
/// play-offs' ([`play_offs`]). Each set slot's states kept about it, its name the season's
/// row's. The competitions in play, and whether the cups' and the league cup's are.
///
/// # Errors
///
/// [`NewSeasonError`]'s: the state is left part changed, as upstream's halts leave it.
pub(super) fn set_slots<F: TeamFiles, S: Fn(u8) -> Option<u8>, N: Fn(u8) -> bool>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    slotting: &mut Slotting<'_, '_, '_, F, S, N>,
    entries: &[Entry],
    rng: &mut Rng,
) -> Result<(InPlay, [bool; 2]), NewSeasonError> {
    let (competition, tournament) = playing;
    let world = slotting.world.world;
    let mut in_play = InPlay::default();
    let entry = |at: usize| entries.get(at).copied().unwrap_or(Entry::Empty);
    let (primary, contest) = placed_of(world, entry(0))?;
    let division = state.scalars.current_division_index;
    let name = into_slot(
        state,
        (&mut *competition, &mut *tournament),
        &mut slotting.placing(),
        (
            CareerSlot::Primary,
            Placed {
                competition: primary,
                contest,
                division,
                keep: true,
                selected: false,
            },
        ),
        rng,
    )?;
    state.current_season_mut()?.league = name;
    match contest {
        Some(contest) => in_play.primary = Some(contest),
        None => in_play.country.league = true,
    }
    let mut others = [false; 2];
    for (rank, slot) in [CareerSlot::Secondary, CareerSlot::Tertiary]
        .into_iter()
        .enumerate()
    {
        let at = FIRST_CUP + rank;
        if entry(at) == Entry::End {
            break;
        }
        let (other, contest) = placed_of(world, entry(at))?;
        if !slotting.components.plays(state, other)? {
            continue;
        }
        let name = into_slot(
            state,
            (&mut *competition, &mut *tournament),
            &mut slotting.placing(),
            (
                slot,
                Placed {
                    competition: other,
                    contest,
                    division: 0,
                    keep: true,
                    selected: false,
                },
            ),
            rng,
        )?;
        let row = state.current_season_mut()?;
        if rank == 0 {
            row.cup_1 = name;
            in_play.country.cup = contest.is_none();
        } else {
            row.cup_2 = name;
            in_play.country.league_cup = contest.is_none();
        }
        others[rank] = true;
    }
    if !others[1]
        && let Some(contest) = slotting.components.state_contest(state)?
    {
        let name = contest_into_slot(
            state,
            (&mut *competition, &mut *tournament),
            &mut slotting.placing(),
            &contest,
            rng,
        )?;
        state.current_season_mut()?.cup_2 = name;
        others[1] = true;
    }
    in_play.quaternary = european(state, (&mut *competition, &mut *tournament), slotting, rng)?;
    if let CompetitionRef::League(league) = primary
        && let Some(link) = slot4_link(world, league, division)
    {
        into_slot(
            state,
            (competition, tournament),
            &mut slotting.placing(),
            (
                CareerSlot::Diy,
                Placed {
                    competition: CompetitionRef::Playoff(link.playoff),
                    contest: None,
                    division: 0,
                    keep: false,
                    selected: false,
                },
            ),
            rng,
        )?;
        in_play.country.playoff = Some(link.playoff);
    }
    Ok((in_play, others))
}

/// A season game's competitions into the slots (`InitNewSeason`'s): the table's first the
/// league's slot's, of division `division`, its teams the selection's; past the division's mark
/// the next two, when the world says the club plays them, the cups' and the league cup's. No
/// slot's states kept. Whether the cups' and the league cup's slots are in play.
///
/// # Errors
///
/// [`NewSeasonError`]'s: the state is left part changed, as upstream's halts leave it.
pub(super) fn set_season_slots<F: TeamFiles, S: Fn(u8) -> Option<u8>, N: Fn(u8) -> bool>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    slotting: &mut Slotting<'_, '_, '_, F, S, N>,
    (entries, division): (&[Entry], u16),
    rng: &mut Rng,
) -> Result<[bool; 2], NewSeasonError> {
    let (competition, tournament) = playing;
    let world = slotting.world.world;
    let entry = |at: usize| entries.get(at).copied().unwrap_or(Entry::Empty);
    let (primary, contest) = placed_of(world, entry(0))?;
    into_slot(
        state,
        (&mut *competition, &mut *tournament),
        &mut slotting.placing(),
        (
            CareerSlot::Primary,
            Placed {
                competition: primary,
                contest,
                division,
                keep: false,
                selected: true,
            },
        ),
        rng,
    )?;
    let mut others = [false; 2];
    for (rank, slot) in [CareerSlot::Secondary, CareerSlot::Tertiary]
        .into_iter()
        .enumerate()
    {
        let at = FIRST_CUP + rank;
        if entry(at) == Entry::End {
            break;
        }
        let (other, contest) = placed_of(world, entry(at))?;
        if !slotting.components.plays(state, other)? {
            continue;
        }
        into_slot(
            state,
            (&mut *competition, &mut *tournament),
            &mut slotting.placing(),
            (
                slot,
                Placed {
                    competition: other,
                    contest,
                    division: 0,
                    keep: false,
                    selected: false,
                },
            ),
            rng,
        )?;
        others[rank] = true;
    }
    Ok(others)
}

/// The competition the table's first entry is (the league's slot's), none.
pub(super) fn primary(world: &openswos_world::World, entries: &[Entry]) -> Option<CompetitionRef> {
    entries
        .first()
        .and_then(|&entry| placed_of(world, entry).ok())
        .map(|(competition, _)| competition)
}

/// The competition of a table's entry and its career contest: a record's, a contest copy's;
/// none for a mark, the end or none (upstream reads a competition there).
pub(super) fn placed_of(
    world: &openswos_world::World,
    entry: Entry,
) -> Result<(CompetitionRef, Option<usize>), NewSeasonError> {
    match entry {
        Entry::Record(competition) => Ok((competition, None)),
        Entry::Contest(contest) => {
            let competition = world
                .career()
                .get(contest)
                .and_then(|copy| copy.competition)
                .ok_or(NewSeasonError::Record)?;
            Ok((competition, Some(contest)))
        }
        Entry::Division | Entry::End | Entry::Empty => Err(NewSeasonError::Record),
    }
}

/// The European cups' slot (`InitializeNewSeason`'s): a world's tie of the club's first (its
/// qualifying tie, another confederation's: [`select_built`]), else the first European cup that
/// holds the club, of index 0 to 2, else the Copa's (index 3) ([`select_european`]); the contest
/// it plays.
fn european<F: TeamFiles, S: Fn(u8) -> Option<u8>, N: Fn(u8) -> bool>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    slotting: &mut Slotting<'_, '_, '_, F, S, N>,
    rng: &mut Rng,
) -> Result<Option<Quaternary>, NewSeasonError> {
    let (competition, tournament) = playing;
    if let Some((built, index)) = slotting.components.season_tie(state)?
        && select_built(
            state,
            (&mut *competition, &mut *tournament),
            &mut slotting.placing(),
            (&built, index),
            rng,
        )?
    {
        return Ok(Some(Quaternary::Built));
    }
    let world = slotting.world.world;
    let cups = european_contests(world)?;
    for (index, &contest) in cups.iter().enumerate() {
        let index = u16::try_from(index).expect("three cups");
        if select_european(
            state,
            (&mut *competition, &mut *tournament),
            &mut slotting.placing(),
            (contest, index),
            rng,
        )? {
            return Ok(Some(Quaternary::Contest(contest)));
        }
    }
    if let Some((copa, _)) = world.copa()
        && select_european(
            state,
            (competition, tournament),
            &mut slotting.placing(),
            (copa, COPA_INDEX),
            rng,
        )?
    {
        return Ok(Some(Quaternary::Contest(copa)));
    }
    Ok(None)
}

/// The career contests of the world's European cups, in their order (the slot's indices 0 to 2:
/// `_euroCupCopy`, `_cupWinnersCupCopy`, `_uefaCupCopy`).
///
/// # Errors
///
/// [`NewSeasonError::Record`] for a cup of no career contest.
pub(crate) fn european_contests(world: &World) -> Result<Vec<usize>, NewSeasonError> {
    world
        .season_end()
        .european
        .iter()
        .flat_map(|european| european.cups.iter())
        .map(|id| world.career_contest(id).ok_or(NewSeasonError::Record))
        .collect()
}

/// A contest a world's component built into the European cups' slot when the club is among its
/// clubs (`Career_SelectEuroCupSlotIfTeamParticipates` over a record of the component's, as many
/// clubs as its record counts: a tie's, a group stage's first stage's, a knockout's): its states
/// kept about it, its name the season's row's third, the slot's index `index`. A record written
/// over a world's takes its clubs as its template's header does (listed, or drawn from its
/// file). Whether it was.
///
/// # Errors
///
/// [`NewSeasonError`]'s: [`NewSeasonError::Record`] for a record of more round rules than a
/// cup's holds.
pub(crate) fn select_built<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    placing: &mut Placing<'_, '_, '_, F, S>,
    (built, index): (&BuiltContest, u16),
    rng: &mut Rng,
) -> Result<bool, NewSeasonError> {
    let world = placing.world;
    let pitch = placing.pitch;
    let club = state.scalars.sel_team_number;
    let names = built.held_names();
    let listed = |teams: &[u16], count: i16| -> Vec<u16> {
        teams
            .iter()
            .copied()
            .take(usize::try_from(count).unwrap_or(0))
            .collect()
    };
    match built {
        BuiltContest::Cup(built) => {
            let cup = &built.cup;
            if !cup.teams.contains(&club) {
                return Ok(false);
            }
            let resolved =
                WorldKnockout::built(world, built).map_err(|_| NewSeasonError::Record)?;
            let start_of = resolved.start(pitch);
            let record = FromRecord {
                start: RecordStart::Cup(&start_of),
                spec: Spec::Listed(&cup.teams),
                comp_id: cup.comp_id,
            };
            built_into_slot(
                state,
                playing,
                placing,
                (&record, (start_of.name, &names), index),
                rng,
            )?;
        }
        BuiltContest::Tournament {
            record,
            template,
            name,
            short: _,
            continental,
            country,
        } => {
            let [count, ..] = record.stages;
            let count = i16::from(count.cast_signed());
            let seeds: Vec<u16> = record
                .seeds
                .iter()
                .map(|&seed| u16::from_be_bytes(seed))
                .collect();
            let teams = listed(&seeds, count);
            if !teams.contains(&club) {
                return Ok(false);
            }
            let mut resolved = WorldTournament::written_over(
                world,
                *template,
                record.clone(),
                (name.as_bytes(), *continental),
            );
            if let Some(country) = *country {
                resolved = resolved.with_country(world, country);
            }
            let start_of = resolved.start(pitch);
            let header = world.header(CompetitionRef::Tournament(*template));
            let file = country.unwrap_or_else(|| header.team_number.byte());
            let spec = if header.team_list_offset.byte() != 0 {
                Spec::Listed(&teams)
            } else {
                Spec::Tournament { file, teams: count }
            };
            let record = FromRecord {
                start: RecordStart::Tournament(&start_of),
                spec,
                comp_id: record.comp_id,
            };
            built_into_slot(
                state,
                playing,
                placing,
                (&record, (start_of.name, &names), index),
                rng,
            )?;
        }
        BuiltContest::Knockout {
            record,
            template,
            name,
            short: _,
            teams,
            continental,
        } => {
            let count = i16::from(record.teams);
            let teams = listed(teams, count);
            if !teams.contains(&club) {
                return Ok(false);
            }
            let resolved = WorldKnockout::written_over(
                world,
                *template,
                record.clone(),
                (name.as_bytes(), *continental),
            );
            let start_of = resolved.start(pitch);
            let header = world.header(CompetitionRef::Cup(*template));
            let file = header.team_number.byte();
            let spec = if header.team_list_offset.byte() != 0 {
                Spec::Listed(&teams)
            } else {
                Spec::Cup { file, teams: count }
            };
            let record = FromRecord {
                start: RecordStart::Cup(&start_of),
                spec,
                comp_id: record.comp_id,
            };
            built_into_slot(
                state,
                playing,
                placing,
                (&record, (start_of.name, &names), index),
                rng,
            )?;
        }
    }
    Ok(true)
}

/// `record` of names `names` set into the European cups' slot ([`set_slot`]), the slot's header
/// states kept about it, `name` the season's row's third, the slot's index `index`.
fn built_into_slot<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    placing: &mut Placing<'_, '_, '_, F, S>,
    (record, (name, names), index): (&FromRecord<'_>, (&[u8], &HeldNames), u16),
    rng: &mut Rng,
) -> Result<(), NewSeasonError> {
    let slot = CareerSlot::EuroCups;
    let states = slot.buffer(state)?.tournament();
    let kept = [
        states.slot_state_a(),
        states.slot_state_b(),
        states.slot_state_c(),
    ];
    set_slot(
        state,
        playing,
        &SlotStart {
            slot,
            record,
            names: Some(names),
            division: 0,
            selected: false,
            state_contest: false,
        },
        (&mut *placing.play, placing.game),
        rng,
    )?;
    let mut buffer = slot.buffer(state)?;
    buffer.set_slot_states(kept);
    slot.store(state, &buffer);
    state.current_season_mut()?.cup_3 = SaveString(name.to_vec());
    state.scalars.euro_cup_slot_index = index;
    Ok(())
}

/// A European contest's copy into the European cups' slot when the club is among its teams
/// (`Career_SelectEuroCupSlotIfTeamParticipates`, [`holds_club`]): its states kept about it, its
/// name the season's row's third, the slot's index `index`. Whether it was.
pub(crate) fn select_european<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    placing: &mut Placing<'_, '_, '_, F, S>,
    (contest, index): (usize, u16),
    rng: &mut Rng,
) -> Result<bool, NewSeasonError> {
    let world = placing.world;
    let competition = world
        .career()
        .get(contest)
        .and_then(|copy| copy.competition)
        .ok_or(NewSeasonError::Record)?;
    if !holds_club(state, world, (competition, contest))? {
        return Ok(false);
    }
    let name = into_slot(
        state,
        playing,
        placing,
        (
            CareerSlot::EuroCups,
            Placed {
                competition,
                contest: Some(contest),
                division: 0,
                keep: true,
                selected: false,
            },
        ),
        rng,
    )?;
    state.current_season_mut()?.cup_3 = name;
    state.scalars.euro_cup_slot_index = index;
    Ok(true)
}

/// The teams the career keeps for contest `contest`, a finals' qualifier's whose count the
/// world's season end names (`counted`), none for another: upstream's copy's division byte,
/// which the season's draw sets (`setupWorldCupQualifyingGroups`: the hosts counted) and its
/// slot's start reads (`Career_InitCompetitionTeamSelectionFromTableEntrySpec`), as the season's
/// end does.
///
/// # Errors
///
/// [`NewSeasonError::Entries`] for a count past the career's.
fn kept_teams(
    world: &World,
    state: &CareerState,
    contest: usize,
) -> Result<Option<i8>, NewSeasonError> {
    let end = world.season_end();
    let counted = [&end.championship, &end.world_cup]
        .into_iter()
        .flatten()
        .flat_map(|finals| &finals.qualifiers)
        .filter(|qualifier| world.career_contest(&qualifier.competition) == Some(contest))
        .find_map(|qualifier| qualifier.counted);
    counted
        .map(|counted| {
            let counted = usize::from(counted);
            state
                .contests
                .dynamic
                .get(counted)
                .map(|&teams| teams.cast_signed())
                .ok_or(NewSeasonError::Entries(counted))
        })
        .transpose()
}

/// Whether a contest's copy holds the club among its teams (`Career_TeamInEuroCup`): its list's
/// first as many as its record counts (a cup's teams, a tournament's first round's, a league's
/// first division's; a signed byte), the club's number one of them.
fn holds_club(
    state: &CareerState,
    world: &openswos_world::World,
    (competition, contest): (CompetitionRef, usize),
) -> Result<bool, NewSeasonError> {
    let teams = match competition {
        CompetitionRef::Cup(cup) => world.cup(cup).record.teams.byte(),
        CompetitionRef::Tournament(tournament) => world
            .tournament(tournament)
            .record
            .rounds
            .first()
            .map_or(0, |round| round.team_count.byte()),
        CompetitionRef::League(league) => world
            .league(league)
            .record
            .divisions
            .first()
            .map_or(0, |division| division.teams.byte()),
        CompetitionRef::Playoff(_) => return Err(NewSeasonError::Record),
    };
    let count = usize::try_from(teams.cast_signed()).unwrap_or(0);
    let list = state
        .contests
        .team_lists
        .get(contest)
        .map_or(&[][..], Vec::as_slice);
    let (pairs, _) = list.as_chunks::<2>();
    let club: TeamBytes = state.scalars.sel_team_number.to_be_bytes();
    Ok(pairs.iter().take(count).any(|&pair| pair == club))
}

/// `placed` set into `slot` ([`set_slot`]), the slot's header states kept about it (but the
/// play-offs'): its
/// record's start resolved (a division's, a knockout's, a tournament's; a contest's copy's
/// tournament seeded by its list), its teams by its list (a copy's, as many as it counts) when
/// its record lists them, else its file's. The name its start gives (upstream's `namePtr`).
/// The career club's state contest `contest` set into the league cup's slot (upstream
/// `States_SlotContest`'s record through `Career_SetCurrentCompetitionSlot(st, 2, 0, 0)`): its
/// clubs as listed, the slot's header states kept about it. Its name.
fn contest_into_slot<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    placing: &mut Placing<'_, '_, '_, F, S>,
    contest: &ContestSlot,
    rng: &mut Rng,
) -> Result<SaveString, NewSeasonError> {
    let slot = CareerSlot::Tertiary;
    let states = slot.buffer(state)?.tournament();
    let kept = [
        states.slot_state_a(),
        states.slot_state_b(),
        states.slot_state_c(),
    ];
    let start_of = contest.tournament.start(placing.pitch);
    let record = contest.tournament.record();
    let [teams, ..] = record.stages;
    let teams = i16::from(teams.cast_signed());
    let listed: Vec<u16> = contest
        .teams
        .iter()
        .copied()
        .take(usize::try_from(teams).unwrap_or(0))
        .collect();
    let spec = if contest.listed {
        Spec::Listed(&listed)
    } else {
        Spec::Tournament {
            file: contest.file,
            teams,
        }
    };
    set_slot(
        state,
        playing,
        &SlotStart {
            slot,
            record: &FromRecord {
                start: RecordStart::Tournament(&start_of),
                spec,
                comp_id: record.comp_id,
            },
            names: Some(&contest.names),
            division: 0,
            selected: false,
            state_contest: true,
        },
        (&mut *placing.play, placing.game),
        rng,
    )?;
    let mut buffer = slot.buffer(state)?;
    buffer.set_slot_states(kept);
    slot.store(state, &buffer);
    Ok(SaveString(start_of.name.to_vec()))
}

/// The teams record `competition` lists, as their words (a knockout's, a tournament's).
fn record_seeds(world: &World, competition: CompetitionRef) -> Vec<u16> {
    let seeds = match competition {
        CompetitionRef::Cup(cup) => world.cup(cup).seeds.as_slice(),
        CompetitionRef::Tournament(tournament) => world.tournament(tournament).seeds.as_slice(),
        CompetitionRef::League(_) | CompetitionRef::Playoff(_) => &[],
    };
    seeds
        .iter()
        .map(|team| u16::from_be_bytes([team.file.0, team.ordinal.0]))
        .collect()
}

fn into_slot<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    placing: &mut Placing<'_, '_, '_, F, S>,
    (slot, placed): (CareerSlot, Placed),
    rng: &mut Rng,
) -> Result<SaveString, NewSeasonError> {
    let world = placing.world;
    let pitch = placing.pitch;
    let header = world.header(placed.competition);
    let source = if placed.contest.is_some() {
        Source::CareerCopy
    } else {
        Source::Record
    };
    let listed = header.team_list_offset.byte() != 0;
    let file = header.team_number.byte();
    let comp_id = header.comp_id.byte();
    let list: Vec<u16> = match placed.contest {
        Some(contest) => state
            .contests
            .team_lists
            .get(contest)
            .map(|list| {
                let (pairs, _) = list.as_chunks::<2>();
                pairs.iter().map(|&pair| u16::from_be_bytes(pair)).collect()
            })
            .unwrap_or_default(),
        None => record_seeds(world, placed.competition),
    };
    // A world's cup's record lists this season's clubs (`WorldCups_Entrants`).
    let entered = match (placed.contest, placed.competition) {
        (None, CompetitionRef::Cup(cup)) if listed => enter_world_cup(world, state, cup)
            .map_err(|error| NewSeasonError::from(WorldStartError::from(error)))?,
        (Some(_) | None, _) => None,
    };
    let states = slot.buffer(state)?.tournament();
    let kept = [
        states.slot_state_a(),
        states.slot_state_b(),
        states.slot_state_c(),
    ];
    // A national coach's tour's copy: its name the region's the season drew.
    let tour = state.world.session.tour.as_ref();
    let tour_name = tour
        .filter(|tour| placed.contest == Some(usize::from(tour.contest)))
        .map(|tour| tour.name.clone());
    let names = HeldNames::of_copy(world.names(placed.competition), tour_name.as_deref());
    let mut start = |record: &FromRecord<'_>,
                     state: &mut CareerState,
                     playing: (&mut RunningCompetition, &mut TournamentState),
                     rng: &mut Rng|
     -> Result<(), NewSeasonError> {
        set_slot(
            state,
            playing,
            &SlotStart {
                slot,
                record,
                names: names.as_ref(),
                division: placed.division,
                selected: placed.selected,
                state_contest: false,
            },
            (&mut *placing.play, placing.game),
            rng,
        )?;
        Ok(())
    };
    let taken = |count: i16| -> Vec<u16> {
        list.iter()
            .copied()
            .take(usize::try_from(count).unwrap_or(0))
            .collect()
    };
    let name = match (header.kind, placed.competition) {
        (_, CompetitionRef::Playoff(_)) | (CompetitionType::Cup, _) => {
            let resolved = WorldKnockout::resolve(world, placed.competition, source)
                .map_err(|_| NewSeasonError::Record)?;
            let start_of = resolved.start(pitch);
            let teams = i16::from(start_of.record.teams);
            let listed_teams = taken(teams);
            let spec = match &entered {
                Some((cup, clubs)) => Spec::WorldCup { clubs, cup },
                None if listed => Spec::Listed(&listed_teams),
                None => Spec::Cup { file, teams },
            };
            start(
                &FromRecord {
                    start: RecordStart::Cup(&start_of),
                    spec,
                    comp_id,
                },
                state,
                playing,
                rng,
            )?;
            start_of.name.to_vec()
        }
        (CompetitionType::Tournament, _) => {
            let seeds: Vec<TeamBytes> = list.iter().map(|team| team.to_be_bytes()).collect();
            let mut resolved = WorldTournament::resolve(world, placed.competition, source)
                .map_err(|_| NewSeasonError::Record)?;
            if placed.contest.is_some() {
                resolved = resolved.with_seeds(&seeds);
            }
            let start_of = resolved.start(pitch);
            let teams = match placed.competition {
                CompetitionRef::Tournament(tournament) => world
                    .tournament(tournament)
                    .record
                    .rounds
                    .first()
                    .map_or(0, |round| round.team_count.byte().cast_signed()),
                CompetitionRef::League(_) | CompetitionRef::Cup(_) | CompetitionRef::Playoff(_) => {
                    0
                }
            };
            let listed_teams = taken(i16::from(teams));
            let spec = if listed {
                Spec::Listed(&listed_teams)
            } else {
                Spec::Tournament {
                    file,
                    teams: i16::from(teams),
                }
            };
            start(
                &FromRecord {
                    start: RecordStart::Tournament(&start_of),
                    spec,
                    comp_id,
                },
                state,
                playing,
                rng,
            )?;
            start_of.name.to_vec()
        }
        (CompetitionType::League, _) => {
            let division = usize::from(placed.division);
            let mut resolved = WorldDivision::resolve(world, placed.competition, source, division)
                .map_err(|_| NewSeasonError::Record)?;
            // A world's national cycle's group: its copy's rules the fill's.
            let filled = placed
                .contest
                .and_then(|contest| state.world.session.national_groups.get(&contest));
            if let Some(&rules) = filled {
                resolved = resolved.with_group(rules);
            } else if let Some(contest) = placed.contest
                && let Some(teams) = kept_teams(world, state, contest)?
            {
                resolved = resolved.with_teams(teams);
            }
            if let Some(name) = tour_name {
                resolved = resolved.with_name(name);
            }
            let start_of = resolved.start(pitch);
            let [teams, ..] = start_of
                .record
                .divisions
                .get(division)
                .copied()
                .unwrap_or_default();
            let listed_teams = taken(i16::from(teams));
            let [division_byte, _] = placed.division.to_le_bytes();
            let spec = if listed {
                Spec::Listed(&listed_teams)
            } else {
                Spec::Division {
                    file,
                    division: division_byte,
                    teams: i16::from(teams),
                }
            };
            start(
                &FromRecord {
                    start: RecordStart::Division(&start_of),
                    spec,
                    comp_id,
                },
                state,
                playing,
                rng,
            )?;
            start_of.name.unwrap_or_default().to_vec()
        }
    };
    if placed.keep {
        let mut buffer = slot.buffer(state)?;
        buffer.set_slot_states(kept);
        slot.store(state, &buffer);
    }
    Ok(SaveString(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::career;
    use openswos_competitions_json_resource::SymbolId;
    use openswos_world::World;
    use openswos_world::fixture::package;
    use openswos_world_rules_resource::{FinalsQualifier, FinalsQualifying};

    /// The fixture world's Cup Winners' Cup's contest, its record's teams.
    fn cup_winners(world: &World) -> (CompetitionRef, usize, usize) {
        let contest = world
            .career()
            .iter()
            .position(|copy| {
                copy.competition
                    .is_some_and(|competition| matches!(competition, CompetitionRef::Cup(_)))
            })
            .expect("a cup's contest");
        let competition = world.career()[contest].competition.expect("its cup");
        let CompetitionRef::Cup(cup) = competition else {
            panic!("a cup");
        };
        let teams = usize::from(world.cup(cup).record.teams.byte());
        (competition, contest, teams)
    }

    #[test]
    fn a_copy_holds_the_club_among_the_teams_it_counts() {
        let world = World::from_package(&package()).expect("a valid world");
        let (competition, contest, teams) = cup_winners(&world);
        assert!(teams > 1, "a cup of teams");
        let mut state = career();
        let club = state.scalars.sel_team_number.to_be_bytes();
        state.contests.team_lists = vec![Vec::new(); contest + 1].into();
        let mut list = vec![0; (teams + 1) * 2];
        list[(teams - 1) * 2..teams * 2].copy_from_slice(&club);
        state.contests.team_lists[contest] = list;
        assert_eq!(
            holds_club(&state, &world, (competition, contest)),
            Ok(true),
            "the last it counts"
        );
        let mut list = vec![0; (teams + 1) * 2];
        list[teams * 2..].copy_from_slice(&club);
        state.contests.team_lists[contest] = list;
        assert_eq!(
            holds_club(&state, &world, (competition, contest)),
            Ok(false),
            "past those it counts"
        );
    }

    #[test]
    fn a_qualifier_s_teams_are_those_the_career_keeps() {
        let id = |name: &str| SymbolId(name.to_owned());
        let mut package = package();
        let season = package.rules.season.as_mut().expect("the season");
        season.end.world_cup = Some(FinalsQualifying {
            file: None,
            finals: id("_euroCup"),
            qualifiers: vec![FinalsQualifier {
                competition: id("_friendly"),
                places: 2,
                counted: Some(1),
            }],
        });
        let world = World::from_package(&package).expect("a valid world");
        let (finals, qualifier) = (0, 1);
        assert_eq!(world.career_contest(&id("_friendly")), Some(qualifier));
        let mut state = career();
        state.contests.dynamic = [6, 4];
        assert_eq!(
            kept_teams(&world, &state, qualifier),
            Ok(Some(4)),
            "the hosts counted"
        );
        assert_eq!(kept_teams(&world, &state, finals), Ok(None), "its record's");
        let plain = World::from_package(&self::package()).expect("a valid world");
        assert_eq!(
            kept_teams(&plain, &state, qualifier),
            Ok(None),
            "none counted"
        );
    }

    #[test]
    fn a_club_s_table_is_its_league_the_mark_its_cups_the_end() {
        let world = World::from_package(&package()).expect("a valid world");
        let state = career();
        let england = world
            .country_tables()
            .iter()
            .find(|table| table.number.0 == 8)
            .expect("England's table");
        let TableContent::Own { leagues, cups, .. } = &england.content else {
            panic!("its own");
        };
        let mut expected = vec![
            Entry::Record(CompetitionRef::League(leagues[0])),
            Entry::Division,
        ];
        expected.extend(
            cups.iter()
                .map(|&cup| Entry::Record(CompetitionRef::Cup(cup))),
        );
        expected.push(Entry::End);
        assert_eq!(table(&state, &world, 8), expected);
        assert_eq!(
            table(&state, &world, 200),
            vec![Entry::Empty],
            "no table of its own"
        );
        assert_eq!(
            placed_of(&world, Entry::Division),
            Err(NewSeasonError::Record)
        );
    }
}
