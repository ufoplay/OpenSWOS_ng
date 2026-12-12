//! `openswos_core::career::national_season` against upstream's src/career_season.c
//! `Career_SetCupPickList_ForSelectedRegion`: upstream's regions' competitions' lists, qualifying
//! groups, contests' records and national teams as the world's; random national teams' files (each
//! about as many teams as its qualification takes, their prices random), a random national coach
//! (of a region's file mostly, his team in it mostly; now and then of no region's), random hosts
//! (his team now and then, the holder the host now and then), a random season's kind (each of
//! upstream's mostly, any byte now and then) and first stages pending, his team's prices random,
//! the contests' lists, counts and competitions random, both generators random: the tour's region,
//! each halt, the generators and the career after alike. Cases ours refuses (a file's sorted teams
//! run out, no national team left to draw: upstream reads past its sort or draws forever) are left
//! out. And `restore_pick_list` against `Career_RestoreCupPickListWithoutDraw` (a load whose save
//! keeps no pick list): the coach's team listed in one of the groups' or qualifications' lists at
//! a random place, its season's kind mostly that contest's qualifying's (his team the grouped
//! region's for the championship's), and in a few others; the kept counts small mostly; cases ours
//! refuses (a list read past its end) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_common::TeamFileNumber;
use openswos_core::career::match_stats::Game;
use openswos_core::career::national::NationalTeam;
use openswos_core::career::national_cycles::NationalCycles;
use openswos_core::career::national_data::NationalData;
use openswos_core::career::national_season::{
    ContinentalPicks, DrawnContest, Friendlies, GROUPS, GroupedPicks, Groups, NationalSeasonError,
    NationalWorld, Picks, QualifyingTeams, Region, RegionPicks, RegionQualifying, RegionTour,
    WorldCupQualifying, restore_pick_list, set_up_season,
};
use openswos_core::career::state::{CareerState, Contests, CupPick, Markets, SeasonTotals, Teams};
use openswos_core::career::team_file::{TeamFiles, TeamReader};
use openswos_core::career::world_components::WorldSession;
use openswos_core::competition::team_pool::TeamPools;
use openswos_core::competition::value::VALUED_PLAYERS;
use openswos_core::sim::{CAREER_RECORD_LEN, MatchTeam, RECORD_LEN};
use openswos_core::world::TEAM_FILES;
use openswos_oracle::Oracle;
use openswos_oracle::career::NationalTables;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use openswos_world_rules_resource::NationalCompetitions;
use proptest::prelude::*;

/// The national teams' files: Europe's, Africa's, South America's, North America's, Asia's,
/// Oceania's (upstream's 0x50 to 0x55, the tours' names' order).
const REGIONS: [u8; 6] = [0x50, 0x51, 0x52, 0x53, 0x54, 0x55];

/// See [`REGIONS`].
const EUROPE: u8 = REGIONS[0];

/// A club's file of no region (England's).
const CLUBS: u8 = 0x0A;

/// The teams each region's file holds about (its qualification's and its hosts'): Europe's, then
/// as [`REGIONS`].
const TEAMS: [usize; 6] = [51, 35, 11, 15, 27, 7];

/// The fewest and most teams a file is drawn short of or past [`TEAMS`].
const SHORT: usize = 3;

/// See [`SHORT`].
const PAST: usize = 9;

/// The seasons' kinds of upstream's cycle (`_someTeamFlags`): a World Cup's, its qualifying's, a
/// championship's, its qualifying's, none, two at once.
const KINDS: [u8; 6] = [0x80, 0x40, 0x02, 0x01, 0, 0xC0];

/// A season's kind (`_someTeamFlags`): the World Cup's qualifying.
const WORLD_QUALIFYING: u8 = 0x40;

/// See [`WORLD_QUALIFYING`]: the championship's qualifying.
const CHAMPIONSHIP_QUALIFYING: u8 = 0x01;

/// A record's kind, its teams if a cup's and if a tournament's (a qualification's: `type`,
/// `roundStringBase`, its first stage's teams).
const KIND_AT: usize = 1;

/// See [`KIND_AT`].
const CUP_TEAMS_AT: usize = 0xD;

/// See [`KIND_AT`].
const STAGE_TEAMS_AT: usize = 0xF;

/// A tournament's kind (`type` 2).
const TOURNAMENT: u8 = 2;

/// The regions' lists in upstream's table: Europe's eight, then each other's six, in
/// [`NationalTables`]' order: South America's, Africa's, Asia's, North America's, Oceania's.
const GROUPED_LISTS: usize = 8;

/// See [`GROUPED_LISTS`].
const CONTINENTAL_LISTS: usize = 6;

/// See [`GROUPED_LISTS`].
const CONTINENTS: [u8; 5] = [0x52, 0x51, 0x54, 0x53, 0x55];

/// The other regions' qualifications in the order upstream fills them, by their copies' names
/// (`setupWorldCupQualifyingGroups`), their files.
const QUALIFICATIONS: [(&str, u8); 5] = [
    ("_northAmericaWorldCupQualificationCopy", 0x53),
    ("_southAmericaWorldCupQualificationCopy", 0x52),
    ("_africaWorldCupQualificationCopy", 0x51),
    ("_asiaWorldCupQualificationCopy", 0x54),
    ("_oceaniaWorldCupQualificationCopy", 0x55),
];

/// The qualification whose teams its hosts count (Oceania's).
const HOSTS_COUNTED: &str = "_oceaniaWorldCupQualificationCopy";

/// A world of the test's files, amending none.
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

/// A team record of `file`'s `ordinal`, its valued players' `prices`, the rest `bytes`.
fn national_team(file: u8, ordinal: u8, (bytes, prices): (&[u8], &[u8])) -> [u8; RECORD_LEN] {
    let mut record: [u8; RECORD_LEN] = bytes.try_into().expect("a record");
    record[0] = file;
    record[1] = ordinal;
    let mut team = MatchTeam::selected(&record);
    for (slot, &price) in prices.iter().enumerate() {
        team.set_price(slot, price.cast_signed());
    }
    team.image().try_into().expect("a record")
}

/// A region's file: about [`TEAMS`]' teams, each its own ordinal, its prices random (now and then
/// all one, so that teams keep their ordinals' order).
fn file(at: usize) -> impl Strategy<Value = Vec<[u8; RECORD_LEN]>> {
    let teams = TEAMS[at];
    (
        prop::collection::vec(
            (
                prop::collection::vec(any::<u8>(), RECORD_LEN),
                prop::collection::vec(prop_oneof![10 => 0..50u8, 1 => any::<u8>()], VALUED_PLAYERS),
            ),
            teams - SHORT..=teams + PAST,
        ),
        prop::option::weighted(0.3, 0..50u8),
    )
        .prop_map(move |(teams, flat)| {
            teams
                .iter()
                .zip(0..)
                .map(|((bytes, prices), ordinal)| {
                    let prices =
                        flat.map_or_else(|| prices.clone(), |price| vec![price; VALUED_PLAYERS]);
                    national_team(REGIONS[at], ordinal, (bytes, &prices))
                })
                .collect()
        })
}

/// A team's number: of a region's file, a small ordinal (in its file mostly).
fn team() -> impl Strategy<Value = u16> {
    (
        prop::sample::select(REGIONS.to_vec()),
        prop_oneof![5 => 0..20u8, 1 => any::<u8>()],
    )
        .prop_map(|(file, ordinal)| u16::from_be_bytes([file, ordinal]))
}

/// The career contest whose copy is `name`'s index.
fn contest(name: &str) -> u8 {
    let at = squad_names::WORLD
        .career()
        .iter()
        .position(|contest| {
            contest
                .copy
                .as_ref()
                .is_some_and(|copy| copy.as_str() == name)
        })
        .unwrap_or_else(|| panic!("{name}: a career contest"));
    u8::try_from(at).expect("few contests")
}

/// The picks of upstream's ids.
fn picks(ids: [i32; 5]) -> Picks {
    ids.map(|id| CupPick::of_id(id).expect("a contest's or a mark's"))
}

/// The contests of upstream's groups' ids.
fn group_contests(ids: [i32; GROUPS]) -> [u8; GROUPS] {
    ids.map(|id| u8::try_from(id).expect("a contest's"))
}

/// The world's regions, qualifications and friendlies, from upstream's tables and the contests'
/// records (`templates`).
struct World {
    /// The regions.
    regions: Vec<Region>,
    /// The World Cup's groups.
    groups: Groups,
    /// The other regions' qualifications.
    qualifications: Vec<RegionQualifying>,
    /// The friendlies.
    friendlies: [DrawnContest; 3],
}

/// A cup's teams by its record (`roundStringBase`).
fn cup_teams(templates: &[Vec<u8>], contest: u8) -> i8 {
    templates[usize::from(contest)][CUP_TEAMS_AT].cast_signed()
}

/// The world of upstream's `tables` and contests' `templates`.
fn world_of(tables: &NationalTables, templates: &[Vec<u8>]) -> World {
    let grouped = &tables.picks[..GROUPED_LISTS];
    let lists = |at: usize| picks(grouped[at]);
    let championship = group_contests(tables.championship_groups);
    let mut regions = vec![Region {
        file: EUROPE,
        picks: RegionPicks::Grouped {
            picks: GroupedPicks {
                world_cup: lists(0),
                world_cup_invite: lists(1),
                championship: lists(2),
                championship_invite: lists(3),
                world_qualifying_host: lists(4),
                world_qualifying: lists(5),
                qualifying_host: lists(6),
                qualifying: lists(7),
            },
            groups: Groups {
                contests: championship,
                size: cup_teams(templates, championship[0]).cast_unsigned(),
                last: cup_teams(templates, championship[GROUPS - 1]).cast_unsigned(),
            },
        },
    }];
    for (continent, lists) in CONTINENTS
        .iter()
        .zip(tables.picks[GROUPED_LISTS..].chunks(CONTINENTAL_LISTS))
    {
        regions.push(Region {
            file: *continent,
            picks: RegionPicks::Continental(ContinentalPicks {
                world_cup: picks(lists[0]),
                world_cup_invite: picks(lists[1]),
                cup_finalist: picks(lists[2]),
                cup_non_finalist: picks(lists[3]),
                cup: picks(lists[4]),
                invite: picks(lists[5]),
            }),
        });
    }
    let world_groups = group_contests(tables.world_groups);
    let qualifications = QUALIFICATIONS
        .iter()
        .map(|&(name, file)| {
            let index = contest(name);
            let record = &templates[usize::from(index)];
            let teams = if name == HOSTS_COUNTED {
                QualifyingTeams::Hosts(record[CUP_TEAMS_AT])
            } else if record[KIND_AT] == TOURNAMENT {
                QualifyingTeams::Fixed(record[STAGE_TEAMS_AT].cast_signed())
            } else {
                QualifyingTeams::Fixed(record[CUP_TEAMS_AT].cast_signed())
            };
            RegionQualifying {
                file,
                contest: index,
                teams,
            }
        })
        .collect();
    let drawn = |name: &str| {
        let index = contest(name);
        DrawnContest {
            index,
            teams: cup_teams(templates, index),
        }
    };
    World {
        regions,
        groups: Groups {
            contests: world_groups,
            size: cup_teams(templates, world_groups[0]).cast_unsigned(),
            last: cup_teams(templates, world_groups[GROUPS - 1]).cast_unsigned(),
        },
        qualifications,
        friendlies: [
            drawn("_friendlyCopy"),
            drawn("_invitationTournamentCopy"),
            drawn("_tourCopy"),
        ],
    }
}

/// The coach's season: his team (of no region's file now and then), the hosts (his team now and
/// then, the holder the host now and then), the season's kind, its first stages pending.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    (
        (
            prop_oneof![10 => team(), 1 => any::<u8>().prop_map(|ordinal| u16::from_be_bytes([CLUBS, ordinal]))],
            prop_oneof![10 => prop::sample::select(KINDS.to_vec()), 1 => any::<u8>()],
            (0..2u16, 0..2u16),
        ),
        (
            prop::option::weighted(0.8, team()),
            prop::option::weighted(0.8, team()),
            prop::option::weighted(0.8, team()),
            (prop::array::uniform4(prop::bool::weighted(0.15)), prop::bool::weighted(0.2), 0..20u8),
        ),
    )
        .prop_map(|((coach, kind, (world, championship)), (holder, host, euro, ([coach_holds, coach_hosts, coach_euro, held_hosts], next_hosts, ordinal)))| {
            // Each host the coach's team now and then, the holder the host now and then; now and
            // then both European, the host the holder's next (the two met in a row in a file of
            // one price, as the groups are filled).
            let or_coach = |team: Option<u16>, his: bool| if his { coach } else { team.unwrap_or(0) };
            let (holder, host) = if next_hosts {
                let holder = u16::from_be_bytes([EUROPE, ordinal]);
                (holder, holder + 1)
            } else {
                let holder = or_coach(holder, coach_holds);
                (holder, if held_hosts { holder } else { or_coach(host, coach_hosts) })
            };
            CareerScalars {
                is_national_selector: 1,
                sel_team_number: coach,
                some_team_flags: kind,
                qualifying_stage_1_pending_flag0: world,
                qualifying_stage_1_pending_flag1: championship,
                world_cup_host_team: holder,
                world_cup_qualifying_team: host,
                euro_championship_qual_team: or_coach(euro, coach_euro),
                current_match_players: (0..32).collect(),
                ..CareerScalars::default()
            }
        })
}

/// A pick of the contests or a mark.
fn pick() -> impl Strategy<Value = CupPick> {
    prop_oneof![
        Just(CupPick::Empty),
        Just(CupPick::Division),
        Just(CupPick::End),
        (0..34u8).prop_map(CupPick::Contest),
    ]
}

/// Whether ours refuses for a reason upstream reads past its sort or draws forever for.
fn legitimate(error: NationalSeasonError) -> bool {
    match error {
        NationalSeasonError::Exhausted(_) | NationalSeasonError::NoTeam => true,
        NationalSeasonError::Halt(_)
        | NationalSeasonError::TeamFile(_)
        | NationalSeasonError::Sort(_)
        | NationalSeasonError::Places
        | NationalSeasonError::NoTour
        | NationalSeasonError::List(_) => false,
    }
}

#[test]
fn the_world_s_national_seasons_are_upstream_s() {
    let mut oracle = Oracle::lock();
    let tables = oracle.national_season_tables();
    let templates = oracle.career_contest_templates();
    let world = world_of(&tables, &templates);
    let (national, (picks, counted), hiring) = oracle.national_jobs();
    let national: Vec<NationalTeam> = national
        .into_iter()
        .map(|(team, nationality, club_file, skill)| NationalTeam {
            team,
            nationality,
            club_file,
            skill,
        })
        .collect();
    let drawn = &national[..usize::from(tables.drawn)];
    let [friendly, invitation, tour] = world.friendlies;
    let tours = REGIONS.map(|file| RegionTour {
        file,
        name: tables.tours[usize::from(file - EUROPE)].as_bytes().to_vec(),
    });
    let expected = NationalWorld {
        national: drawn,
        regions: &world.regions,
        world_cup: WorldCupQualifying {
            file: EUROPE,
            groups: world.groups,
            regions: &world.qualifications,
        },
        friendlies: Friendlies {
            friendly,
            invitation,
            tour,
            tours: &tours,
        },
        cycles: None,
    };
    let data = NationalData::of_world(&squad_names::WORLD).expect("its national seasons");
    assert_eq!(data.world(), expected, "the national season's world");
    assert_eq!(
        data.teams(),
        &national[..usize::from(counted)],
        "the national teams counted"
    );
    assert_eq!(data.job_offer_pick(), picks, "the job offers' pick");
    assert_eq!(data.hiring(), hiring, "the seasons they hire in");
}

/// A case's draws: the regions' files, the coach's season and his team's prices, the contests'
/// lists' bytes, counts and picks, both generators' states.
type SeasonCase = (
    Vec<(u8, Vec<[u8; RECORD_LEN]>)>,
    (CareerScalars, Vec<u8>),
    (Vec<u8>, [u8; 2], [CupPick; 5]),
    ((u8, u8, u8), (u8, u8, u8)),
);

/// A drawn file's records.
type Records = Vec<[u8; RECORD_LEN]>;

/// The regions' files of the six drawn.
fn filed(files: (Records, Records, Records, Records, Records, Records)) -> Vec<(u8, Records)> {
    let (europe, africa, south, north, asia, oceania) = files;
    REGIONS
        .into_iter()
        .zip([europe, africa, south, north, asia, oceania])
        .collect()
}

/// The groups' copies' rules' bytes: a win's points, the first division's teams and promoted
/// (`pointsForWin`, `divisions[0].teams`, `.promoted`).
const RULES_AT: [usize; 3] = [11, 13, 14];

/// A national coach's season on both sides, a world's own `cycles` (Europe 1984-85's on
/// upstream's, played while the call runs) if any: the tour's region or the halt, both
/// generators, the career after, the groups' copies' rules alike.
fn season_case(
    (filed, (scalars, prices), (bytes, dynamic, pick_list), (rand, rand2)): SeasonCase,
    cycles: Option<&NationalCompetitions>,
) -> Result<(), TestCaseError> {
    let mut oracle = Oracle::lock();
    let fields = oracle.career_scalar_fields();
    // World 1996-97's data (upstream's tables: `the_world_s_national_seasons_are_upstream_s`).
    let data = NationalData::of_world(&squad_names::WORLD).expect("its national seasons");
    let numbering = squad_names::WORLD.team_numbering().clone();
    let bases = (0..TEAM_FILES)
        .map(|file| numbering.base(TeamFileNumber(u8::try_from(file).expect("a file"))))
        .collect();
    oracle.set_world_team_files(filed.clone(), bases);
    let mut drawn_bytes = bytes.into_iter().cycle();
    let team_lists: Vec<Vec<u8>> = oracle
        .career_contest_list_lengths()
        .into_iter()
        .map(|len| drawn_bytes.by_ref().take(len.unwrap_or_default()).collect())
        .collect();
    let mut club = [0; CAREER_RECORD_LEN];
    club[..2].copy_from_slice(&scalars.sel_team_number.to_be_bytes());
    let mut coach = MatchTeam::selected(club.first_chunk().expect("a record"));
    for (slot, &price) in prices.iter().enumerate() {
        coach.set_price(slot, price.cast_signed());
    }
    club[..RECORD_LEN].copy_from_slice(coach.image());
    let drawn_state = CareerState {
        scalars,
        club: Box::new(club),
        season: SeasonTotals::default(),
        markets: Markets::default(),
        teams: Teams::default(),
        contests: Contests {
            team_lists: team_lists.into(),
            dynamic,
            pick_list,
        },
        seasons: Vec::new().into(),
        world: Default::default(),
    };
    load(&mut oracle, &fields, &drawn_state).map_err(TestCaseError::fail)?;
    let ((seed, xor_index, xor_key), (seed2, xor_index2, xor_key2)) = (rand, rand2);
    oracle.set_rand_state(RandState {
        seed,
        xor_index,
        xor_key,
    });
    oracle.set_rand2_state(RandState {
        seed: seed2,
        xor_index: xor_index2,
        xor_key: xor_key2,
    });
    let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
    let mut national_world = data.world();
    national_world.cycles =
        cycles.map(|competitions| national_cycles(&national_world, competitions));
    let files = Files(filed);
    let reader = TeamReader {
        files: &files,
        numbering: &numbering,
        game: Game::Career,
        auto_advance: false,
    };
    let mut rng = Rng::default();
    rng.primary = Generator {
        seed,
        xor_index,
        xor_key,
    };
    rng.secondary = Generator {
        seed: seed2,
        xor_index: xor_index2,
        xor_key: xor_key2,
    };
    let mut ours = state.clone();
    let expected = match set_up_season(&mut ours, (&national_world, &reader), &mut rng) {
        Ok(season) => Ok(Some(season.tour)),
        Err(NationalSeasonError::Halt(code)) => Err(code),
        Err(error) => {
            prop_assert!(legitimate(error), "refused: {}", error);
            return Ok(());
        }
    };
    let ok = expected.is_ok();
    oracle.play_classic_nationals(cycles.is_some());
    let upstream = oracle.career_national_season();
    oracle.play_classic_nationals(false);
    prop_assert_eq!(upstream, expected, "the tour or the halt");
    if ok {
        let Generator {
            seed,
            xor_index,
            xor_key,
        } = rng.primary;
        prop_assert_eq!(
            oracle.rand_state(),
            RandState {
                seed,
                xor_index,
                xor_key
            },
            "the first generator"
        );
        let Generator {
            seed,
            xor_index,
            xor_key,
        } = rng.secondary;
        prop_assert_eq!(
            oracle.rand2_state(),
            RandState {
                seed,
                xor_index,
                xor_key
            },
            "the second generator"
        );
        ours.scalars.seed_2 = seed;
        ours.scalars.rand_xor_index_2 = xor_index;
        ours.scalars.rand_xor_key_2 = xor_key;
        let session = std::mem::take(&mut ours.world.session);
        let WorldSession {
            national_groups: groups,
            tour,
            ..
        } = session;
        let region = upstream.ok().flatten().expect("the tour's region");
        let tours = data.world().friendlies.tours;
        prop_assert_eq!(
            tour.map(|tour| tour.name),
            Some(tours[region].name.clone()),
            "the tour's name"
        );
        prop_assert_eq!(
            !groups.is_empty(),
            cycles.is_some() && groups_filled(&state.scalars),
            "groups filled"
        );
        for (&contest, rules) in &groups {
            let bytes = RULES_AT.map(|at| oracle.career_copy_bytes(contest, at..at + 1)[0]);
            prop_assert_eq!(
                bytes,
                [rules.points, rules.teams.cast_unsigned(), rules.places],
                "contest {}'s rules",
                contest
            );
        }
        prop_assert_eq!(
            read(&mut oracle, &fields).map_err(TestCaseError::fail)?,
            ours,
            "the career after"
        );
    }
    Ok(())
}

/// Whether a season of `scalars` fills a cycle's groups: a World Cup's qualifying's, or the
/// championship's of a coach of the grouped region.
fn groups_filled(scalars: &CareerScalars) -> bool {
    let kind = scalars.some_team_flags;
    kind & WORLD_QUALIFYING != 0
        || (kind & CHAMPIONSHIP_QUALIFYING != 0
            && scalars.sel_team_number.to_be_bytes()[0] == EUROPE)
}

/// The cycles of `competitions` over `world`'s groups.
fn national_cycles<'a>(
    world: &NationalWorld<'_>,
    competitions: &'a NationalCompetitions,
) -> NationalCycles<'a> {
    let championship = world
        .regions
        .iter()
        .find_map(|region| match &region.picks {
            RegionPicks::Grouped { groups, .. } => Some(groups.contests),
            RegionPicks::Continental(_) => None,
        })
        .expect("the grouped region");
    NationalCycles {
        competitions,
        world_cup_groups: world.world_cup.groups.contests,
        championship_groups: championship,
    }
}

/// A classic world's coach's season: of the cycle's teams mostly (the first cycle's groups'),
/// the hosts the season's cycle's mostly, a qualifying season mostly, its season any of five
/// cycles.
fn classic_scalars(
    teams: Vec<u16>,
    cycles: Vec<(u16, u16)>,
) -> impl Strategy<Value = CareerScalars> {
    (
        scalars(),
        prop::sample::select(teams),
        prop::bool::weighted(0.85),
        0..20u16,
        prop_oneof![3 => Just(WORLD_QUALIFYING), 3 => Just(CHAMPIONSHIP_QUALIFYING), 1 => Just(WORLD_QUALIFYING | CHAMPIONSHIP_QUALIFYING), 1 => any::<u8>()],
        prop::bool::weighted(0.8),
    )
        .prop_map(move |(mut scalars, team, his, season, kind, hosts)| {
            if his {
                scalars.sel_team_number = team;
            }
            scalars.current_season_showing = season;
            scalars.some_team_flags = kind;
            if hosts {
                let at = usize::from(season >> 2).min(cycles.len() - 1);
                (scalars.world_cup_qualifying_team, scalars.euro_championship_qual_team) = cycles[at];
            }
            scalars
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn a_national_coach_s_season_is_upstream_s(
        files in (file(0), file(1), file(2), file(3), file(4), file(5)),
        coach in (scalars(), prop::collection::vec(prop_oneof![10 => 0..50u8, 1 => any::<u8>()], VALUED_PLAYERS)),
        contests in (prop::collection::vec(any::<u8>(), 4096), any::<[u8; 2]>(), prop::array::uniform5(pick())),
        rands in any::<((u8, u8, u8), (u8, u8, u8))>(),
    ) {
        season_case((filed(files), coach, contests, rands), None)?;
    }
}

/// Europe 1984-85's national competitions (upstream's table, read once).
static CLASSIC: std::sync::LazyLock<NationalCompetitions> = std::sync::LazyLock::new(|| {
    Oracle::lock()
        .classic_nationals()
        .expect("Europe 1984-85's")
});

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn a_classic_world_s_season_fills_its_cycle_s_groups_as_upstream_s(
        files in (file(0), file(1), file(2), file(3), file(4), file(5)),
        coach in (
            classic_scalars(
                CLASSIC.cycles.iter().flat_map(|cycle| cycle.world_cup_groups.iter().chain(&cycle.championship_groups)).flat_map(|group| group.teams.clone()).collect(),
                CLASSIC.cycles.iter().map(|cycle| (cycle.world_cup_host, cycle.championship_host)).collect(),
            ),
            prop::collection::vec(prop_oneof![10 => 0..50u8, 1 => any::<u8>()], VALUED_PLAYERS),
        ),
        contests in (prop::collection::vec(any::<u8>(), 4096), any::<[u8; 2]>(), prop::array::uniform5(pick())),
        rands in any::<((u8, u8, u8), (u8, u8, u8))>(),
    ) {
        season_case((filed(files), coach, contests, rands), Some(&CLASSIC))?;
    }
}

/// The contests a load's pick scans, each whether the championship's: the World Cup's groups,
/// the other regions' qualifications, the championship's groups.
fn scanned(world: &NationalWorld<'_>) -> Vec<(u8, bool)> {
    let mut contests: Vec<(u8, bool)> = world
        .world_cup
        .groups
        .contests
        .iter()
        .map(|&contest| (contest, false))
        .collect();
    contests.extend(
        world
            .world_cup
            .regions
            .iter()
            .map(|region| (region.contest, false)),
    );
    for region in world.regions {
        if let RegionPicks::Grouped { groups, .. } = &region.picks {
            contests.extend(groups.contests.iter().map(|&contest| (contest, true)));
        }
    }
    contests
}

/// A load's season aimed at a scanned contest (unless not `aimed`): the season's kind its
/// qualifying's (the championship's for one of its groups, the World Cup's else), with the
/// other's bit of `other`; the coach the grouped region's for the championship's.
fn aimed(scalars: &mut CareerScalars, championship: bool, (aimed, other): (bool, u8)) {
    if !aimed {
        return;
    }
    let ordinal = scalars.sel_team_number.to_be_bytes()[1];
    scalars.some_team_flags = if championship {
        scalars.sel_team_number = u16::from_be_bytes([EUROPE, ordinal]);
        CHAMPIONSHIP_QUALIFYING | (other & WORLD_QUALIFYING)
    } else {
        WORLD_QUALIFYING | (other & CHAMPIONSHIP_QUALIFYING)
    };
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn a_load_s_pick_list_is_upstream_s(
        (mut scalars, aim) in (scalars(), (prop::bool::weighted(0.8), any::<u8>())),
        (bytes, dynamic, pick_list) in (prop::collection::vec(any::<u8>(), 4096), prop::array::uniform2(prop_oneof![10 => 0..8u8, 1 => any::<u8>()]), prop::array::uniform5(pick())),
        (target, listed) in ((any::<prop::sample::Index>(), 0..8usize), prop::collection::vec((any::<prop::sample::Index>(), 0..8usize), 0..3)),
        (rand, rand2) in any::<((u8, u8, u8), (u8, u8, u8))>(),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let data = NationalData::of_world(&squad_names::WORLD).expect("its national seasons");
        let national_world = data.world();
        let scanned = scanned(&national_world);
        let mut drawn_bytes = bytes.into_iter().cycle();
        let mut team_lists: Vec<Vec<u8>> = oracle
            .career_contest_list_lengths()
            .into_iter()
            .map(|len| drawn_bytes.by_ref().take(len.unwrap_or_default()).collect())
            .collect();
        let (aimed_at, place) = target;
        let &(_, championship) = aimed_at.get(&scanned);
        aimed(&mut scalars, championship, aim);
        let coach = scalars.sel_team_number.to_be_bytes();
        for (contest, place) in std::iter::once((aimed_at, place)).chain(listed) {
            let (contest, _) = *contest.get(&scanned);
            let list = &mut team_lists[usize::from(contest)];
            if let Some(slot) = list.get_mut(place * 2..place * 2 + 2) {
                slot.copy_from_slice(&coach);
            }
        }
        let mut club = [0; CAREER_RECORD_LEN];
        club[..2].copy_from_slice(&coach);
        let loaded = CareerState {
            scalars,
            club: Box::new(club),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams::default(),
            contests: Contests { team_lists: team_lists.into(), dynamic, pick_list }, seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &loaded).map_err(TestCaseError::fail)?;
        let ((seed, xor_index, xor_key), (seed2, xor_index2, xor_key2)) = (rand, rand2);
        oracle.set_rand_state(RandState { seed, xor_index, xor_key });
        oracle.set_rand2_state(RandState { seed: seed2, xor_index: xor_index2, xor_key: xor_key2 });
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut rng = Rng::default();
        rng.primary = Generator { seed, xor_index, xor_key };
        rng.secondary = Generator { seed: seed2, xor_index: xor_index2, xor_key: xor_key2 };
        let mut ours = state.clone();
        let expected = match restore_pick_list(&mut ours, &national_world, &mut rng) {
            Ok(()) => Ok(()),
            Err(NationalSeasonError::Halt(code)) => Err(code),
            Err(error) => {
                prop_assert!(matches!(error, NationalSeasonError::List(_)), "refused: {}", error);
                return Ok(());
            }
        };
        let ok = expected.is_ok();
        prop_assert_eq!(oracle.career_restore_pick_list(), expected, "the halt");
        if ok {
            let Generator { seed, xor_index, xor_key } = rng.primary;
            prop_assert_eq!(oracle.rand_state(), RandState { seed, xor_index, xor_key }, "the first generator");
            let Generator { seed, xor_index, xor_key } = rng.secondary;
            prop_assert_eq!(oracle.rand2_state(), RandState { seed, xor_index, xor_key }, "the second generator");
            prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours, "the career after");
        }
    }
}
