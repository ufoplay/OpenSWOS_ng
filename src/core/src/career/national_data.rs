//! A national coach's seasons as a world's data (docs/PLAN.md M7 #9b3): its national teams
//! (`competitions/national_teams.json`) and its seasons' tables (`rules/national_seasons.json`)
//! made into what the career reads ([`NationalWorld`], [`NationalTables`], the job offers'
//! national teams): each copy named its career contest, each count its record's as upstream
//! reads it (a cup's round captions' base, a tournament's first stage's teams).

use thiserror::Error;

use openswos_competitions_json_resource::SymbolId;
use openswos_world_rules_resource::{
    NationalCompetitions, Pick, PickList, PickMark, QualifyingCount, RegionCompetitions,
};

use super::national::NationalTeam;
use super::national_cycles::NationalCycles;
use super::national_season::{
    ContinentalPicks, DrawnContest, Friendlies, GROUPS, GroupedPicks, Groups, NationalWorld, Picks,
    QualifyingTeams, Region, RegionPicks, RegionQualifying, RegionTour, WorldCupQualifying,
};
use super::new_season::{CYCLES, KIND_SEASONS, NationalTables};
use super::state::CupPick;
use crate::competition::running::RunningCompetition;
use crate::world::{CompetitionRef, World};

/// A national team's clubs' file of none (`teamFileId` 0xFF).
const NO_CLUB_FILE: u8 = 0xFF;

/// A cycle's World Cup's qualifying team of none (upstream's -1).
const NO_TEAM: u16 = u16::MAX;

/// The regions' first file: the season kinds are by region from it (upstream
/// `_careerTeamFlagsByRegionTable`, indexed by the file less 0x50).
const FIRST_REGION: u8 = 0x50;

/// Why a world's national coach's seasons are not the career's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NationalDataError {
    /// The world has no national coach's seasons.
    #[error("the world has no rules/national_seasons.json")]
    NoSeasons,
    /// The world has no national teams.
    #[error("the world has no competitions/national_teams.json")]
    NoTeams,
    /// Its national teams give no job offers' pick (upstream keeps its compiled one).
    #[error("the national teams give no job offers' pick")]
    NoJobOfferPick,
    /// More national teams counted or drawn among than its records (upstream reads past them).
    #[error("{0} national teams counted or drawn among: past the records")]
    PastRecords(u16),
    /// A copy no career contest's.
    #[error("{0}: no career contest's copy")]
    NoContest(String),
    /// A career contest past a byte's index.
    #[error("{0}: a career contest past 255")]
    ContestIndex(String),
    /// A count's record of another kind than upstream reads it of.
    #[error("{0}: its record is not one whose count upstream reads")]
    Kind(String),
    /// Groups not of upstream's eight.
    #[error("{0} qualifying groups: upstream's are 8")]
    Groups(usize),
    /// A region's season kinds not of upstream's twenty seasons.
    #[error("file {0}'s season kinds are not 20")]
    Kinds(u8),
    /// The regions not those from the first's file in turn (the season kinds' table's).
    #[error("the regions are not the files from 0x50 in turn")]
    Regions,
    /// Cycles not of upstream's five.
    #[error("{0} cycles: upstream's are 5")]
    Cycles(usize),
}

/// A world's national coach's seasons, as the career reads them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NationalData {
    /// The national teams.
    teams: Vec<NationalTeam>,
    /// Those the job offers count.
    counted: usize,
    /// Those the friendlies' teams are drawn among.
    drawn: usize,
    /// Those a national job is drawn among.
    job_offer_pick: u16,
    /// The seasons national teams hire in.
    hiring: (u32, u32),
    /// The regions.
    regions: Vec<Region>,
    /// The World Cup's qualifying: the grouped region's file, its groups.
    world_cup: (u8, Groups),
    /// The other regions' qualifications.
    qualifications: Vec<RegionQualifying>,
    /// The friendly, the invitation tournament, the tour.
    friendlies: [DrawnContest; 3],
    /// The tours one is drawn among.
    tours: Vec<RegionTour>,
    /// The friendly's competition's id (its record's `compId`).
    friendly_comp_id: u8,
    /// The tour's competition's id (its record's `compId`).
    tour_comp_id: u8,
    /// Each region's season kinds, by the regions' files from [`FIRST_REGION`].
    kinds: Vec<[u8; KIND_SEASONS]>,
    /// Each cycle's qualifying teams.
    cycles: [(u16, u16); CYCLES],
    /// The world's own national competitions (none: the game's draws).
    competitions: Option<NationalCompetitions>,
}

impl NationalData {
    /// The national coach's seasons of `world`.
    ///
    /// # Errors
    ///
    /// A [`NationalDataError`].
    pub fn of_world(world: &World) -> Result<Self, NationalDataError> {
        let seasons = world
            .national_seasons()
            .ok_or(NationalDataError::NoSeasons)?;
        let file = world.national_teams().ok_or(NationalDataError::NoTeams)?;
        let teams: Vec<NationalTeam> = file
            .records()
            .iter()
            .map(|record| NationalTeam {
                team: u16::from_be_bytes(record.team.to_bytes()),
                nationality: record.nationality.0,
                club_file: record.club_file.map_or(NO_CLUB_FILE, |file| file.0),
                skill: record.skill,
            })
            .collect();
        let job_offer_pick = file
            .job_offer_pick()
            .ok_or(NationalDataError::NoJobOfferPick)?
            .records();
        let within = |count: Option<u16>| -> Result<usize, NationalDataError> {
            let Some(count) = count else {
                return Ok(teams.len());
            };
            let at = usize::from(count);
            if at > teams.len() {
                return Err(NationalDataError::PastRecords(count));
            }
            Ok(at)
        };
        let (counted, drawn) = (within(seasons.counted)?, within(seasons.drawn)?);
        let resolver = Resolver { world };
        let regions = seasons
            .regions
            .iter()
            .map(|region| resolver.region(region))
            .collect::<Result<Vec<_>, _>>()?;
        let mut kinds = Vec::with_capacity(seasons.regions.len());
        let mut files: Vec<(u8, [u8; KIND_SEASONS])> = seasons
            .regions
            .iter()
            .map(|region| {
                let kinds: [u8; KIND_SEASONS] = region
                    .season_kinds
                    .as_slice()
                    .try_into()
                    .map_err(|_| NationalDataError::Kinds(region.file.0))?;
                Ok((region.file.0, kinds))
            })
            .collect::<Result<_, NationalDataError>>()?;
        files.sort_unstable_by_key(|&(file, _)| file);
        for (at, (file, region)) in files.into_iter().enumerate() {
            if usize::from(file.wrapping_sub(FIRST_REGION)) != at || file < FIRST_REGION {
                return Err(NationalDataError::Regions);
            }
            kinds.push(region);
        }
        let qualifications = seasons
            .world_cup
            .regions
            .iter()
            .map(|qualifying| {
                Ok(RegionQualifying {
                    file: qualifying.file.0,
                    contest: resolver.contest(&qualifying.contest)?,
                    teams: resolver.qualifying_teams(&qualifying.contest, qualifying.teams)?,
                })
            })
            .collect::<Result<_, NationalDataError>>()?;
        let friendlies = &seasons.friendlies;
        let cycles: [(u16, u16); CYCLES] = seasons
            .cycles
            .iter()
            .map(|cycle| (cycle.world_cup.unwrap_or(NO_TEAM), cycle.championship))
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| NationalDataError::Cycles(seasons.cycles.len()))?;
        Ok(Self {
            teams,
            counted,
            drawn,
            job_offer_pick,
            hiring: (seasons.hiring[0], seasons.hiring[1]),
            regions,
            world_cup: (
                seasons.world_cup.file.0,
                resolver.groups(&seasons.world_cup.groups)?,
            ),
            qualifications,
            friendlies: [
                resolver.drawn(&friendlies.friendly)?,
                resolver.drawn(&friendlies.invitation)?,
                resolver.drawn(&friendlies.tour)?,
            ],
            tours: friendlies
                .tours
                .iter()
                .map(|tour| RegionTour {
                    file: tour.file.0,
                    name: tour.name.as_bytes().to_vec(),
                })
                .collect(),
            friendly_comp_id: world
                .header(resolver.record(&friendlies.friendly)?)
                .comp_id
                .byte(),
            tour_comp_id: world
                .header(resolver.record(&friendlies.tour)?)
                .comp_id
                .byte(),
            kinds,
            cycles,
            competitions: world.national_competitions().cloned(),
        })
    }

    /// The national coach's season's world ([`NationalWorld`]): the friendlies' teams drawn
    /// among the first so many national teams.
    #[must_use]
    pub fn world(&self) -> NationalWorld<'_> {
        let (file, groups) = self.world_cup;
        let [friendly, invitation, tour] = self.friendlies;
        NationalWorld {
            national: &self.teams[..self.drawn],
            regions: &self.regions,
            world_cup: WorldCupQualifying {
                file,
                groups,
                regions: &self.qualifications,
            },
            friendlies: Friendlies {
                friendly,
                invitation,
                tour,
                tours: &self.tours,
            },
            cycles: self.cycles(),
        }
    }

    /// The world's own national competitions' cycles ([`NationalCycles`]), their groups the
    /// World Cup's and the grouped region's championship's: none for a world without them or
    /// without a grouped region.
    #[must_use]
    pub fn cycles(&self) -> Option<NationalCycles<'_>> {
        let competitions = self.competitions.as_ref()?;
        let championship = self.regions.iter().find_map(|region| match &region.picks {
            RegionPicks::Grouped { groups, .. } => Some(groups.contests),
            RegionPicks::Continental(_) => None,
        })?;
        let (_, world_cup) = self.world_cup;
        Some(NationalCycles {
            competitions,
            world_cup_groups: world_cup.contests,
            championship_groups: championship,
        })
    }

    /// A national coach's new season's tables ([`NationalTables`]).
    #[must_use]
    pub fn tables(&self) -> NationalTables<'_> {
        NationalTables {
            kinds: &self.kinds,
            cycles: self.cycles,
            world: self.world(),
        }
    }

    /// The national teams the job offers count.
    #[must_use]
    pub fn teams(&self) -> &[NationalTeam] {
        &self.teams[..self.counted]
    }

    /// The national teams a national job is drawn among (`_nat_teams_rand_limit1`).
    #[must_use]
    pub fn job_offer_pick(&self) -> u16 {
        self.job_offer_pick
    }

    /// Whether `competition` is the friendly (upstream's `namePtr == _aFriendly`: a
    /// competition started from the friendly's record, of its id), whose calendar rows mark
    /// the coach's side.
    #[must_use]
    pub fn is_friendly(&self, competition: &RunningCompetition) -> bool {
        competition.comp_id() == self.friendly_comp_id
    }

    /// Whether `competition` is a tour (upstream `Career_IsTourName`: its name one of the regions'
    /// tours', `_tourStringTable`, which only the tour's copy is given, as a national coach's
    /// season sets it up): a competition started from the tour's record, of its id.
    #[must_use]
    pub fn is_tour(&self, competition: &RunningCompetition) -> bool {
        competition.comp_id() == self.tour_comp_id
    }

    /// The seasons national teams hire in: the first region's file's, the others'.
    #[must_use]
    pub fn hiring(&self) -> (u32, u32) {
        self.hiring
    }

    /// Whether team file `file` is national teams' (upstream's 0x50 to 0x55): a region's.
    #[must_use]
    pub fn is_national_file(&self, file: u8) -> bool {
        self.regions.iter().any(|region| region.file == file)
    }
}

/// The world's copies and records, for the tables' names and counts.
struct Resolver<'a> {
    /// The world.
    world: &'a World,
}

impl Resolver<'_> {
    /// The career contest whose copy is `copy`, by its index.
    fn contest(&self, copy: &SymbolId) -> Result<u8, NationalDataError> {
        let at = self
            .world
            .career()
            .iter()
            .position(|contest| contest.copy.as_ref() == Some(copy))
            .ok_or_else(|| NationalDataError::NoContest(copy.0.clone()))?;
        u8::try_from(at).map_err(|_| NationalDataError::ContestIndex(copy.0.clone()))
    }

    /// The record of the copy `copy`'s career contest.
    fn record(&self, copy: &SymbolId) -> Result<CompetitionRef, NationalDataError> {
        let at = self.contest(copy)?;
        self.world
            .career()
            .get(usize::from(at))
            .and_then(|contest| contest.competition)
            .ok_or_else(|| NationalDataError::NoContest(copy.0.clone()))
    }

    /// The count a cup's record of copy `copy` gives (its round captions' base,
    /// `roundStringBase`, which upstream reads as its teams).
    fn cup_count(&self, copy: &SymbolId) -> Result<u8, NationalDataError> {
        match self.record(copy)? {
            CompetitionRef::Cup(cup) => Ok(self.world.cup(cup).record.round_string_base.byte()),
            CompetitionRef::League(_)
            | CompetitionRef::Tournament(_)
            | CompetitionRef::Playoff(_) => Err(NationalDataError::Kind(copy.0.clone())),
        }
    }

    /// A qualification's teams: a tournament's its first stage's, a cup's its round captions'
    /// base; its hosts' a cup's.
    fn qualifying_teams(
        &self,
        copy: &SymbolId,
        count: QualifyingCount,
    ) -> Result<QualifyingTeams, NationalDataError> {
        match (count, self.record(copy)?) {
            (QualifyingCount::Hosts, _) => Ok(QualifyingTeams::Hosts(self.cup_count(copy)?)),
            (QualifyingCount::Record, CompetitionRef::Cup(_)) => {
                Ok(QualifyingTeams::Fixed(self.cup_count(copy)?.cast_signed()))
            }
            (QualifyingCount::Record, CompetitionRef::Tournament(tournament)) => self
                .world
                .tournament(tournament)
                .record
                .rounds
                .first()
                .map(|stage| QualifyingTeams::Fixed(stage.team_count.byte().cast_signed()))
                .ok_or_else(|| NationalDataError::Kind(copy.0.clone())),
            (QualifyingCount::Record, CompetitionRef::League(_) | CompetitionRef::Playoff(_)) => {
                Err(NationalDataError::Kind(copy.0.clone()))
            }
        }
    }

    /// Qualifying groups of the copies `copies`: their contests, the first's count each but the
    /// last's, the last's.
    fn groups(&self, copies: &[SymbolId]) -> Result<Groups, NationalDataError> {
        let [first, .., last] = copies else {
            return Err(NationalDataError::Groups(copies.len()));
        };
        let contests: [u8; GROUPS] = copies
            .iter()
            .map(|copy| self.contest(copy))
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| NationalDataError::Groups(copies.len()))?;
        Ok(Groups {
            contests,
            size: self.cup_count(first)?,
            last: self.cup_count(last)?,
        })
    }

    /// A contest whose teams the season draws, of copy `copy`.
    fn drawn(&self, copy: &SymbolId) -> Result<DrawnContest, NationalDataError> {
        Ok(DrawnContest {
            index: self.contest(copy)?,
            teams: self.cup_count(copy)?.cast_signed(),
        })
    }

    /// A list's entries.
    fn picks(&self, list: &PickList) -> Result<Picks, NationalDataError> {
        let pick = |pick: &Pick| -> Result<CupPick, NationalDataError> {
            Ok(match pick {
                Pick::Mark(PickMark::Division) => CupPick::Division,
                Pick::Mark(PickMark::End) => CupPick::End,
                Pick::Mark(PickMark::None) => CupPick::Empty,
                Pick::Contest(copy) => CupPick::Contest(self.contest(copy)?),
            })
        };
        let [a, b, c, d, e] = list;
        Ok([pick(a)?, pick(b)?, pick(c)?, pick(d)?, pick(e)?])
    }

    /// A region of the file's.
    fn region(
        &self,
        region: &openswos_world_rules_resource::NationalRegion,
    ) -> Result<Region, NationalDataError> {
        let picks = match &region.competitions {
            RegionCompetitions::Grouped(grouped) => RegionPicks::Grouped {
                picks: GroupedPicks {
                    world_cup: self.picks(&grouped.world_cup)?,
                    world_cup_invite: self.picks(&grouped.world_cup_invite)?,
                    championship: self.picks(&grouped.championship)?,
                    championship_invite: self.picks(&grouped.championship_invite)?,
                    world_qualifying_host: self.picks(&grouped.world_qualifying_host)?,
                    world_qualifying: self.picks(&grouped.world_qualifying)?,
                    qualifying_host: self.picks(&grouped.qualifying_host)?,
                    qualifying: self.picks(&grouped.qualifying)?,
                },
                groups: self.groups(&grouped.groups)?,
            },
            RegionCompetitions::Continental(continental) => {
                RegionPicks::Continental(ContinentalPicks {
                    world_cup: self.picks(&continental.world_cup)?,
                    world_cup_invite: self.picks(&continental.world_cup_invite)?,
                    cup_finalist: self.picks(&continental.cup_finalist)?,
                    cup_non_finalist: self.picks(&continental.cup_non_finalist)?,
                    cup: self.picks(&continental.cup)?,
                    invite: self.picks(&continental.invite)?,
                })
            }
        };
        Ok(Region {
            file: region.file.0,
            picks,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use openswos_national_teams_json_resource::{NationalTeamRecord, NationalTeams};
    use openswos_test_utils::world_1996_97_path;
    use openswos_world_package_resource::{PackageFiles, WorldPackage};

    /// A `WORLD.ini` for the committed package (its fingerprint not read here).
    const WORLD_INI: &str = "tag = 9697\nname = World 1996-97\nfingerprint = 0000000000000000\n";

    /// The original's national teams: those counted, those the friendlies are drawn among,
    /// those a job is drawn among (`_numNationalTeams`, `_natTeamsRandLimit2`,
    /// `_nat_teams_rand_limit1`).
    const COUNTED: usize = 63;

    /// See [`COUNTED`].
    const DRAWN: usize = 142;

    /// See [`COUNTED`].
    const JOB_OFFER_PICK: u16 = 41;

    /// The national teams of a world's own file in the test of one.
    const OWN_TEAMS: usize = 2;

    /// The regions: Europe's, Africa's, South America's, North America's, Asia's, Oceania's.
    const REGIONS: usize = 6;

    /// The first cycle's championship's qualifying team (`_seasonCycleNationalFlagsB[0]`).
    const FIRST_CHAMPIONSHIP: u16 = 0x5005;

    /// The World Cup's qualifying groups' teams, the last's (their records' round captions'
    /// base).
    const GROUP_TEAMS: u8 = 6;

    /// World 1996-97's committed package.
    pub(crate) fn package_1996_97() -> WorldPackage {
        let mut files = PackageFiles::read_dir(&world_1996_97_path()).expect("the package");
        files
            .insert("WORLD.ini", WORLD_INI.as_bytes().to_vec())
            .expect("a safe path");
        WorldPackage::from_files(&files)
            .expect("the package opens")
            .package
    }

    /// World 1996-97's committed package's world.
    pub(crate) fn world_1996_97() -> World {
        World::from_package(&package_1996_97()).expect("a valid world")
    }

    #[test]
    fn world_1996_97_s_national_seasons_are_the_original_s() {
        let world = world_1996_97();
        let data = NationalData::of_world(&world).expect("its national seasons");
        assert_eq!(data.teams().len(), COUNTED, "counted");
        assert_eq!(data.world().national.len(), DRAWN, "drawn among");
        assert_eq!(data.job_offer_pick(), JOB_OFFER_PICK);
        let tables = data.tables();
        assert_eq!(tables.kinds.len(), REGIONS);
        assert_eq!(tables.cycles[0], (NO_TEAM, FIRST_CHAMPIONSHIP));
        let groups = tables.world.world_cup.groups;
        assert_eq!((groups.size, groups.last), (GROUP_TEAMS, GROUP_TEAMS));
        assert_eq!(tables.world.regions.len(), REGIONS);
    }

    #[test]
    fn a_world_s_national_teams_files_are_its_regions() {
        let data = NationalData::of_world(&world_1996_97()).expect("its national seasons");
        let first = FIRST_REGION;
        let last = first + u8::try_from(REGIONS - 1).expect("6");
        for file in [first, first + 1, last] {
            assert!(data.is_national_file(file), "{file:#04x}");
        }
        for file in [0, first - 1, last + 1, u8::MAX] {
            assert!(!data.is_national_file(file), "{file:#04x}");
        }
    }

    #[test]
    fn the_friendly_is_known_by_its_record_s_id() {
        let world = world_1996_97();
        let data = NationalData::of_world(&world).expect("its national seasons");
        let friendly = world
            .competition(&SymbolId("_friendly".to_owned()))
            .expect("the friendly");
        let mut competition =
            RunningCompetition::from_image(&[0; crate::competition::running::IMAGE_LEN]);
        competition.set_comp_id(world.header(friendly).comp_id.byte());
        assert!(data.is_friendly(&competition));
        competition.set_comp_id(competition.comp_id().wrapping_add(1));
        assert!(!data.is_friendly(&competition));
    }

    #[test]
    fn a_tour_is_known_by_its_record_s_id() {
        let world = world_1996_97();
        let data = NationalData::of_world(&world).expect("its national seasons");
        let [tour, friendly] = ["_tour", "_friendly"].map(|id| {
            world
                .competition(&SymbolId(id.to_owned()))
                .map(|record| world.header(record).comp_id.byte())
                .expect("a record")
        });
        let mut competition =
            RunningCompetition::from_image(&[0; crate::competition::running::IMAGE_LEN]);
        competition.set_comp_id(tour);
        assert!(data.is_tour(&competition));
        assert!(!data.is_friendly(&competition));
        competition.set_comp_id(friendly);
        assert!(!data.is_tour(&competition));
    }

    #[test]
    fn a_world_s_own_national_teams_are_all_counted_and_drawn_among() {
        let mut package = package_1996_97();
        let document = package.national_teams.as_mut().expect("its national teams");
        let records = document.teams.records();
        let [first, second, ..] = records else {
            panic!("its records");
        };
        let homeless = NationalTeamRecord {
            club_file: None,
            ..*second
        };
        let pick = document.teams.job_offer_pick();
        document.teams =
            NationalTeams::new(vec![*first, homeless], None, pick).expect("national teams");
        let seasons = package
            .rules
            .national_seasons
            .as_mut()
            .expect("its seasons");
        (seasons.counted, seasons.drawn) = (None, None);
        let world = World::from_package(&package).expect("a valid world");
        let data = NationalData::of_world(&world).expect("its national seasons");
        assert_eq!(data.teams().len(), OWN_TEAMS, "all counted");
        assert_eq!(data.world().national.len(), OWN_TEAMS, "all drawn among");
        assert_eq!(
            data.teams()[1].club_file,
            NO_CLUB_FILE,
            "a nation of no clubs' file"
        );
        // More counted than its records: upstream reads past them.
        let seasons = package
            .rules
            .national_seasons
            .as_mut()
            .expect("its seasons");
        seasons.drawn = Some(u16::try_from(OWN_TEAMS + 1).expect("few"));
        let world = World::from_package(&package).expect("a valid world");
        assert!(matches!(
            NationalData::of_world(&world),
            Err(NationalDataError::PastRecords(_))
        ));
    }

    #[test]
    fn a_world_without_them_has_none() {
        let world = World::from_package(&crate::fixture::package()).expect("a valid world");
        assert_eq!(
            NationalData::of_world(&world),
            Err(NationalDataError::NoSeasons)
        );
    }
}
