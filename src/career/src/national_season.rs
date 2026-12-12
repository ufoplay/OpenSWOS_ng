//! A national coach's season set up (docs/PLAN.md M7 #8d; upstream src/career_season.c
//! `Career_SetCupPickList_ForSelectedRegion` and its helpers, src/career_init.c
//! `Career_RandomizeInvitationTournamentCup`, src/career_teams.c
//! `Career_SortTeamFilePtrsByAvgPlayerPrice`): the season's competitions by the coach's region
//! and the season's kind (a World Cup's, its qualifying's, a championship's, its qualifying's),
//! an invitation tournament now and then a tour; in a World Cup's qualifying season its groups
//! and each other region's qualification filled from the national teams' files sorted by price,
//! the coach's team in one of its region's; in a championship's qualifying season the grouped
//! region's groups as well; the friendly's, the invitation tournament's and the tour's teams
//! drawn among the world's national teams. A load's pick list when the save keeps none
//! (`Career_RestoreCupPickListWithoutDraw`): the season's competitions chosen again, but the
//! coach's group found where the season's draw put him.
//!
//! A world's own qualifying groups (a classic world's cycle: `WorldNationals_FillWorldCupGroups`,
//! `WorldNationals_FillEuroGroups`) are its component's (none in World 1996-97).

use super::from_record::prices_of;
use thiserror::Error;

use openswos_math::PERCENT;
use openswos_rng::{Rng, scaled};

use super::national::NationalTeam;
use super::national_cycles::{NationalCycles, NationalFinals};
use super::state::{CareerState, Contests, CupPick, PICK_LIST_LEN};
use super::team_file::{TeamFileError, TeamFiles, TeamReader, load_team_file};
use openswos_competition::value::average_price;
use openswos_sim::RECORD_LEN;

/// The bits of a national season's kind (`_someTeamFlags`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SeasonKind;

impl SeasonKind {
    /// A World Cup's.
    pub(crate) const WORLD_CUP: u8 = 0x80;
    /// A World Cup's qualifying (and a region's own cup's, but the grouped region's).
    pub(crate) const WORLD_QUALIFYING: u8 = 0x40;
    /// A championship's (a region's own cup's, but the grouped region's).
    pub(crate) const CHAMPIONSHIP: u8 = 0x02;
    /// The grouped region's championship's qualifying.
    pub(crate) const CHAMPIONSHIP_QUALIFYING: u8 = 0x01;
}

/// Upstream's halt for a coach of no region's team (`_panicReasonCode`).
const NO_REGION: u16 = 0x4434;

/// Upstream's halt for a season of no kind the region knows.
const NO_KIND: u16 = 0x3775;

/// The draws a national team is drawn by its price for (`retries = 99`, down to -1).
const PRICED_DRAWS: i16 = 99;

/// The friendlies' price band about the coach's team's average price: its low end's and its
/// high end's percentages.
const BAND_LOW: u32 = 75;

/// See [`BAND_LOW`].
const BAND_HIGH: u32 = 125;

/// A tour's teams' prices (`pickRandomNationalTeamId(0, 0x31, …)`).
const TOUR_PRICES: (u16, u16) = (0, 0x31);

/// A sorted team swapped with the next by a draw of none in this mask's bits (a quarter).
const SWAP_MASK: u16 = 3;

/// The World Cup's qualifying group the coach's team is put in: a draw's bits, shifted
/// (`Rand2() & 0x1C`, a pointer table's offset).
const WORLD_GROUP_MASK: u16 = 0x1C;

/// See [`WORLD_GROUP_MASK`].
const WORLD_GROUP_SHIFT: u16 = 2;

/// The qualifying groups of a grouped region's cups.
pub const GROUPS: usize = 8;

/// The teams a team file's sort holds (`_teamSortBuffer[64]`).
const SORT_BUFFER: usize = 64;

/// A team's number's bytes in a team list.
const TEAM_BYTES: usize = 2;

/// The teams of a group's list a load's pick scans at most (`pickCareerGroup`'s `i < 64`).
const PICK_SCANNED: usize = 64;

/// The career contests' count the grouped region's last World Cup group's teams are kept in
/// ([`Contests::dynamic`]'s first), and the region's qualification's whose teams the hosts count.
pub(super) const GROUPED_COUNT: usize = 0;

/// See [`GROUPED_COUNT`].
const REGION_COUNT: usize = 1;

/// A season's competitions (a `_cupPick…` table).
pub type Picks = [CupPick; PICK_LIST_LEN];

/// The grouped region's seasons' competitions (upstream's Europe, `setCupPickList_Europe`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupedPicks {
    /// A World Cup's season, its first stage played (`_cupPickListEuropeWorldCupFriendly`).
    pub world_cup: Picks,
    /// A World Cup's season, its first stage pending (`…WorldCupInviteFriendly`).
    pub world_cup_invite: Picks,
    /// A championship's, its first stage played (`…EuroChampsFriendly`).
    pub championship: Picks,
    /// A championship's, its first stage pending (`…EuroChampsInviteFriendly`).
    pub championship_invite: Picks,
    /// A World Cup's qualifying, the team its holder or host (`…InviteTournamentFriendlyAlt`).
    pub world_qualifying_host: Picks,
    /// A World Cup's qualifying (`_cupPickEuropeNoCupFriendlyAlt`).
    pub world_qualifying: Picks,
    /// A championship's qualifying, the team its host (`…InviteTournamentFriendly`).
    pub qualifying_host: Picks,
    /// A championship's qualifying (`_cupPickEuropeNoCupFriendly`).
    pub qualifying: Picks,
}

/// Another region's seasons' competitions (`setCupPickListCommon`'s tables).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContinentalPicks {
    /// A World Cup's season, its first stage played (`…WorldCupFriendly`).
    pub world_cup: Picks,
    /// A World Cup's season, its first stage pending (`…WorldCupInvite`).
    pub world_cup_invite: Picks,
    /// A World Cup's qualifying, the team its holder or host (`…CupFinalist`).
    pub cup_finalist: Picks,
    /// A World Cup's qualifying (`…CupNonFinalist`).
    pub cup_non_finalist: Picks,
    /// The region's cup's (`…CupFriendly`).
    pub cup: Picks,
    /// A season of none (`…InviteFriendly`).
    pub invite: Picks,
}

/// A region's seasons' competitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionPicks {
    /// The grouped region's, and its championship's qualifying groups.
    Grouped {
        /// Its seasons' competitions.
        picks: GroupedPicks,
        /// Its championship's qualifying groups (`_ecQualifyingGroupsTable`).
        groups: Groups,
    },
    /// Another region's.
    Continental(ContinentalPicks),
}

/// A region of national teams: their team file, its seasons' competitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    /// Its national teams' file.
    pub file: u8,
    /// Its seasons' competitions.
    pub picks: RegionPicks,
}

/// A region's qualifying groups, filled a column at a time: their contests (the last the
/// short one), each's teams but the last's, the last's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Groups {
    /// The groups' contests, by their index in the career index.
    pub contests: [u8; GROUPS],
    /// Each group's teams but the last's.
    pub size: u8,
    /// The last group's teams (a World Cup's: before its hosts are counted).
    pub last: u8,
}

impl Groups {
    /// Each group's contest and teams, its copy's count: `size` each but the last's, `last`
    /// (a byte, signed).
    fn listed(self, last: u8) -> impl Iterator<Item = (u8, i8)> {
        self.contests
            .into_iter()
            .enumerate()
            .map(move |(at, contest)| {
                let teams = if at == GROUPS - 1 { last } else { self.size };
                (contest, teams.cast_signed())
            })
    }
}

/// A region's teams of its World Cup's qualification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualifyingTeams {
    /// Its record's (a byte, signed).
    Fixed(i8),
    /// These, its hosts of the region taken away, made even (kept as the copy's count:
    /// Oceania's).
    Hosts(u8),
}

/// A region's qualification of the World Cup, a contest of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionQualifying {
    /// The region's national teams' file.
    pub file: u8,
    /// Its contest, by its index in the career index.
    pub contest: u8,
    /// Its teams.
    pub teams: QualifyingTeams,
}

/// The World Cup's qualifying: the grouped region's groups, the others' qualifications in the
/// order they are filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldCupQualifying<'a> {
    /// The grouped region's national teams' file.
    pub file: u8,
    /// Its groups (`_worldCupQualifyingGroupsTable`).
    pub groups: Groups,
    /// The other regions' qualifications.
    pub regions: &'a [RegionQualifying],
}

/// A contest whose teams the season draws: its index in the career index, its teams (its
/// record's `roundStringBase`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawnContest {
    /// Its index in the career index.
    pub index: u8,
    /// Its teams.
    pub teams: i8,
}

/// A region's tour: the region's national teams' file, its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionTour {
    /// The region's national teams' file.
    pub file: u8,
    /// The name the tour's copy is given (upstream `_tourStringTable`'s).
    pub name: Vec<u8>,
}

/// The name a national coach's season gives its tour's copy (upstream's pointer in the copy,
/// `_tourCopy`'s `name[0]`, which no save keeps): the contest, by its index in the career index,
/// and the name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TourName {
    /// The tour's contest.
    pub contest: u8,
    /// Its name.
    pub name: Vec<u8>,
}

/// The friendlies: the friendly, the invitation tournament, the tour and the tours one is drawn
/// among.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Friendlies<'a> {
    /// The friendly (`_friendlyCopy`).
    pub friendly: DrawnContest,
    /// The invitation tournament (`_invitationTournamentCopy`).
    pub invitation: DrawnContest,
    /// The tour (`_tourCopy`).
    pub tour: DrawnContest,
    /// The tours one is drawn among, in upstream's `_tourStringTable`'s order.
    pub tours: &'a [RegionTour],
}

/// What a national coach's season reads of the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NationalWorld<'a> {
    /// The national teams the friendlies' teams are drawn among (upstream `_nationalTeams`' first
    /// `_natTeamsRandLimit2`).
    pub national: &'a [NationalTeam],
    /// The regions.
    pub regions: &'a [Region],
    /// The World Cup's qualifying.
    pub world_cup: WorldCupQualifying<'a>,
    /// The friendlies.
    pub friendlies: Friendlies<'a>,
    /// The world's own national competitions, whose cycles' qualifying groups are filled in the
    /// draws' stead (none: the groups drawn).
    pub cycles: Option<NationalCycles<'a>>,
}

/// The season set up: the tour's region, by its index among the world's tours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NationalSeason {
    /// The tour's region.
    pub tour: usize,
}

/// Why a national coach's season cannot be set up as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum NationalSeasonError {
    /// Upstream halts (`PanicHaltLoop`) with this reason.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// A team file.
    #[error(transparent)]
    TeamFile(#[from] TeamFileError),
    /// A team file holds more teams than the sort does (upstream writes past its buffer).
    #[error("team file {0:#04x} holds more teams than the sort")]
    Sort(u8),
    /// A team file's sorted teams run out (upstream reads past them).
    #[error("team file {0:#04x}'s sorted teams run out")]
    Exhausted(u8),
    /// A group's places never run out (upstream fills on past its groups).
    #[error("qualifying groups of no places")]
    Places,
    /// No national team is left to draw (upstream draws forever).
    #[error("no national team left to draw")]
    NoTeam,
    /// The world has no tour's region.
    #[error("no tour's region")]
    NoTour,
    /// A contest's team list too short for its teams, or no contest's (upstream writes past it).
    #[error("contest {0}'s team list too short")]
    List(u8),
}

/// The World Cup's holder and host (`_worldCupHostTeam`, `_worldCupQualifyingTeam`) and the
/// championship's host (`_euroChampionshipQualTeam`), who qualify without playing.
#[derive(Debug, Clone, Copy)]
struct Hosts {
    /// The World Cup's holder.
    holder: u16,
    /// The World Cup's host.
    host: u16,
    /// The championship's host.
    championship: u16,
}

impl Hosts {
    /// Whether `team` plays the World Cup without qualifying.
    fn of_world_cup(self, team: u16) -> bool {
        team == self.holder || team == self.host
    }
}

impl GroupedPicks {
    /// The season's (`setCupPickList_Europe`), halting for a kind of none.
    fn of_season(
        &self,
        kind: u8,
        (world_pending, championship_pending): (u16, u16),
        (team, hosts): (u16, Hosts),
    ) -> Result<Picks, NationalSeasonError> {
        Ok(if kind & SeasonKind::WORLD_CUP != 0 {
            if world_pending == 0 {
                self.world_cup_invite
            } else {
                self.world_cup
            }
        } else if kind & SeasonKind::CHAMPIONSHIP != 0 {
            if championship_pending == 0 {
                self.championship_invite
            } else {
                self.championship
            }
        } else if kind & SeasonKind::WORLD_QUALIFYING != 0 {
            if hosts.of_world_cup(team) {
                self.world_qualifying_host
            } else {
                self.world_qualifying
            }
        } else if kind & SeasonKind::CHAMPIONSHIP_QUALIFYING != 0 {
            if team == hosts.championship {
                self.qualifying_host
            } else {
                self.qualifying
            }
        } else {
            return Err(NationalSeasonError::Halt(NO_KIND));
        })
    }
}

impl ContinentalPicks {
    /// The season's (`setCupPickListCommon`), halting for a kind but none of a region's cup's.
    fn of_season(
        &self,
        kind: u8,
        world_pending: u16,
        (team, hosts): (u16, Hosts),
    ) -> Result<Picks, NationalSeasonError> {
        Ok(if kind & SeasonKind::WORLD_CUP != 0 {
            if world_pending == 0 {
                self.world_cup_invite
            } else {
                self.world_cup
            }
        } else if kind & SeasonKind::WORLD_QUALIFYING != 0 {
            if hosts.of_world_cup(team) {
                self.cup_finalist
            } else {
                self.cup_non_finalist
            }
        } else if kind & SeasonKind::CHAMPIONSHIP != 0 {
            self.cup
        } else if kind == 0 {
            self.invite
        } else {
            return Err(NationalSeasonError::Halt(NO_KIND));
        })
    }
}

/// A national coach's season set up (`Career_SetCupPickList_ForSelectedRegion`): the season's
/// competitions by the coach's team's region (halting for a team of none) and the season's kind
/// (`_someTeamFlags`, its first stages pending or not: `_qualifyingStage1PendingFlag0`, `…1`;
/// halting for a kind the region knows none of); each invitation tournament among them, from
/// the last, a tour by an odd draw (`Career_RandomizeInvitationTournamentCup`); in a World Cup's
/// qualifying season its groups and the other regions' qualifications (`world_cup_groups`); in
/// the grouped region's championship's qualifying season its groups
/// (`championship_groups`); the friendly's, the invitation tournament's and the tour's teams
/// (`friendlies`). The first generator draws the tour and the friendlies' teams, the second
/// sorts the team files and draws the groups.
///
/// # Errors
///
/// Upstream's halts, and [`NationalSeasonError`]'s refusals: the state and the generators are
/// left.
pub fn set_up_season<F: TeamFiles>(
    state: &mut CareerState,
    (world, reader): (&NationalWorld<'_>, &TeamReader<'_, F>),
    rng: &mut Rng,
) -> Result<NationalSeason, NationalSeasonError> {
    let (file, contests, before) = (
        state.teams.file.clone(),
        state.contests.clone(),
        rng.clone(),
    );
    let set_up = season(state, (world, reader), rng);
    if set_up.is_err() {
        state.teams.file = file;
        state.contests = contests;
        *rng = before;
    }
    set_up
}

/// See [`set_up_season`].
fn season<F: TeamFiles>(
    state: &mut CareerState,
    (world, reader): (&NationalWorld<'_>, &TeamReader<'_, F>),
    rng: &mut Rng,
) -> Result<NationalSeason, NationalSeasonError> {
    let Chosen {
        region,
        kind,
        team,
        hosts,
    } = choose(state, world, rng)?;
    if kind & SeasonKind::WORLD_QUALIFYING != 0 {
        world_cup_groups(
            state,
            (&world.world_cup, world.cycles, reader),
            (team, hosts),
            rng,
        )?;
    }
    if let RegionPicks::Grouped { groups, .. } = &region.picks
        && kind & SeasonKind::CHAMPIONSHIP_QUALIFYING != 0
    {
        let filled = match world.cycles {
            Some(cycles) => cycles.fill(state, NationalFinals::Championship)?,
            None => false,
        };
        if !filled {
            championship_groups(state, (region.file, groups, reader), (team, hosts), rng)?;
        }
    }
    friendlies(state, world, team, rng)
}

/// A loaded national coach's pick list when the save keeps none
/// (`Career_RestoreCupPickListWithoutDraw`): the season's competitions chosen as
/// [`set_up_season`] chooses them, each invitation tournament a tour by an odd draw of the first
/// generator as well, but nothing drawn again (the qualifying groups are being played: drawing
/// them again put a team in two). In a World Cup's qualifying season the season's first
/// competition the grouped region's group whose team list holds the coach's team, else the other
/// region's qualification that does (`pick_group`); in the grouped region's championship's
/// qualifying season its group that does. No team file is sorted, no count kept, no friendly's
/// team drawn.
///
/// # Errors
///
/// Upstream's halts, and [`NationalSeasonError::List`] for a team list shorter than its teams
/// (upstream reads past it): the state and the generator are left.
pub fn restore_pick_list(
    state: &mut CareerState,
    world: &NationalWorld<'_>,
    rng: &mut Rng,
) -> Result<(), NationalSeasonError> {
    let (pick_list, before) = (state.contests.pick_list, rng.clone());
    let restored = restore(state, world, rng);
    if restored.is_err() {
        state.contests.pick_list = pick_list;
        *rng = before;
    }
    restored
}

/// See [`restore_pick_list`].
fn restore(
    state: &mut CareerState,
    world: &NationalWorld<'_>,
    rng: &mut Rng,
) -> Result<(), NationalSeasonError> {
    let Chosen {
        region, kind, team, ..
    } = choose(state, world, rng)?;
    let contests = &mut state.contests;
    if kind & SeasonKind::WORLD_QUALIFYING != 0 {
        let qualifying = &world.world_cup;
        let dynamic = contests.dynamic;
        let regions = qualifying.regions.iter().map(|region| {
            let teams = match region.teams {
                QualifyingTeams::Fixed(teams) => teams,
                QualifyingTeams::Hosts(_) => dynamic[REGION_COUNT].cast_signed(),
            };
            (region.contest, teams)
        });
        if !pick_group(
            contests,
            qualifying.groups.listed(dynamic[GROUPED_COUNT]),
            team,
        )? {
            pick_group(contests, regions, team)?;
        }
    }
    if let RegionPicks::Grouped { groups, .. } = &region.picks
        && kind & SeasonKind::CHAMPIONSHIP_QUALIFYING != 0
    {
        pick_group(contests, groups.listed(groups.last), team)?;
    }
    Ok(())
}

/// The season's choice: the coach's region, the season's kind, his team, the hosts.
struct Chosen<'w> {
    /// The coach's region.
    region: &'w Region,
    /// The season's kind (`_someTeamFlags`).
    kind: u8,
    /// The coach's team.
    team: u16,
    /// The hosts.
    hosts: Hosts,
}

/// The season's competitions chosen (`Career_SetCupPickList_ForSelectedRegion`'s): by the
/// coach's team's region (halting for a team of none) and the season's kind, its first stages
/// pending or not (halting for a kind the region knows none of); each invitation tournament among
/// them, from the last, a tour by an odd draw of the first generator
/// (`Career_RandomizeInvitationTournamentCup`).
fn choose<'w>(
    state: &mut CareerState,
    world: &NationalWorld<'w>,
    rng: &mut Rng,
) -> Result<Chosen<'w>, NationalSeasonError> {
    let scalars = &state.scalars;
    let team = scalars.sel_team_number;
    let hosts = Hosts {
        holder: scalars.world_cup_host_team,
        host: scalars.world_cup_qualifying_team,
        championship: scalars.euro_championship_qual_team,
    };
    let kind = scalars.some_team_flags;
    let pending = (
        scalars.qualifying_stage_1_pending_flag0,
        scalars.qualifying_stage_1_pending_flag1,
    );
    let [file, _] = team.to_be_bytes();
    let region = world
        .regions
        .iter()
        .find(|region| region.file == file)
        .ok_or(NationalSeasonError::Halt(NO_REGION))?;
    let picks = match &region.picks {
        RegionPicks::Grouped { picks, .. } => picks.of_season(kind, pending, (team, hosts))?,
        RegionPicks::Continental(picks) => picks.of_season(kind, pending.0, (team, hosts))?,
    };
    state.contests.pick_list = picks;
    let cups = &world.friendlies;
    for pick in state.contests.pick_list.iter_mut().rev() {
        if *pick == CupPick::Contest(cups.invitation.index) && rng.rand() & 1 != 0 {
            *pick = CupPick::Contest(cups.tour.index);
        }
    }
    Ok(Chosen {
        region,
        kind,
        team,
        hosts,
    })
}

/// The first of `groups` (each a contest and its teams, its copy's count: a byte, signed) whose
/// team list holds `team` among its first teams (none of a count below one, at most
/// [`PICK_SCANNED`]), the season's first competition (`pickCareerGroup`); whether one did.
fn pick_group(
    contests: &mut Contests,
    groups: impl IntoIterator<Item = (u8, i8)>,
    team: u16,
) -> Result<bool, NationalSeasonError> {
    for (contest, teams) in groups {
        let scanned = usize::try_from(teams).unwrap_or_default().min(PICK_SCANNED);
        for place in 0..scanned {
            let at = place * TEAM_BYTES;
            let listed = contests
                .team_lists
                .get(usize::from(contest))
                .and_then(|list| list.get(at..at + TEAM_BYTES))
                .ok_or(NationalSeasonError::List(contest))?;
            if listed == team.to_be_bytes() {
                contests.pick_list[0] = CupPick::Contest(contest);
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// The teams a World Cup's qualification of `base` teams plays (Oceania's, and the grouped
/// region's last group's): its hosts of region `file` taken away (the holder once when he is the
/// host), made even.
fn hosts_count(base: u8, file: u8, hosts: Hosts) -> i16 {
    let mut count = i16::from(base);
    let mut counted = false;
    if hosts.holder.to_be_bytes()[0] == file {
        count -= 1;
        counted = hosts.holder == hosts.host;
    }
    if !counted && hosts.host.to_be_bytes()[0] == file {
        count -= 1;
    }
    if count & 1 != 0 {
        count -= 1;
    }
    count
}

/// A team file's teams by price, drawn among: the next, skipping some.
struct Sorted {
    /// The file.
    file: u8,
    /// Its teams' numbers, dearest first.
    teams: Vec<u16>,
    /// The next's place.
    next: usize,
}

impl Sorted {
    /// The next team not `skipped`.
    fn next_but(&mut self, skipped: impl Fn(u16) -> bool) -> Result<u16, NationalSeasonError> {
        loop {
            let team = *self
                .teams
                .get(self.next)
                .ok_or(NationalSeasonError::Exhausted(self.file))?;
            self.next += 1;
            if !skipped(team) {
                return Ok(team);
            }
        }
    }
}

/// Team file `file` loaded and its teams sorted by their average prices
/// (`Career_SortTeamFilePtrsByAvgPlayerPrice`): dearest first, a bubble's sort (an equal price's
/// order kept); then each from the first swapped with the next by a draw of the second generator
/// (a quarter), its teams' numbers.
fn sorted<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    file: u8,
    rng: &mut Rng,
) -> Result<Sorted, NationalSeasonError> {
    load_team_file(state, reader, file)?;
    let records = &state.teams.file.as_ref().expect("the file loaded").records;
    if records.len() > SORT_BUFFER {
        return Err(NationalSeasonError::Sort(file));
    }
    let prices: Vec<u16> = records
        .iter()
        .map(|record| average_price(&prices_of(record)))
        .collect();
    let mut order: Vec<usize> = (0..records.len()).collect();
    let pairs = records.len().saturating_sub(1);
    for pass in (0..pairs).rev() {
        for at in 0..=pass {
            if prices[order[at]] < prices[order[at + 1]] {
                order.swap(at, at + 1);
            }
        }
    }
    for at in 0..pairs {
        if rng.rand2() & SWAP_MASK == 0 {
            order.swap(at, at + 1);
        }
    }
    let teams = order
        .iter()
        .map(|&at| u16::from_be_bytes([records[at][0], records[at][1]]))
        .collect();
    Ok(Sorted {
        file,
        teams,
        next: 0,
    })
}

/// Team `team` written in contest `contest`'s team list at `place`.
pub(super) fn write(
    contests: &mut Contests,
    contest: u8,
    place: usize,
    team: u16,
) -> Result<(), NationalSeasonError> {
    let at = place * TEAM_BYTES;
    contests
        .team_lists
        .get_mut(usize::from(contest))
        .and_then(|list| list.get_mut(at..at + TEAM_BYTES))
        .ok_or(NationalSeasonError::List(contest))?
        .copy_from_slice(&team.to_be_bytes());
    Ok(())
}

/// The places past the first of a contest of `teams` (`for (i = teams - 1; i > 0; i--)`).
fn more(teams: i16) -> usize {
    usize::try_from(teams - 1).unwrap_or_default()
}

/// The World Cup's qualifying groups set up (`setupWorldCupQualifyingGroups`): the grouped
/// region's last group's teams its hosts counted (kept as its copy's count); a world's own
/// cycle's groups ([`NationalCycles::fill`]), else its groups filled
/// from its file sorted ([`sorted`]), a column at a time, the last group's past its teams
/// skipped, to its places' end: a draw of the second generator's bits naming the group whose
/// first the coach's team is (a team of the region not a host's: that group the season's first
/// competition), each other the next team of the file but his, a host's skipped; then each other
/// region's qualification ([`fill_region`]).
fn world_cup_groups<F: TeamFiles>(
    state: &mut CareerState,
    (qualifying, cycles, reader): (
        &WorldCupQualifying<'_>,
        Option<NationalCycles<'_>>,
        &TeamReader<'_, F>,
    ),
    (team, hosts): (u16, Hosts),
    rng: &mut Rng,
) -> Result<(), NationalSeasonError> {
    let groups = &qualifying.groups;
    let last = hosts_count(groups.last, qualifying.file, hosts);
    state.contests.dynamic[GROUPED_COUNT] = last.to_le_bytes()[0];
    let filled = match cycles {
        Some(cycles) => cycles.fill(state, NationalFinals::WorldCup)?,
        None => false,
    };
    if !filled {
        drawn_groups(state, (qualifying, last, reader), (team, hosts), rng)?;
    }
    for region in qualifying.regions {
        let teams = match region.teams {
            QualifyingTeams::Fixed(teams) => i16::from(teams),
            QualifyingTeams::Hosts(base) => {
                let [count, _] = hosts_count(base, region.file, hosts).to_le_bytes();
                state.contests.dynamic[REGION_COUNT] = count;
                i16::from(count.cast_signed())
            }
        };
        fill_region(state, (region, teams, reader), (team, hosts), rng)?;
    }
    Ok(())
}

/// The grouped region's World Cup's groups drawn (see [`world_cup_groups`]), its last's teams
/// `last`.
fn drawn_groups<F: TeamFiles>(
    state: &mut CareerState,
    (qualifying, last, reader): (&WorldCupQualifying<'_>, i16, &TeamReader<'_, F>),
    (team, hosts): (u16, Hosts),
    rng: &mut Rng,
) -> Result<(), NationalSeasonError> {
    let groups = &qualifying.groups;
    let mut sorted = sorted(state, reader, qualifying.file, rng)?;
    let chosen = usize::from((rng.rand2() & WORLD_GROUP_MASK) >> WORLD_GROUP_SHIFT);
    let places = groups_places(groups.size, last)?;
    let placed = !hosts.of_world_cup(team) && team.to_be_bytes()[0] == qualifying.file;
    fill_groups(
        &mut state.contests,
        (groups, last, places),
        (chosen, placed.then_some(team)),
        |sorted_team| sorted_team == team,
        |drawn| hosts.of_world_cup(drawn),
        &mut sorted,
    )
}

/// The places of qualifying groups of `size` teams but the last's `last`: none refused.
fn groups_places(size: u8, last: i16) -> Result<i16, NationalSeasonError> {
    let places = i16::from(size) * i16::try_from(GROUPS - 1).expect("few groups") + last;
    if places <= 0 {
        return Err(NationalSeasonError::Places);
    }
    Ok(places)
}

/// `groups` filled a column at a time to their `places` (the last's teams `last`): the first of
/// group `chosen` the `placed` team, if any; each other the next sorted team not `passed`, while
/// it is `redrawn` the next again.
fn fill_groups(
    contests: &mut Contests,
    (groups, last, places): (&Groups, i16, i16),
    (chosen, placed): (usize, Option<u16>),
    passed: impl Fn(u16) -> bool + Copy,
    redrawn: impl Fn(u16) -> bool,
    sorted: &mut Sorted,
) -> Result<(), NationalSeasonError> {
    let mut left = places;
    let mut column: i16 = 0;
    loop {
        for (at, &contest) in groups.contests.iter().enumerate() {
            let mut drawn = match placed {
                Some(team) if column == 0 && at == chosen => {
                    contests.pick_list[0] = CupPick::Contest(contest);
                    team
                }
                Some(_) | None => {
                    if at == GROUPS - 1 && column >= last {
                        continue;
                    }
                    sorted.next_but(passed)?
                }
            };
            while redrawn(drawn) {
                drawn = sorted.next_but(passed)?;
            }
            let place = usize::try_from(column).expect("a column");
            write(contests, contest, place, drawn)?;
            left -= 1;
            if left == 0 {
                return Ok(());
            }
        }
        column += 1;
    }
}

/// A region's qualification filled (`fillWorldCupQualifyingGroupTeams`): its file sorted
/// ([`sorted`]); its first the coach's team when of the region and not a host's (the
/// qualification the season's first competition), else the next team of the file not his nor a
/// host's; then as many more as its `teams` but one.
fn fill_region<F: TeamFiles>(
    state: &mut CareerState,
    (region, teams, reader): (&RegionQualifying, i16, &TeamReader<'_, F>),
    (team, hosts): (u16, Hosts),
    rng: &mut Rng,
) -> Result<(), NationalSeasonError> {
    let mut sorted = sorted(state, reader, region.file, rng)?;
    let passed = |drawn: u16| drawn == team || hosts.of_world_cup(drawn);
    let first = if !hosts.of_world_cup(team) && team.to_be_bytes()[0] == region.file {
        state.contests.pick_list[0] = CupPick::Contest(region.contest);
        team
    } else {
        sorted.next_but(passed)?
    };
    write(&mut state.contests, region.contest, 0, first)?;
    for place in 1..=more(teams) {
        write(
            &mut state.contests,
            region.contest,
            place,
            sorted.next_but(passed)?,
        )?;
    }
    Ok(())
}

/// The grouped region's championship's qualifying groups set up (`setCupPickList_Europe`'s):
/// filled from its file sorted ([`sorted`]) as the World Cup's ([`fill_groups`]), the coach's
/// team the first of the group a draw of the second generator names among all but the last
/// (unless he hosts the championship), the host skipped.
fn championship_groups<F: TeamFiles>(
    state: &mut CareerState,
    (file, groups, reader): (u8, &Groups, &TeamReader<'_, F>),
    (team, hosts): (u16, Hosts),
    rng: &mut Rng,
) -> Result<(), NationalSeasonError> {
    let mut sorted = sorted(state, reader, file, rng)?;
    let drawable = u32::try_from(GROUPS - 1).expect("few groups");
    let chosen = usize::try_from(scaled(rng.rand2(), drawable)).expect("a group");
    let last = i16::from(groups.last);
    let places = groups_places(groups.size, last)?;
    fill_groups(
        &mut state.contests,
        (groups, last, places),
        (chosen, (team != hosts.championship).then_some(team)),
        |sorted_team| sorted_team == team,
        |drawn| drawn == hosts.championship,
        &mut sorted,
    )
}

/// The friendlies' teams (`setupFriendlyCupTeams`, `setupInvitationTournamentTeams`,
/// `setupTourCupTeams`): the coach's team the first of each; the friendly's and the invitation
/// tournament's others drawn within his team's average price's band ([`draw_teams`]); the tour's
/// region drawn by the first generator among the world's, its copy named after it
/// ([`TourName`]), its others of the region, within the tour's prices.
fn friendlies(
    state: &mut CareerState,
    world: &NationalWorld<'_>,
    team: u16,
    rng: &mut Rng,
) -> Result<NationalSeason, NationalSeasonError> {
    let club = state
        .club
        .first_chunk::<RECORD_LEN>()
        .expect("a career's record holds a team's");
    let average = u32::from(average_price(&prices_of(club)));
    let band = |percent: u32| u16::try_from(average * percent / PERCENT).expect("a price");
    let prices = (band(BAND_LOW), band(BAND_HIGH));
    let cups = &world.friendlies;
    let national = world.national;
    let contests = &mut state.contests;
    draw_teams(
        contests,
        (cups.friendly, prices, None),
        (national, team),
        rng,
    )?;
    draw_teams(
        contests,
        (cups.invitation, prices, None),
        (national, team),
        rng,
    )?;
    let tours = u32::try_from(cups.tours.len()).expect("few tours");
    let tour = usize::try_from(scaled(rng.rand(), tours)).expect("a tour");
    let region = cups.tours.get(tour).ok_or(NationalSeasonError::NoTour)?;
    state.world.session.tour = Some(TourName {
        contest: cups.tour.index,
        name: region.name.clone(),
    });
    draw_teams(
        contests,
        (cups.tour, TOUR_PRICES, Some(region.file)),
        (national, team),
        rng,
    )?;
    Ok(NationalSeason { tour })
}

/// A contest's teams drawn: `team` its first, then as many more as its teams but one, each
/// [`draw_national`]'s.
fn draw_teams(
    contests: &mut Contests,
    (contest, prices, region): (DrawnContest, (u16, u16), Option<u8>),
    (national, team): (&[NationalTeam], u16),
    rng: &mut Rng,
) -> Result<(), NationalSeasonError> {
    let mut drawn = vec![team];
    write(contests, contest.index, 0, team)?;
    for place in 1..=more(i16::from(contest.teams)) {
        let next = draw_national(national, (prices, region), (team, &drawn), rng)?;
        write(contests, contest.index, place, next)?;
        drawn.push(next);
    }
    Ok(())
}

/// A national team drawn (`pickRandomNationalTeamId`): by the first generator among the world's,
/// again while it is not of `region` (if any) or is the coach's `team`; for the first draws
/// within `prices` (a draw outside one of them), then any; none already `drawn` (a draw lost
/// while they last). Refused when none is left to draw.
fn draw_national(
    national: &[NationalTeam],
    ((low, high), region): ((u16, u16), Option<u8>),
    (team, drawn): (u16, &[u16]),
    rng: &mut Rng,
) -> Result<u16, NationalSeasonError> {
    let of_region = |candidate: &NationalTeam| {
        region.is_none_or(|region| candidate.team.to_be_bytes()[0] == region)
    };
    if !national.iter().any(|candidate| {
        of_region(candidate) && candidate.team != team && !drawn.contains(&candidate.team)
    }) {
        return Err(NationalSeasonError::NoTeam);
    }
    let count = u32::try_from(national.len()).expect("few national teams");
    let mut priced = PRICED_DRAWS;
    loop {
        let at = usize::try_from(scaled(rng.rand(), count)).expect("a team");
        let candidate = national[at];
        if !of_region(&candidate) || candidate.team == team {
            continue;
        }
        if priced >= 0 && (candidate.skill < low || candidate.skill > high) {
            priced -= 1;
            continue;
        }
        if !drawn.contains(&candidate.team) {
            return Ok(candidate.team);
        }
        if priced >= 0 {
            priced -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_stats::Game;
    use crate::roster::tests::{career, fixed, numbering};
    use openswos_competition::team_pool::TeamPools;
    use openswos_competition::value::VALUED_PLAYERS;
    use openswos_sim::MatchTeam;
    use openswos_world::TeamNumbering;

    /// The tests' regions' files: the grouped one, another.
    const GROUPED: u8 = 0x50;

    /// See [`GROUPED`].
    const OTHER: u8 = 0x51;

    /// A contest's pick.
    fn contest(index: u8) -> Picks {
        [
            CupPick::Contest(index),
            CupPick::Division,
            CupPick::End,
            CupPick::Empty,
            CupPick::Empty,
        ]
    }

    /// The grouped region's picks, each its own contest (0 to 7).
    fn grouped() -> GroupedPicks {
        GroupedPicks {
            world_cup: contest(0),
            world_cup_invite: contest(1),
            championship: contest(2),
            championship_invite: contest(3),
            world_qualifying_host: contest(4),
            world_qualifying: contest(5),
            qualifying_host: contest(6),
            qualifying: contest(7),
        }
    }

    /// Another region's picks, each its own contest (10 to 15).
    fn continental() -> ContinentalPicks {
        ContinentalPicks {
            world_cup: contest(10),
            world_cup_invite: contest(11),
            cup_finalist: contest(12),
            cup_non_finalist: contest(13),
            cup: contest(14),
            invite: contest(15),
        }
    }

    /// Hosts of none of the tests' teams.
    fn nobody() -> Hosts {
        Hosts {
            holder: 0,
            host: 0,
            championship: 0,
        }
    }

    #[test]
    fn the_grouped_region_s_season_picks_its_kind_s() {
        let picks = grouped();
        let team = u16::from_be_bytes([GROUPED, 1]);
        let pick = |kind: u8, pending: (u16, u16), hosts: Hosts| {
            picks
                .of_season(kind, pending, (team, hosts))
                .map(|picks| picks[0])
        };
        let hosting = Hosts {
            holder: team,
            ..nobody()
        };
        assert_eq!(
            pick(SeasonKind::WORLD_CUP, (0, 0), nobody()),
            Ok(CupPick::Contest(1))
        );
        assert_eq!(
            pick(
                SeasonKind::WORLD_CUP | SeasonKind::CHAMPIONSHIP,
                (1, 0),
                nobody()
            ),
            Ok(CupPick::Contest(0))
        );
        assert_eq!(
            pick(SeasonKind::CHAMPIONSHIP, (0, 0), nobody()),
            Ok(CupPick::Contest(3))
        );
        assert_eq!(
            pick(
                SeasonKind::CHAMPIONSHIP | SeasonKind::WORLD_QUALIFYING,
                (0, 1),
                nobody()
            ),
            Ok(CupPick::Contest(2))
        );
        assert_eq!(
            pick(SeasonKind::WORLD_QUALIFYING, (0, 0), nobody()),
            Ok(CupPick::Contest(5))
        );
        assert_eq!(
            pick(SeasonKind::WORLD_QUALIFYING, (0, 0), hosting),
            Ok(CupPick::Contest(4))
        );
        let host = Hosts {
            host: team,
            ..nobody()
        };
        assert_eq!(
            pick(SeasonKind::WORLD_QUALIFYING, (0, 0), host),
            Ok(CupPick::Contest(4))
        );
        assert_eq!(
            pick(SeasonKind::CHAMPIONSHIP_QUALIFYING, (0, 0), hosting),
            Ok(CupPick::Contest(7))
        );
        let championship = Hosts {
            championship: team,
            ..nobody()
        };
        assert_eq!(
            pick(SeasonKind::CHAMPIONSHIP_QUALIFYING, (0, 0), championship),
            Ok(CupPick::Contest(6))
        );
        assert_eq!(
            pick(0, (0, 0), nobody()),
            Err(NationalSeasonError::Halt(NO_KIND))
        );
        assert_eq!(
            pick(0x04, (0, 0), nobody()),
            Err(NationalSeasonError::Halt(NO_KIND))
        );
    }

    #[test]
    fn another_region_s_season_picks_its_kind_s() {
        let picks = continental();
        let team = u16::from_be_bytes([OTHER, 1]);
        let pick = |kind: u8, pending: u16, hosts: Hosts| {
            picks
                .of_season(kind, pending, (team, hosts))
                .map(|picks| picks[0])
        };
        assert_eq!(
            pick(SeasonKind::WORLD_CUP, 0, nobody()),
            Ok(CupPick::Contest(11))
        );
        assert_eq!(
            pick(
                SeasonKind::WORLD_CUP | SeasonKind::WORLD_QUALIFYING,
                1,
                nobody()
            ),
            Ok(CupPick::Contest(10))
        );
        assert_eq!(
            pick(SeasonKind::WORLD_QUALIFYING, 0, nobody()),
            Ok(CupPick::Contest(13))
        );
        let host = Hosts {
            host: team,
            ..nobody()
        };
        assert_eq!(
            pick(
                SeasonKind::WORLD_QUALIFYING | SeasonKind::CHAMPIONSHIP,
                0,
                host
            ),
            Ok(CupPick::Contest(12))
        );
        assert_eq!(
            pick(SeasonKind::CHAMPIONSHIP, 0, nobody()),
            Ok(CupPick::Contest(14))
        );
        assert_eq!(
            pick(
                SeasonKind::CHAMPIONSHIP | SeasonKind::CHAMPIONSHIP_QUALIFYING,
                0,
                nobody()
            ),
            Ok(CupPick::Contest(14))
        );
        assert_eq!(pick(0, 0, nobody()), Ok(CupPick::Contest(15)));
        assert_eq!(
            pick(SeasonKind::CHAMPIONSHIP_QUALIFYING, 0, nobody()),
            Err(NationalSeasonError::Halt(NO_KIND))
        );
    }

    #[test]
    fn the_hosts_of_a_region_are_taken_from_its_teams_made_even() {
        let of = |file: u8, ordinal: u8| u16::from_be_bytes([file, ordinal]);
        let hosts = |holder: u16, host: u16| Hosts {
            holder,
            host,
            ..nobody()
        };
        assert_eq!(hosts_count(6, GROUPED, nobody()), 6);
        // One host: five, made four.
        assert_eq!(hosts_count(6, GROUPED, hosts(of(GROUPED, 1), 0)), 4);
        assert_eq!(hosts_count(6, GROUPED, hosts(0, of(GROUPED, 1))), 4);
        // Both: four.
        assert_eq!(
            hosts_count(6, GROUPED, hosts(of(GROUPED, 1), of(GROUPED, 2))),
            4
        );
        // The holder hosting: once.
        assert_eq!(
            hosts_count(5, GROUPED, hosts(of(GROUPED, 1), of(GROUPED, 1))),
            4
        );
        assert_eq!(
            hosts_count(4, GROUPED, hosts(of(GROUPED, 1), of(GROUPED, 1))),
            2
        );
        // Another region's hosts: none taken.
        assert_eq!(
            hosts_count(4, GROUPED, hosts(of(OTHER, 1), of(OTHER, 2))),
            4
        );
        assert_eq!(hosts_count(5, GROUPED, nobody()), 4);
        // Faithful to the original: a count of none goes below.
        assert_eq!(hosts_count(0, GROUPED, hosts(of(GROUPED, 1), 0)), -2);
    }

    /// The tests' world's team files: each's number and records.
    struct Files(Vec<(u8, Vec<[u8; RECORD_LEN]>)>);

    impl TeamFiles for Files {
        fn records(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            self.0
                .iter()
                .find(|(file, _)| *file == number)
                .map(|(_, records)| records.clone())
        }

        fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
    }

    /// A team of `file`'s `ordinal`, all its players priced `price`.
    fn team(file: u8, ordinal: u8, price: u8) -> [u8; RECORD_LEN] {
        let mut record = [0; RECORD_LEN];
        record[0] = file;
        record[1] = ordinal;
        let mut team = MatchTeam::selected(&record);
        for slot in 0..VALUED_PLAYERS {
            team.set_price(slot, price.cast_signed());
        }
        team.image().try_into().expect("a record")
    }

    /// `f` with a reader of `files`.
    fn with_reader<T>(files: &Files, f: impl FnOnce(&TeamReader<'_, Files>) -> T) -> T {
        let numbering: TeamNumbering = numbering(false);
        f(&TeamReader {
            files,
            numbering: &numbering,
            game: Game::Career,
            auto_advance: false,
        })
    }

    #[test]
    fn a_file_is_sorted_dearest_first_then_swapped_by_draws() {
        let files = Files(vec![(
            GROUPED,
            vec![
                team(GROUPED, 0, 1),
                team(GROUPED, 1, 3),
                team(GROUPED, 2, 2),
                team(GROUPED, 3, 3),
            ],
        )]);
        with_reader(&files, |reader| {
            let mut state = career();
            // Draws of 1: none swapped; equal prices' order kept.
            let mut rng = fixed(1);
            let found = sorted(&mut state, reader, GROUPED, &mut rng).expect("sorted");
            assert_eq!(found.teams, [0x5001, 0x5003, 0x5002, 0x5000]);
            assert_eq!(
                state.teams.file.as_ref().map(|file| file.number),
                Some(GROUPED)
            );
            // Draws of 4 (none in the mask): each swapped with the next, the first carried on.
            let swapped = sorted(&mut state, reader, GROUPED, &mut fixed(4)).expect("sorted");
            assert_eq!(swapped.teams, [0x5003, 0x5002, 0x5000, 0x5001]);
        });
        let crowded = Files(vec![(GROUPED, vec![team(GROUPED, 0, 0); SORT_BUFFER + 1])]);
        with_reader(&crowded, |reader| {
            let found = sorted(&mut career(), reader, GROUPED, &mut fixed(1));
            assert_eq!(found.err(), Some(NationalSeasonError::Sort(GROUPED)));
        });
        with_reader(&Files(Vec::new()), |reader| {
            let found = sorted(&mut career(), reader, GROUPED, &mut fixed(1));
            assert_eq!(
                found.err(),
                Some(NationalSeasonError::TeamFile(TeamFileError::NoFile(
                    GROUPED
                )))
            );
        });
    }

    #[test]
    fn sorted_teams_skip_some_and_run_out() {
        let mut sorted = Sorted {
            file: GROUPED,
            teams: vec![1, 2, 3],
            next: 0,
        };
        assert_eq!(sorted.next_but(|team| team == 1), Ok(2));
        assert_eq!(sorted.next_but(|_| false), Ok(3));
        assert_eq!(
            sorted.next_but(|_| false),
            Err(NationalSeasonError::Exhausted(GROUPED))
        );
    }

    /// National teams of [`OTHER`]'s ordinals, each `skill`.
    fn nationals(skills: &[u16]) -> Vec<NationalTeam> {
        skills
            .iter()
            .zip(0..)
            .map(|(&skill, ordinal)| NationalTeam {
                team: u16::from_be_bytes([OTHER, ordinal]),
                nationality: 0,
                club_file: 0,
                skill,
            })
            .collect()
    }

    #[test]
    fn a_national_team_is_drawn_in_the_band_then_any() {
        let teams = nationals(&[10, 20, 30, 40]);
        // Draws of 64: the second of four (64 * 4 >> 8 = 1).
        let drawn = draw_national(&teams, ((0, 99), None), (0, &[0]), &mut fixed(64));
        assert_eq!(drawn, Ok(0x5101));
        // Out of the band, its priced draws lost, then taken.
        let any = draw_national(&teams, ((0, 5), None), (0, &[0]), &mut fixed(64));
        assert_eq!(any, Ok(0x5101));
        // The coach's own drawn again: none other ever drawn, a draw forever.
        let others = nationals(&[10]);
        let alone = draw_national(&others, ((0, 99), None), (0x5100, &[0x5100]), &mut fixed(0));
        assert_eq!(alone, Err(NationalSeasonError::NoTeam));
        // Of another region: none.
        let elsewhere = draw_national(&teams, ((0, 99), Some(GROUPED)), (0, &[0]), &mut fixed(0));
        assert_eq!(elsewhere, Err(NationalSeasonError::NoTeam));
        // Drawn already: none.
        let all = [0, 0x5100, 0x5101, 0x5102, 0x5103];
        let none = draw_national(&teams, ((0, 99), None), (0, &all), &mut fixed(0));
        assert_eq!(none, Err(NationalSeasonError::NoTeam));
    }

    #[test]
    fn a_drawn_team_is_lost_while_the_priced_draws_last() {
        let teams = nationals(&[10, 20]);
        let mut rng = Rng::default();
        let first = draw_national(&teams, ((10, 10), None), (0, &[0]), &mut rng);
        assert_eq!(first, Ok(0x5100));
        // The only one in the band drawn already: the other only once the priced draws are out,
        // the generator moved on past the hundred.
        let mut rng = Rng::default();
        let before = rng.clone();
        let other = draw_national(&teams, ((10, 10), None), (0, &[0, 0x5100]), &mut rng);
        assert_eq!(other, Ok(0x5101));
        let mut counted = before;
        let mut draws = 0;
        while counted != rng {
            counted.rand();
            draws += 1;
        }
        assert!(
            draws > usize::try_from(PRICED_DRAWS).expect("draws"),
            "{draws}"
        );
    }

    #[test]
    fn a_contest_s_list_is_written_or_refused() {
        let mut contests = Contests {
            team_lists: vec![vec![0; 4]].into(),
            ..Contests::default()
        };
        assert_eq!(write(&mut contests, 0, 1, 0x5003), Ok(()));
        assert_eq!(contests.team_lists[0], [0, 0, 0x50, 0x03]);
        assert_eq!(
            write(&mut contests, 0, 2, 1),
            Err(NationalSeasonError::List(0))
        );
        assert_eq!(
            write(&mut contests, 1, 0, 1),
            Err(NationalSeasonError::List(1))
        );
        assert_eq!(more(2), 1);
        assert_eq!(more(1), 0);
        assert_eq!(more(-1), 0);
        assert_eq!(groups_places(6, 4), Ok(46));
        assert_eq!(groups_places(0, 0), Err(NationalSeasonError::Places));
    }

    /// Groups of contests 20 to 27, `size` teams, the last's `last`.
    fn groups(size: u8, last: u8) -> Groups {
        Groups {
            contests: std::array::from_fn(|at| 20 + u8::try_from(at).expect("few")),
            size,
            last,
        }
    }

    #[test]
    fn groups_are_filled_a_column_at_a_time() {
        let mut contests = Contests {
            team_lists: vec![vec![0; 8]; 28].into(),
            ..Contests::default()
        };
        let mut sorted = Sorted {
            file: GROUPED,
            teams: (1..=20).collect(),
            next: 0,
        };
        // Two each, the last one: 15 places; the coach's team (99) the third's first; team 5
        // passed, team 3 redrawn.
        fill_groups(
            &mut contests,
            (&groups(2, 1), 1, 15),
            (2, Some(99)),
            |team| team == 5,
            |team| team == 3,
            &mut sorted,
        )
        .expect("filled");
        let first = |contest: usize, place: usize| {
            u16::from_be_bytes([
                contests.team_lists[contest][place * 2],
                contests.team_lists[contest][place * 2 + 1],
            ])
        };
        let column: Vec<u16> = (20..28).map(|contest| first(contest, 0)).collect();
        assert_eq!(column, [1, 2, 99, 4, 6, 7, 8, 9]);
        let second: Vec<u16> = (20..27).map(|contest| first(contest, 1)).collect();
        assert_eq!(second, [10, 11, 12, 13, 14, 15, 16]);
        assert_eq!(first(27, 1), 0);
        assert_eq!(contests.pick_list[0], CupPick::Contest(22));
    }

    /// The other region's tour.
    static OTHER_S_TOUR: [RegionTour; 1] = [RegionTour {
        file: OTHER,
        name: Vec::new(),
    }];

    /// A world of the grouped region and another: groups of 2 (the last 2), the other's
    /// qualifications, the friendly (31), the invitation (32), the tour (33), each of the coach's
    /// team alone, tours of the other region.
    fn world<'a>(
        regions: &'a [Region],
        others: &'a [RegionQualifying],
        national: &'a [NationalTeam],
    ) -> NationalWorld<'a> {
        NationalWorld {
            national,
            regions,
            world_cup: WorldCupQualifying {
                file: GROUPED,
                groups: groups(2, 2),
                regions: others,
            },
            friendlies: Friendlies {
                friendly: DrawnContest {
                    index: 31,
                    teams: 1,
                },
                invitation: DrawnContest {
                    index: 32,
                    teams: 1,
                },
                tour: DrawnContest {
                    index: 33,
                    teams: 1,
                },
                tours: &OTHER_S_TOUR,
            },
            cycles: None,
        }
    }

    /// The tests' regions.
    fn regions() -> [Region; 2] {
        [
            Region {
                file: GROUPED,
                picks: RegionPicks::Grouped {
                    picks: grouped(),
                    groups: groups(1, 1),
                },
            },
            Region {
                file: OTHER,
                picks: RegionPicks::Continental(continental()),
            },
        ]
    }

    /// The tests' files: 24 grouped teams, 6 others, priced by their ordinals.
    fn files() -> Files {
        Files(vec![
            (GROUPED, (0..24).map(|at| team(GROUPED, at, at)).collect()),
            (OTHER, (0..6).map(|at| team(OTHER, at, at)).collect()),
        ])
    }

    #[test]
    fn a_coach_of_no_region_halts_the_state_left() {
        let regions = regions();
        let national = nationals(&[10, 20, 30]);
        let world = world(&regions, &[], &national);
        with_reader(&files(), |reader| {
            let mut state = career();
            let before = state.clone();
            let mut rng = fixed(1);
            let set_up = set_up_season(&mut state, (&world, reader), &mut rng);
            assert_eq!(set_up, Err(NationalSeasonError::Halt(NO_REGION)));
            assert_eq!(state, before);
        });
    }

    #[test]
    fn a_world_cup_qualifying_season_fills_its_groups_and_the_friendlies() {
        let regions = regions();
        let others = [RegionQualifying {
            file: OTHER,
            contest: 30,
            teams: QualifyingTeams::Hosts(4),
        }];
        let national = nationals(&[0, 0, 0, 0]);
        let world = world(&regions, &others, &national);
        with_reader(&files(), |reader| {
            let mut state = career();
            state.scalars.sel_team_number = u16::from_be_bytes([OTHER, 5]);
            state.scalars.some_team_flags = SeasonKind::WORLD_QUALIFYING;
            state.scalars.world_cup_qualifying_team = u16::from_be_bytes([OTHER, 4]);
            state.contests.team_lists = vec![vec![0; 8]; 34].into();
            let mut rng = fixed(1);
            let set_up = set_up_season(&mut state, (&world, reader), &mut rng);
            assert_eq!(set_up, Ok(NationalSeason { tour: 0 }));
            let contests = &state.contests;
            // The coach's region's qualification its first competition, his team its first; the
            // host's taken away: three, made two.
            assert_eq!(contests.pick_list[0], CupPick::Contest(30));
            assert_eq!(contests.dynamic, [2, 2]);
            assert_eq!(contests.team_lists[30][..4], [OTHER, 5, OTHER, 3]);
            // The grouped region's groups: the dearest first, a column at a time.
            assert_eq!(contests.team_lists[20][..4], [GROUPED, 23, GROUPED, 15]);
            assert_eq!(contests.team_lists[27][..4], [GROUPED, 16, GROUPED, 8]);
            // The friendlies: the coach's team.
            assert_eq!(contests.team_lists[31][..2], [OTHER, 5]);
            assert_eq!(contests.team_lists[33][..2], [OTHER, 5]);
            assert_eq!(
                state.teams.file.as_ref().map(|file| file.number),
                Some(OTHER)
            );
        });
    }

    /// A career of contests' lists of four teams, the coach's team `coach`, the season's kind
    /// `kind`, the kept counts `dynamic`, his team listed at each of `listed` (a contest, a place).
    fn loaded(coach: u16, kind: u8, dynamic: [u8; 2], listed: &[(usize, usize)]) -> CareerState {
        let mut state = career();
        state.scalars.sel_team_number = coach;
        state.scalars.some_team_flags = kind;
        state.contests.team_lists = vec![vec![0; 8]; 34].into();
        state.contests.dynamic = dynamic;
        for &(contest, place) in listed {
            state.contests.team_lists[contest][place * 2..place * 2 + 2]
                .copy_from_slice(&coach.to_be_bytes());
        }
        state
    }

    #[test]
    fn a_load_s_world_cup_qualifying_picks_the_group_listing_the_coach_drawing_nothing() {
        let regions = regions();
        let others = [
            RegionQualifying {
                file: OTHER,
                contest: 30,
                teams: QualifyingTeams::Hosts(4),
            },
            RegionQualifying {
                file: OTHER,
                contest: 29,
                teams: QualifyingTeams::Fixed(1),
            },
        ];
        let national = nationals(&[0, 0, 0, 0]);
        let world = world(&regions, &others, &national);
        let restored = |coach: u16, dynamic: [u8; 2], listed: &[(usize, usize)]| {
            let mut state = loaded(coach, SeasonKind::WORLD_QUALIFYING, dynamic, listed);
            let before = state.clone();
            let mut rng = Rng::default();
            restore_pick_list(&mut state, &world, &mut rng).expect("restored");
            // Nothing drawn, sorted, counted nor listed: the pick list alone.
            assert_eq!(rng, Rng::default());
            let pick = state.contests.pick_list[0];
            state.contests.pick_list = before.contests.pick_list;
            assert_eq!(state, before);
            pick
        };
        let grouped = u16::from_be_bytes([GROUPED, 7]);
        // The groups of two: the first listing him; the last's teams its kept count, past it
        // unread; the groups before the other regions' qualifications.
        assert_eq!(
            restored(grouped, [1, 3], &[(27, 1), (25, 1), (30, 0)]),
            CupPick::Contest(25)
        );
        assert_eq!(
            restored(grouped, [1, 3], &[(27, 0), (30, 0)]),
            CupPick::Contest(27)
        );
        assert_eq!(restored(grouped, [1, 3], &[(27, 1)]), CupPick::Contest(5));
        assert_eq!(restored(grouped, [1, 3], &[(23, 2)]), CupPick::Contest(5));
        // No championship's groups in a World Cup's qualifying season (its last of one team).
        assert_eq!(restored(grouped, [0, 3], &[(27, 0)]), CupPick::Contest(5));
        // Another region's: the qualifications in order, Oceania's teams its kept count, the
        // others' their record's.
        let other = u16::from_be_bytes([OTHER, 5]);
        assert_eq!(
            restored(other, [0, 2], &[(30, 1), (29, 0)]),
            CupPick::Contest(30)
        );
        assert_eq!(
            restored(other, [0, 2], &[(30, 2), (29, 0)]),
            CupPick::Contest(29)
        );
        assert_eq!(
            restored(other, [0, 2], &[(30, 2), (29, 1)]),
            CupPick::Contest(13)
        );
        // A group (any region's) before a qualification, whoever's.
        assert_eq!(
            restored(other, [0, 2], &[(30, 0), (20, 0)]),
            CupPick::Contest(20)
        );
    }

    #[test]
    fn a_load_s_championship_qualifying_picks_its_group_listing_the_coach() {
        let regions = regions();
        let national = nationals(&[0, 0, 0, 0]);
        let world = world(&regions, &[], &national);
        let coach = u16::from_be_bytes([GROUPED, 0]);
        let pick = |listed: &[(usize, usize)]| {
            let mut state = loaded(coach, SeasonKind::CHAMPIONSHIP_QUALIFYING, [0, 0], listed);
            restore_pick_list(&mut state, &world, &mut fixed(1)).expect("restored");
            state.contests.pick_list[0]
        };
        // Its groups of one, the last one too.
        assert_eq!(pick(&[(23, 0)]), CupPick::Contest(23));
        assert_eq!(pick(&[(27, 0)]), CupPick::Contest(27));
        assert_eq!(pick(&[(23, 1)]), CupPick::Contest(7));
        // Another region's coach: a kind his region knows not, upstream halts.
        let mut state = loaded(
            u16::from_be_bytes([OTHER, 0]),
            SeasonKind::CHAMPIONSHIP_QUALIFYING,
            [0, 0],
            &[(23, 0)],
        );
        let refused = restore_pick_list(&mut state, &world, &mut fixed(1));
        assert_eq!(refused, Err(NationalSeasonError::Halt(NO_KIND)));
    }

    #[test]
    fn a_load_s_pick_reads_no_list_past_its_end_and_none_of_no_teams() {
        let regions = regions();
        let national = nationals(&[0, 0, 0, 0]);
        let mut world = world(&regions, &[], &national);
        let coach = u16::from_be_bytes([GROUPED, 7]);
        let mut state = loaded(coach, SeasonKind::WORLD_QUALIFYING, [2, 0], &[]);
        state.contests.team_lists[22].truncate(3);
        let before = state.clone();
        let mut rng = Rng::default();
        let generator = rng.clone();
        let refused = restore_pick_list(&mut state, &world, &mut rng);
        assert_eq!(refused, Err(NationalSeasonError::List(22)));
        assert_eq!(state, before);
        assert_eq!(rng, generator);
        // Groups of a count below one (a byte, signed) read nothing.
        world.world_cup.groups.size = 0x80;
        let mut state = loaded(coach, SeasonKind::WORLD_QUALIFYING, [0x80, 0], &[(20, 0)]);
        state.contests.team_lists = vec![Vec::new(); 34].into();
        restore_pick_list(&mut state, &world, &mut rng).expect("restored");
        assert_eq!(state.contests.pick_list[0], CupPick::Contest(5));
        // An invitation a tour by an odd draw, as the season's.
        let mut regions = regions;
        regions[0].picks = RegionPicks::Grouped {
            picks: GroupedPicks {
                world_qualifying: [CupPick::Contest(32); PICK_LIST_LEN],
                ..grouped()
            },
            groups: groups(1, 1),
        };
        let world = self::world(&regions, &[], &national);
        let mut state = loaded(coach, SeasonKind::WORLD_QUALIFYING, [0, 0], &[]);
        restore_pick_list(&mut state, &world, &mut fixed(1)).expect("restored");
        assert_eq!(
            state.contests.pick_list,
            [CupPick::Contest(33); PICK_LIST_LEN]
        );
        // Refused after its draws: the generator left too.
        let mut state = loaded(coach, SeasonKind::WORLD_QUALIFYING, [0, 0], &[]);
        state.contests.team_lists[20].clear();
        let mut rng = Rng::default();
        let refused = restore_pick_list(&mut state, &world, &mut rng);
        assert_eq!(refused, Err(NationalSeasonError::List(20)));
        assert_eq!(rng, Rng::default());
    }

    #[test]
    fn a_long_group_is_read_to_its_scanned_teams() {
        let mut contests = Contests {
            team_lists: vec![vec![0; 2 * 70]; 2].into(),
            ..Contests::default()
        };
        let team: u16 = 0x5009;
        contests.team_lists[0][2 * 64..2 * 65].copy_from_slice(&team.to_be_bytes());
        contests.team_lists[1][2 * 63..2 * 64].copy_from_slice(&team.to_be_bytes());
        let groups = [(0, i8::MAX), (1, i8::MAX)];
        assert_eq!(pick_group(&mut contests, groups, team), Ok(true));
        assert_eq!(contests.pick_list[0], CupPick::Contest(1));
    }

    #[test]
    fn a_championship_qualifying_season_fills_its_groups() {
        let regions = regions();
        let national = nationals(&[0, 0, 0, 0]);
        let world = world(&regions, &[], &national);
        with_reader(&files(), |reader| {
            let mut state = career();
            state.scalars.sel_team_number = u16::from_be_bytes([GROUPED, 0]);
            state.scalars.some_team_flags = SeasonKind::CHAMPIONSHIP_QUALIFYING;
            state.contests.team_lists = vec![vec![0; 8]; 34].into();
            // Draws of 128: the group 128 * 7 >> 8 = 3.
            let set_up = set_up_season(&mut state, (&world, reader), &mut fixed(128));
            assert!(set_up.is_ok(), "{set_up:?}");
            let contests = &state.contests;
            assert_eq!(contests.pick_list[0], CupPick::Contest(23));
            assert_eq!(contests.team_lists[23][..2], [GROUPED, 0]);
            // No World Cup's qualifying: its counts left.
            assert_eq!(contests.dynamic, [0, 0]);
        });
    }

    #[test]
    fn an_invitation_is_a_tour_by_an_odd_draw_and_refusals_leave_the_state() {
        let mut regions = regions();
        let invited = [
            CupPick::Contest(32),
            CupPick::Division,
            CupPick::Contest(32),
            CupPick::End,
            CupPick::Empty,
        ];
        regions[1].picks = RegionPicks::Continental(ContinentalPicks {
            invite: invited,
            ..continental()
        });
        let national = nationals(&[0, 0, 0, 0]);
        let world = world(&regions, &[], &national);
        with_reader(&files(), |reader| {
            let mut state = career();
            state.scalars.sel_team_number = u16::from_be_bytes([OTHER, 5]);
            state.contests.team_lists = vec![vec![0; 8]; 34].into();
            let set_up = set_up_season(&mut state, (&world, reader), &mut fixed(1));
            assert!(set_up.is_ok(), "{set_up:?}");
            assert_eq!(state.contests.pick_list[0], CupPick::Contest(33));
            assert_eq!(state.contests.pick_list[2], CupPick::Contest(33));
            let mut even = career();
            even.scalars.sel_team_number = u16::from_be_bytes([OTHER, 5]);
            even.contests.team_lists = vec![vec![0; 8]; 34].into();
            let kept = set_up_season(&mut even, (&world, reader), &mut fixed(2));
            assert!(kept.is_ok(), "{kept:?}");
            assert_eq!(even.contests.pick_list, invited);
            // A list too short for the friendly's teams: refused, the state and the generator
            // left.
            let mut short = career();
            short.scalars.sel_team_number = u16::from_be_bytes([OTHER, 5]);
            short.contests.team_lists = vec![Vec::new(); 34].into();
            let before = short.clone();
            let mut rng = Rng::default();
            let generator = rng.clone();
            let refused = set_up_season(&mut short, (&world, reader), &mut rng);
            assert_eq!(refused, Err(NationalSeasonError::List(31)));
            assert_eq!(short, before);
            assert_eq!(rng, generator);
        });
    }

    #[test]
    fn the_friendlies_draw_their_teams_in_the_band_the_tour_of_its_region() {
        let regions = regions();
        let mut national = nationals(&[30, 40, 50, 60, 35]);
        national.extend((0..4).map(|ordinal| NationalTeam {
            team: u16::from_be_bytes([GROUPED, ordinal]),
            nationality: 0,
            club_file: 0,
            skill: 40,
        }));
        let mut world = world(&regions, &[], &national);
        let tours = [
            (GROUPED, b"THE GROUPED TOUR".to_vec()),
            (OTHER, b"THE OTHER TOUR".to_vec()),
        ]
        .map(|(file, name)| RegionTour { file, name });
        world.friendlies = Friendlies {
            friendly: DrawnContest {
                index: 31,
                teams: 4,
            },
            invitation: DrawnContest {
                index: 32,
                teams: 2,
            },
            tour: DrawnContest {
                index: 33,
                teams: 3,
            },
            tours: &tours,
        };
        let mut state = career();
        let coach = u16::from_be_bytes([OTHER, 9]);
        state.contests.team_lists = vec![vec![0; 8]; 34].into();
        let mut club = MatchTeam::selected(state.club.first_chunk().expect("a record"));
        for slot in 0..VALUED_PLAYERS {
            club.set_price(slot, 40);
        }
        state.club[..RECORD_LEN].copy_from_slice(club.image());
        let mut rng = Rng::default();
        let season = friendlies(&mut state, &world, coach, &mut rng).expect("drawn");
        let teams = |contest: usize| -> Vec<u16> {
            state.contests.team_lists[contest]
                .chunks(TEAM_BYTES)
                .map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]))
                .collect()
        };
        // The friendly's: the coach's first, the others apart, within 30 to 50 (none of 60).
        let friendly = teams(31);
        assert_eq!(friendly[0], coach);
        let mut drawn = friendly.clone();
        drawn.sort_unstable();
        drawn.dedup();
        assert_eq!(drawn.len(), 4);
        assert!(!friendly.contains(&0x5103), "{friendly:x?}");
        assert_eq!(teams(32)[0], coach);
        assert_ne!(teams(32)[1], coach);
        // The tour's: of its region, named after it.
        let region = [GROUPED, OTHER][season.tour];
        let named = TourName {
            contest: 33,
            name: tours[season.tour].name.clone(),
        };
        assert_eq!(state.world.session.tour, Some(named));
        let tour = teams(33);
        assert_eq!(tour[0], coach);
        assert!(
            tour[1..3]
                .iter()
                .all(|team| team.to_be_bytes()[0] == region),
            "{tour:x?}"
        );
        // A world of no tours: refused.
        world.friendlies.tours = &[];
        let refused = friendlies(&mut state, &world, coach, &mut rng);
        assert_eq!(refused, Err(NationalSeasonError::NoTour));
    }

    /// Upstream's tour's price cap (`pickRandomNationalTeamId(0, 0x31, …)`), apart from ours.
    const UPSTREAM_TOUR_CAP: u16 = 0x31;

    #[test]
    fn a_tour_s_teams_are_priced_to_its_cap() {
        let regions = regions();
        // Of the tour's region, one at the cap, one past it.
        let national: Vec<NationalTeam> = [UPSTREAM_TOUR_CAP, UPSTREAM_TOUR_CAP + 1]
            .into_iter()
            .zip(0..)
            .map(|(skill, ordinal)| NationalTeam {
                team: u16::from_be_bytes([GROUPED, ordinal]),
                nationality: 0,
                club_file: 0,
                skill,
            })
            .collect();
        let mut world = world(&regions, &[], &national);
        world.friendlies.tour = DrawnContest {
            index: 33,
            teams: 2,
        };
        let tours = [RegionTour {
            file: GROUPED,
            name: Vec::new(),
        }];
        world.friendlies.tours = &tours;
        for seed in 0..16 {
            let mut state = career();
            state.contests.team_lists = vec![vec![0; 8]; 34].into();
            let mut rng = Rng::default();
            rng.primary = openswos_rng::Generator::new(seed, seed);
            let coach = u16::from_be_bytes([OTHER, 9]);
            friendlies(&mut state, &world, coach, &mut rng).expect("drawn");
            assert_eq!(
                state.contests.team_lists[33][2..4],
                [GROUPED, 0],
                "seed {seed}"
            );
        }
    }
}
