//! A loaded career's slots (docs/PLAN.md M7 #9d; upstream src/career_init.c
//! `RebuildPointersAfterLoad`, `Rebuild_CompetitionSlotPointers`, `Career_TeamInLoadedEuroSlot`;
//! src/diy_competition.c `DIY_RestoreLeagueQualifiersAfterLoad`): the league's slot under way,
//! its qualifiers again once it has a result (the save holds none), the competitions in play
//! derived from the career's table as the season's start chose them, without starting any.
//!
//! What upstream's rebuild does to its own pointers (the slots' table, the slots' and the stage
//! snapshots' name pointers, the contests' copies' name tables, the strings' offsets) has no
//! counterpart here: a slot's name pointer bytes are the saving build's, as the save holds them.

use openswos_competition::codes::Activity;
use thiserror::Error;

use super::slots::{COPA_INDEX, Entry, FIRST_CUP, placed_of, table};
use crate::euro_slot::BuiltContest;
use crate::from_record::{Held, RecordPlay};
use crate::national_season::{NationalSeasonError, NationalWorld, restore_pick_list};
use crate::play_offs::slot4_link;
use crate::retired_rows::{HeldNames, SlotNames};
#[cfg(doc)]
use crate::save::SavedPicks;
use crate::season_end::{InPlay, Quaternary};
use crate::slots::{CareerSlot, SlotError};
use crate::state::{CareerState, NONE};
use crate::team_file::TeamFiles;
use crate::world_load::WorldLoadError;
use openswos_competition::league::{LeagueRules, PlayError, update_qualifiers};
use openswos_competition::running::RunningCompetition;
use openswos_competition::slot::SlotBuffer;
use openswos_competition::slot_cups::{LeagueCupHolder, PlayOffsHolder, SlotHolders};
use openswos_competition::tournament::TournamentState;
use openswos_competitions_json_resource::CompetitionType;
use openswos_rng::Rng;
use openswos_world::{CompetitionRef, World};

/// The European cups' slot's indices (`_euroCupSlotIndex`): the European cups' (0 to 2), the
/// Copa's, a world's ties' (4 to 9: its qualifying ties, another confederation's cups, its group
/// contest).
const EUROPEAN_CUPS: std::ops::Range<u16> = 0..3;

/// See [`EUROPEAN_CUPS`].
const WORLD_TIES: std::ops::RangeInclusive<u16> = 4..=9;

/// A world's components of a loaded career's slots (src/world_cups.c, src/states.c,
/// src/world_playoff.c, src/world_cupd.c, src/world_supercup.c, src/uefa_qual.c,
/// src/conti_season.c): none in a world without them ([`NoLoadComponents`]).
pub trait LoadComponents {
    /// Whether the club plays the cup `competition` this season (`WorldCups_Plays`).
    ///
    /// # Errors
    ///
    /// [`LoadError`] for a cup's clubs past its data.
    fn plays(
        &mut self,
        state: &CareerState,
        competition: CompetitionRef,
    ) -> Result<bool, LoadError>;
    /// The names of the career club's state contest when the league cup's slot holds it, a
    /// world's state championship's (`States_RestoreContest`, the slot's contest the state
    /// contests'); none when it holds none.
    ///
    /// # Errors
    ///
    /// [`LoadError`] for a template of no tournament's record.
    fn state_contest(&mut self, state: &CareerState) -> Result<Option<HeldNames>, LoadError>;
    /// A world's slots under way restored (`WorldPlayoff_RestoreSlot`, `CupD_RestoreSlot`,
    /// `SuperCup_RestoreSlot`, `Ic2026_RestoreSlot`): the session's slots' holders.
    ///
    /// # Errors
    ///
    /// [`LoadError`] for a calendar read past its cache.
    fn restore_slots(&mut self, state: &mut CareerState) -> Result<(), LoadError>;
    /// The contest a world's tie of the European cups' slot's index `index` plays, its
    /// component's own (`UefaQual_RestoreTie`, `Conti_RestoreTie`, `WorldPlayoff_GroupsRecord`),
    /// none.
    ///
    /// # Errors
    ///
    /// [`LoadError`] for templates of no records.
    fn restore_tie(
        &mut self,
        state: &mut CareerState,
        index: u16,
    ) -> Result<Option<BuiltContest>, LoadError>;
}

/// A world without components of a loaded career's slots (World 1996-97): every cup played.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoLoadComponents;

impl LoadComponents for NoLoadComponents {
    fn plays(&mut self, _: &CareerState, _: CompetitionRef) -> Result<bool, LoadError> {
        Ok(true)
    }

    fn state_contest(&mut self, _: &CareerState) -> Result<Option<HeldNames>, LoadError> {
        Ok(None)
    }

    fn restore_slots(&mut self, _: &mut CareerState) -> Result<(), LoadError> {
        Ok(())
    }

    fn restore_tie(
        &mut self,
        _: &mut CareerState,
        _: u16,
    ) -> Result<Option<BuiltContest>, LoadError> {
        Ok(None)
    }
}

/// A loaded career's competitions in play, and whether the cups' and the league cup's slots
/// are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Loaded {
    /// The competitions in play.
    pub in_play: InPlay,
    /// Whether the cups' slot and the league cup's are in play.
    pub cups: [bool; 2],
}

impl Loaded {
    /// These competitions, a season's start's or a load's, as `state`'s season plays them now:
    /// the contest of the European cups' slot the one a world's season has moved it on to
    /// since, the league cup's slot in play once a world's cup has joined it (the session's,
    /// upstream's `_quaternaryCompetitionPtr` and `_tertiaryCompetitionPtr`).
    #[must_use]
    pub fn now(mut self, state: &CareerState) -> Self {
        let session = &state.world.session;
        self.in_play.quaternary = session.quaternary;
        self.cups[1] = session.holders.league_cup != LeagueCupHolder::Empty;
        self
    }
}

/// Why a loaded career's slots cannot be derived as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LoadError {
    /// A slot of the state's.
    #[error(transparent)]
    Slot(#[from] SlotError),
    /// The league's qualifiers.
    #[error(transparent)]
    Play(#[from] PlayError),
    /// A table's entry of no competition where upstream reads one (a mark), or a career
    /// contest of no record.
    #[error("a table's entry of no competition")]
    Record,
    /// A slot's team read past its image (upstream reads the memory past it).
    #[error("a slot's team past its image")]
    Past,
    /// A world's component.
    #[error(transparent)]
    World(Box<WorldLoadError>),
    /// A national coach's pick list restored.
    #[error(transparent)]
    Picks(#[from] NationalSeasonError),
}

impl From<WorldLoadError> for LoadError {
    fn from(error: WorldLoadError) -> Self {
        Self::World(Box::new(error))
    }
}

/// A loaded career's slots (`RebuildPointersAfterLoad`'s): the league's slot loaded into the
/// competition under way and the tournament's state; a league with a result its qualifiers again
/// ([`restore_qualifiers`]), the slot stored back; the competitions in play ([`in_play`]). The
/// club's country is `country` when the career has no club (the save's `primary_country_code`).
/// A national coach's save that keeps no pick list ([`SavedPicks::Lost`]) has it restored
/// before ([`restore_pick_list`] on `lost`'s national world and first generator, as
/// `Rebuild_CompetitionSlotPointers` restores it).
///
/// # Errors
///
/// [`LoadError`]'s; the state is left part changed.
pub fn after_load<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    (world, country): (&World, u8),
    play: &RecordPlay<'_, F, S>,
    components: &mut dyn LoadComponents,
    lost: Option<(&NationalWorld<'_>, &mut Rng)>,
) -> Result<Loaded, LoadError> {
    let mut primary = CareerSlot::Primary.buffer(state)?;
    primary.load(competition, tournament);
    if restore_qualifiers(state, (competition, tournament), play)? {
        primary.store(competition, tournament);
        CareerSlot::Primary.store(state, &primary);
    }
    if let Some((national, rng)) = lost
        && state.scalars.is_national_selector != 0
    {
        restore_pick_list(state, national, rng)?;
    }
    in_play(state, (world, country), components)
}

/// The league under way's qualifiers again (`DIY_RestoreLeagueQualifiersAfterLoad`): a league
/// (not a tournament's stage: `minSubstitutes` none) any of whose rows has played, its qualifiers
/// updated (its table sorted, its teams' names the career's); whether they were.
///
/// # Errors
///
/// [`LoadError::Play`] when the table cannot be sorted or a qualifier read.
pub(crate) fn restore_qualifiers<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &CareerState,
    (competition, tournament): (&mut RunningCompetition, &TournamentState),
    play: &RecordPlay<'_, F, S>,
) -> Result<bool, LoadError> {
    if competition.kind() != Some(CompetitionType::League) || competition.min_substitutes() != 0 {
        return Ok(false);
    }
    let teams = usize::from(competition.num_teams().cast_unsigned());
    let mut played = false;
    for place in 0..teams {
        if !RunningCompetition::has_team_entry(place) {
            return Err(LoadError::Past);
        }
        let offset = usize::from(competition.team_entry_offset(place));
        if competition.played_at(offset).ok_or(LoadError::Past)? != 0 {
            played = true;
            break;
        }
    }
    if !played {
        return Ok(false);
    }
    let schedule = (play.schedule)(competition);
    let rules = LeagueRules {
        schedule: schedule.as_ref(),
        splits: play.splits,
        phases: play.phases,
    };
    let held = Held::new(state, false, play.phases);
    update_qualifiers(competition, tournament, &rules, &held)?;
    Ok(true)
}

/// A loaded career's competitions in play (`Rebuild_CompetitionSlotPointers`), as the season's
/// start chose them without starting any: the season's table (a national coach's pick list, a
/// club coach's country's: the club's, else `country`'s); none of a country without one
/// (upstream keeps its pointers as they were). Its first the league's slot's; past the division's
/// mark the cups' and the league cup's, unless the table ends, when the world says the club
/// plays them; a world's state championship's in the league cup's slot; the play-offs' of the
/// league's division; a world's slots restored; the European cups' slot's contest by its index
/// when the slot is active, the season's row names its cup, the slot's type is the contest's and
/// the club is among its teams ([`holds_club`]).
///
/// # Errors
///
/// [`LoadError`]'s.
pub fn in_play(
    state: &mut CareerState,
    (world, country): (&World, u8),
    components: &mut dyn LoadComponents,
) -> Result<Loaded, LoadError> {
    let scalars = &state.scalars;
    let club = scalars.sel_team_number;
    let country = if club == NONE {
        country
    } else {
        club.to_be_bytes()[0]
    };
    let entries = table(state, world, country);
    let entry = |at: usize| entries.get(at).copied().unwrap_or(Entry::Empty);
    let mut loaded = Loaded::default();
    if entries == [Entry::Empty] {
        return Ok(loaded);
    }
    let held = |competition: CompetitionRef| HeldNames::of_table(world.names(competition));
    let mut names = SlotNames::default();
    let primary = competition_of(world, entry(0))?;
    if let Some((competition, contest)) = primary {
        names[usize::from(CareerSlot::Primary.index())] = held(competition);
        match contest {
            Some(contest) => loaded.in_play.primary = Some(contest),
            None => loaded.in_play.country.league = true,
        }
    }
    let mut others = [None; 2];
    if entry(FIRST_CUP) != Entry::End {
        others[0] = competition_of(world, entry(FIRST_CUP))?;
        if entry(FIRST_CUP + 1) != Entry::End {
            others[1] = competition_of(world, entry(FIRST_CUP + 1))?;
        }
    }
    for (rank, other) in others.into_iter().enumerate() {
        let Some((competition, contest)) = other else {
            continue;
        };
        if !components.plays(state, competition)? {
            continue;
        }
        names[usize::from(CareerSlot::Secondary.index()) + rank] = held(competition);
        loaded.cups[rank] = true;
        if rank == 0 {
            loaded.in_play.country.cup = contest.is_none();
        } else {
            loaded.in_play.country.league_cup = contest.is_none();
        }
    }
    if !loaded.cups[1]
        && let Some(contest) = components.state_contest(state)?
    {
        names[usize::from(CareerSlot::Tertiary.index())] = Some(contest);
        loaded.cups[1] = true;
    }
    if let Some((CompetitionRef::League(league), _)) = primary
        && let Some(link) = slot4_link(world, league, scalars.current_division_index)
    {
        loaded.in_play.country.playoff = Some(link.playoff);
        names[usize::from(CareerSlot::Diy.index())] = held(CompetitionRef::Playoff(link.playoff));
    }
    let session = &mut state.world.session;
    session.slot_names = names;
    session.holders = SlotHolders {
        play_offs: if loaded.in_play.country.playoff.is_some() {
            PlayOffsHolder::Other
        } else {
            PlayOffsHolder::Empty
        },
        league_cup: if loaded.cups[1] {
            LeagueCupHolder::Other
        } else {
            LeagueCupHolder::Empty
        },
    };
    components.restore_slots(state)?;
    if state.world.session.holders.league_cup != LeagueCupHolder::Empty {
        loaded.cups[1] = true;
    }
    let (quaternary, held) = european(state, world, components)?.unzip();
    loaded.in_play.quaternary = quaternary;
    let session = &mut state.world.session;
    session.quaternary = quaternary;
    session.slot_names[usize::from(CareerSlot::EuroCups.index())] = held.flatten();
    Ok(loaded)
}

/// The competition of a table's entry and its career contest; none for none (a null pointer).
fn competition_of(
    world: &World,
    entry: Entry,
) -> Result<Option<(CompetitionRef, Option<usize>)>, LoadError> {
    match entry {
        Entry::Empty => Ok(None),
        Entry::Record(_) | Entry::Contest(_) | Entry::Division | Entry::End => {
            placed_of(world, entry)
                .map(Some)
                .map_err(|_| LoadError::Record)
        }
    }
}

/// The European cups' slot's contest (`Rebuild_CompetitionSlotPointers`' slot 3) and its
/// record's names: its index's (the European cups', the Copa's, a world's tie's), when the slot
/// is active, the season's row names its cup (`strPtr3`), the slot's type is the contest's
/// record's and the club is among the slot's teams; none.
fn european(
    state: &mut CareerState,
    world: &World,
    components: &mut dyn LoadComponents,
) -> Result<Option<(Quaternary, Option<HeldNames>)>, LoadError> {
    let index = state.scalars.euro_cup_slot_index;
    let copy = |contest: usize| -> Result<Found, LoadError> {
        let competition = world
            .career()
            .get(contest)
            .and_then(|copy| copy.competition)
            .ok_or(LoadError::Record)?;
        Ok((
            kind_of(competition),
            Quaternary::Contest(contest),
            HeldNames::of_table(world.names(competition)),
        ))
    };
    let contest = if EUROPEAN_CUPS.contains(&index) {
        world
            .season_end()
            .european
            .iter()
            .flat_map(|european| european.cups.iter())
            .nth(usize::from(index))
            .and_then(|id| world.career_contest(id))
            .map(copy)
            .transpose()?
    } else if index == COPA_INDEX {
        world.copa().map(|(contest, _)| copy(contest)).transpose()?
    } else if WORLD_TIES.contains(&index) {
        components.restore_tie(state, index)?.map(|built| {
            (
                built_kind(&built),
                Quaternary::Built,
                Some(built.held_names()),
            )
        })
    } else {
        None
    };
    let Some((kind, quaternary, names)) = contest else {
        return Ok(None);
    };
    let slot = CareerSlot::EuroCups.buffer(state)?;
    let in_play = slot.competition().kind() == Some(kind) && played_this_season(state, &slot)?;
    Ok(in_play.then_some((quaternary, names)))
}

/// Whether the European cups' slot `slot` holds a contest of this season's the club is in: it
/// is active, the season's row names its cup (`strPtr3`), the club is among its teams.
///
/// # Errors
///
/// [`LoadError::Past`] for a team read past the slot's image.
pub(super) fn played_this_season(
    state: &CareerState,
    slot: &SlotBuffer,
) -> Result<bool, LoadError> {
    let named = state
        .current_season()
        .is_ok_and(|row| row.cup_3.0.first().is_some_and(|&byte| byte != 0));
    Ok(slot.competition().activity() != Activity::Idle
        && named
        && holds_club(slot, state.scalars.sel_team_number)?)
}

/// A European contest found for the slot: its record's type, the contest, its record's names.
type Found = (CompetitionType, Quaternary, Option<HeldNames>);

/// A world's built contest's record's type: a knockout's a cup's, a tournament's its own.
const fn built_kind(built: &BuiltContest) -> CompetitionType {
    match built {
        BuiltContest::Cup(_) | BuiltContest::Knockout { .. } => CompetitionType::Cup,
        BuiltContest::Tournament { .. } => CompetitionType::Tournament,
    }
}

/// A competition's record's type: a league's, a cup's (a play-off's), a tournament's.
fn kind_of(competition: CompetitionRef) -> CompetitionType {
    match competition {
        CompetitionRef::League(_) => CompetitionType::League,
        CompetitionRef::Cup(_) | CompetitionRef::Playoff(_) => CompetitionType::Cup,
        CompetitionRef::Tournament(_) => CompetitionType::Tournament,
    }
}

/// Whether team `team` is among a loaded slot's teams (`Career_TeamInLoadedEuroSlot`): a
/// tournament's in its order (`teamIds` by `teamIndexOrder`), a cup's in its grid (`cupTeamIds`
/// by `teamGridPairings`), as many as the slot's competition counts; none of another type.
///
/// # Errors
///
/// [`LoadError::Past`] for a team read past the slot's image.
pub(crate) fn holds_club(slot: &SlotBuffer, team: u16) -> Result<bool, LoadError> {
    let view = slot.competition();
    let teams = usize::from(view.num_teams().cast_unsigned());
    let wanted = Some(team.to_be_bytes());
    match view.kind() {
        Some(CompetitionType::Tournament) => {
            let tournament = slot.tournament();
            for place in 0..teams {
                if !TournamentState::has_team_index(place) {
                    return Err(LoadError::Past);
                }
                let index = i16::from(tournament.team_index(place).cast_signed());
                let other = tournament.team_signed(index);
                if other.is_none() {
                    return Err(LoadError::Past);
                }
                if other == wanted {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Some(CompetitionType::Cup) => {
            for place in 0..teams {
                if !RunningCompetition::has_grid_pairing(place) {
                    return Err(LoadError::Past);
                }
                let index = i16::from(view.grid_pairing(place).cast_signed());
                let other = view.cup_team_signed(index);
                if other.is_none() {
                    return Err(LoadError::Past);
                }
                if other == wanted {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Some(CompetitionType::League) | None => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use openswos_save_json_resource::SaveString;

    use super::*;
    use crate::national_season::{DrawnContest, Friendlies, GROUPS, Groups, WorldCupQualifying};
    use crate::roster::tests::career;
    use crate::season_start::tests::with_play;
    use crate::state::CupPick;
    use openswos_career_save_resource::SeasonInformation;
    use openswos_competition::running::IMAGE_LEN;
    use openswos_competition::slot::SLOT_LEN;
    use openswos_competition::slot_cup::{BuiltCup, SlotCup};
    use openswos_competition::tournament::STATE_LEN;
    use openswos_world::fixture::package;

    /// The fixture's Albania (its league and its cup) and England (its league): a club of each.
    const ALBANIAN_CLUB: u16 = 0x0001;

    /// See [`ALBANIAN_CLUB`].
    const ENGLISH_CLUB: u16 = 0x0801;

    /// The fixture's career contests: the European Cup's copy (a tournament), the friendly's
    /// (a cup).
    const EURO_CUP: usize = 0;

    /// See [`EURO_CUP`].
    const FRIENDLY: usize = 1;

    /// A world's tie's index of the European cups' slot.
    const TIE: u16 = 4;

    /// Another team.
    const OTHER: u16 = 0x0802;

    /// The fixture's world.
    fn world() -> World {
        World::from_package(&package()).expect("a valid world")
    }

    /// A world's tie of the English club's.
    fn tie() -> BuiltContest {
        BuiltContest::Cup(BuiltCup {
            cup: SlotCup {
                comp_id: 239,
                team_number: -1,
                weeks: [0x31, 0x33],
                round_rules: vec![0x94],
                names: ["QUAL. CL".to_owned(), "Q CL".to_owned()],
                teams: vec![ENGLISH_CLUB, OTHER],
                continental: true,
            },
            substitutes: 0x35,
            away_goals: false,
        })
    }

    /// Components that play no cup, restore [`tie`] as the world's tie.
    struct Ties;

    impl LoadComponents for Ties {
        fn plays(&mut self, _: &CareerState, _: CompetitionRef) -> Result<bool, LoadError> {
            Ok(false)
        }

        fn state_contest(&mut self, _: &CareerState) -> Result<Option<HeldNames>, LoadError> {
            Ok(None)
        }

        fn restore_slots(&mut self, _: &mut CareerState) -> Result<(), LoadError> {
            Ok(())
        }

        fn restore_tie(
            &mut self,
            _: &mut CareerState,
            index: u16,
        ) -> Result<Option<BuiltContest>, LoadError> {
            Ok((index == TIE).then(tie))
        }
    }

    /// Components of a world whose state championship takes the league cup's slot: every cup
    /// played.
    struct StateContest;

    impl LoadComponents for StateContest {
        fn plays(&mut self, _: &CareerState, _: CompetitionRef) -> Result<bool, LoadError> {
            Ok(true)
        }

        fn state_contest(&mut self, _: &CareerState) -> Result<Option<HeldNames>, LoadError> {
            Ok(Some(HeldNames::of_pair("STATE", "ST.")))
        }

        fn restore_slots(&mut self, _: &mut CareerState) -> Result<(), LoadError> {
            Ok(())
        }

        fn restore_tie(
            &mut self,
            _: &mut CareerState,
            _: u16,
        ) -> Result<Option<BuiltContest>, LoadError> {
            Ok(None)
        }
    }

    /// A slot of type `kind`, active or not, its teams `teams` (a cup's by its grid, a
    /// tournament's by its order, in turn).
    fn slot_of(kind: CompetitionType, active: bool, teams: &[u16]) -> SlotBuffer {
        let mut tournament = TournamentState::from_image(&[0; STATE_LEN]);
        for (place, team) in teams.iter().enumerate() {
            let at = u8::try_from(place).expect("few");
            tournament.set_team(place, team.to_be_bytes());
            tournament.set_team_index(place, at);
        }
        let mut image = [0; SLOT_LEN];
        image[..STATE_LEN].copy_from_slice(tournament.image());
        let mut view = SlotBuffer::from_image(&image).competition();
        view.set_kind(kind);
        view.set_activity(u16::from(active).into());
        view.set_num_teams(i16::try_from(teams.len()).expect("few"));
        if kind == CompetitionType::Cup {
            for (place, team) in teams.iter().enumerate() {
                view.set_cup_team(place, team.to_be_bytes());
                view.set_grid_pairing(place, u8::try_from(place).expect("few"));
            }
        }
        image[..IMAGE_LEN].copy_from_slice(view.image());
        SlotBuffer::from_image(&image)
    }

    /// A career of club `club`, its season's row's European cup named or not.
    fn career_of(club: u16, named: bool) -> CareerState {
        let mut state = career();
        state.scalars.sel_team_number = club;
        let mut row = SeasonInformation::default();
        if named {
            row.cup_3 = SaveString(b"CUP".to_vec());
        }
        state.seasons = vec![row].into();
        CareerSlot::EuroCups.store(&mut state, &slot_of(CompetitionType::League, false, &[]));
        state
    }

    #[test]
    fn a_country_of_no_table_has_none_in_play() {
        let mut state = career_of(0x0A01, false);
        assert_eq!(
            in_play(&mut state, (&world(), 0), &mut NoLoadComponents),
            Ok(Loaded::default())
        );
    }

    #[test]
    fn a_club_s_league_and_cups_are_its_country_s_table_s_the_world_plays() {
        let world = world();
        let mut albania = career_of(ALBANIAN_CLUB, false);
        let loaded = in_play(&mut albania, (&world, 0), &mut NoLoadComponents).expect("derived");
        assert!(loaded.in_play.country.league && loaded.in_play.country.cup);
        assert!(!loaded.in_play.country.league_cup);
        assert_eq!(loaded.cups, [true, false]);
        let unplayed = in_play(&mut albania, (&world, 0), &mut Ties).expect("derived");
        assert_eq!(unplayed.cups, [false, false], "the world plays none");
        assert_eq!(
            albania.world.session.slot_names[1], None,
            "a cup not played holds no names"
        );
        assert!(!unplayed.in_play.country.cup);
        let mut england = career_of(ENGLISH_CLUB, false);
        let loaded = in_play(&mut england, (&world, 0), &mut NoLoadComponents).expect("derived");
        assert!(loaded.in_play.country.league);
        assert_eq!(loaded.cups, [false, false], "its table ends");
        // No club: the save's country's table.
        let mut none = career_of(NONE, false);
        let loaded = in_play(&mut none, (&world, 0), &mut NoLoadComponents).expect("derived");
        assert_eq!(loaded.cups, [true, false], "Albania's");
    }

    #[test]
    fn a_world_s_state_championship_takes_the_league_cup_s_slot_none_holds() {
        let mut albania = career_of(ALBANIAN_CLUB, false);
        let loaded = in_play(&mut albania, (&world(), 0), &mut StateContest).expect("derived");
        assert_eq!(loaded.cups, [true, true]);
        assert_eq!(
            albania.world.session.slot_names[2],
            Some(HeldNames::of_pair("STATE", "ST.")),
            "the slot holds the state contest's names"
        );
        assert!(
            !loaded.in_play.country.league_cup,
            "not the country's league cup"
        );
    }

    #[test]
    fn a_national_coach_s_primary_is_his_pick_list_s() {
        let mut state = career_of(ENGLISH_CLUB, false);
        state.scalars.is_national_selector = 1;
        state.contests.pick_list = [
            CupPick::Contest(u8::try_from(FRIENDLY).expect("a contest")),
            CupPick::Division,
            CupPick::End,
            CupPick::Empty,
            CupPick::Empty,
        ];
        let loaded = in_play(&mut state, (&world(), 0), &mut NoLoadComponents).expect("derived");
        assert_eq!(loaded.in_play.primary, Some(FRIENDLY));
        assert!(!loaded.in_play.country.league);
        assert_eq!(loaded.cups, [false, false]);
        state.contests.pick_list[0] = CupPick::Division;
        assert_eq!(
            in_play(&mut state, (&world(), 0), &mut NoLoadComponents),
            Err(LoadError::Record),
            "a mark read as a competition"
        );
    }

    #[test]
    fn a_national_coach_s_lost_pick_list_is_restored_before_his_competitions() {
        // A national world of no region: a restore halts there (upstream's `NO_REGION`).
        let none = DrawnContest { index: 0, teams: 0 };
        let national = NationalWorld {
            national: &[],
            regions: &[],
            world_cup: WorldCupQualifying {
                file: 0,
                groups: Groups {
                    contests: [0; GROUPS],
                    size: 0,
                    last: 0,
                },
                regions: &[],
            },
            friendlies: Friendlies {
                friendly: none,
                invitation: none,
                tour: none,
                tours: &[],
            },
            cycles: None,
        };
        let world = world();
        let loaded = |national_coach: bool, lost: bool| {
            let mut state = career_of(ENGLISH_CLUB, false);
            CareerSlot::Primary.store(&mut state, &SlotBuffer::from_image(&[0; SLOT_LEN]));
            state.scalars.is_national_selector = u16::from(national_coach);
            state.contests.pick_list[0] =
                CupPick::Contest(u8::try_from(FRIENDLY).expect("a contest"));
            let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
            let mut tournament = TournamentState::from_image(&[0; STATE_LEN]);
            let mut rng = Rng::default();
            let outcome = with_play(|play| {
                after_load(
                    &mut state,
                    (&mut competition, &mut tournament),
                    (&world, 0),
                    &*play.play,
                    &mut NoLoadComponents,
                    lost.then_some((&national, &mut rng)),
                )
            });
            assert_eq!(rng, Rng::default(), "a halt leaves the generator");
            outcome
        };
        let restored = |outcome: &Result<Loaded, LoadError>| {
            matches!(outcome, Err(LoadError::Picks(NationalSeasonError::Halt(_))))
        };
        assert!(
            restored(&loaded(true, true)),
            "a national coach's lost list"
        );
        for (national_coach, lost) in [(true, false), (false, true), (false, false)] {
            let outcome = loaded(national_coach, lost);
            assert!(outcome.is_ok(), "{national_coach} {lost}: {outcome:?}");
        }
    }

    #[test]
    fn the_european_slot_s_contest_is_in_play_when_its_slot_holds_the_club_this_season() {
        let world = world();
        let mut state = career_of(ENGLISH_CLUB, true);
        state.scalars.euro_cup_slot_index = TIE;
        CareerSlot::EuroCups.store(
            &mut state,
            &slot_of(CompetitionType::Cup, true, &[OTHER, ENGLISH_CLUB]),
        );
        let found =
            |state: &CareerState| european(&mut state.clone(), &world, &mut Ties).expect("derived");
        let quaternary = |state: &CareerState| found(state).map(|(quaternary, _)| quaternary);
        assert_eq!(quaternary(&state), Some(Quaternary::Built));
        assert_eq!(
            found(&state).and_then(|(_, names)| names),
            Some(tie().held_names()),
            "the slot holds the tie's names"
        );
        let mut unnamed = state.clone();
        unnamed.seasons[0].cup_3 = SaveString(Vec::new());
        assert_eq!(quaternary(&unnamed), None, "the season names no cup");
        let mut other = state.clone();
        CareerSlot::EuroCups.store(&mut other, &slot_of(CompetitionType::Cup, true, &[OTHER]));
        assert_eq!(quaternary(&other), None, "the club not in it");
        let mut inactive = state.clone();
        CareerSlot::EuroCups.store(
            &mut inactive,
            &slot_of(CompetitionType::Cup, false, &[ENGLISH_CLUB]),
        );
        assert_eq!(quaternary(&inactive), None, "the slot inactive");
        let mut mismatched = state.clone();
        CareerSlot::EuroCups.store(
            &mut mismatched,
            &slot_of(CompetitionType::Tournament, true, &[ENGLISH_CLUB]),
        );
        assert_eq!(
            quaternary(&mismatched),
            None,
            "a tournament for a cup's record"
        );
        let mut none = state.clone();
        none.scalars.euro_cup_slot_index = TIE + 1;
        assert_eq!(quaternary(&none), None, "no tie of the world's");
        let mut cups = state;
        cups.scalars.euro_cup_slot_index = 0;
        assert_eq!(quaternary(&cups), None, "the world's European cups none");
    }

    #[test]
    fn the_european_slot_s_contest_is_the_one_the_season_moved_on_to() {
        let begun = Loaded {
            in_play: InPlay {
                primary: Some(FRIENDLY),
                quaternary: Some(Quaternary::Built),
                ..InPlay::default()
            },
            cups: [true, false],
        };
        let mut state = career();
        state.world.session.quaternary = Some(Quaternary::Contest(EURO_CUP));
        let now = begun.now(&state);
        assert_eq!(now.in_play.quaternary, Some(Quaternary::Contest(EURO_CUP)));
        assert_eq!(
            (now.in_play.primary, now.cups),
            (Some(FRIENDLY), begun.cups)
        );
        state.world.session.quaternary = None;
        assert_eq!(begun.now(&state).in_play.quaternary, None);
    }

    #[test]
    fn the_league_cup_s_slot_is_in_play_once_a_cup_joined_it() {
        let begun = Loaded {
            in_play: InPlay::default(),
            cups: [true, false],
        };
        let mut state = career();
        assert_eq!(begun.now(&state).cups, [true, false]);
        state.world.session.holders.league_cup = LeagueCupHolder::LevelCup;
        assert_eq!(begun.now(&state).cups, [true, true]);
    }

    #[test]
    fn a_slot_holds_the_club_by_its_type_s_teams() {
        let teams = [OTHER, ENGLISH_CLUB];
        for kind in [CompetitionType::Cup, CompetitionType::Tournament] {
            let slot = slot_of(kind, true, &teams);
            assert_eq!(holds_club(&slot, ENGLISH_CLUB), Ok(true), "type {kind:?}");
            assert_eq!(holds_club(&slot, ALBANIAN_CLUB), Ok(false), "type {kind:?}");
            assert_eq!(
                holds_club(&slot_of(kind, true, &teams[..1]), ENGLISH_CLUB),
                Ok(false)
            );
        }
        assert_eq!(
            holds_club(
                &slot_of(CompetitionType::League, true, &teams),
                ENGLISH_CLUB
            ),
            Ok(false)
        );
    }

    #[test]
    fn a_league_s_qualifiers_wait_for_its_first_result() {
        let state = career();
        let tournament = TournamentState::from_image(&[0; STATE_LEN]);
        let mut league = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        league.set_num_teams(2);
        let unplayed =
            with_play(|play| restore_qualifiers(&state, (&mut league, &tournament), &*play.play));
        assert_eq!(unplayed, Ok(false), "no row played");
        let mut cup = league.clone();
        cup.set_kind(CompetitionType::Cup);
        let mut row = cup.row(0);
        row.line.played = 1;
        cup.set_row(0, row);
        assert_eq!(
            with_play(|play| restore_qualifiers(&state, (&mut cup, &tournament), &*play.play)),
            Ok(false),
            "a cup's"
        );
        let mut stage = league.clone();
        stage.set_min_substitutes(1);
        stage.set_row(0, row);
        assert_eq!(
            with_play(|play| restore_qualifiers(&state, (&mut stage, &tournament), &*play.play)),
            Ok(false),
            "a tournament's stage"
        );
    }

    #[test]
    fn a_row_s_games_are_read_at_its_entry_s_offset() {
        let mut league = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        let mut row = league.row(1);
        row.line.played = 7;
        league.set_row(1, row);
        assert_eq!(league.played_at(18), Some(7));
        assert_eq!(league.played_at(0), Some(0));
        assert_eq!(league.played_at(IMAGE_LEN), None);
    }

    #[test]
    fn a_record_s_kind_is_its_type() {
        let world = world();
        let kind = |contest: usize| {
            world
                .career()
                .get(contest)
                .and_then(|copy| copy.competition)
                .map(kind_of)
        };
        assert_eq!(kind(EURO_CUP), Some(CompetitionType::Tournament));
        assert_eq!(kind(FRIENDLY), Some(CompetitionType::Cup));
    }
}
