//! World 2026-27 completed (`just world_complete_2627`): its download over World 1996-97, its
//! rules, its European cups and its national cups from its baked install, its pool unpacked: a
//! valid world with valid game data. A file of its own: the baked install writes the
//! oracle's 96/97 tables for good, so it runs in a process of its own. Skipped without the
//! oracle or the network.

use openswos_common::{TeamFileNumber, TeamId, TeamOrdinal};
use openswos_competitions_json_resource::{Continent, SymbolId};
use openswos_core::World;
use openswos_core::competition::league::split::{SPLIT_MAGIC, SplitState};
use openswos_core::competition::league::{Components, LeagueRules, play_result, start_division};
use openswos_core::competition::league_phase::{CLUBS, Cards, CareerResult, Format, PhaseHost};
use openswos_core::competition::results::{MatchResults, MatchSetup, Sides};
use openswos_core::competition::rules_library::league_check;
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::schedule::Pair;
use openswos_core::competition::start::{LoadedTeam, Pitch};
use openswos_core::competition::states::ContestHost;
use openswos_core::competition::table::{Score, TableTeams, TeamNumbers};
use openswos_core::competition::tournament::TournamentState;
use openswos_core::sim::SimError;
use openswos_core::world::WorldDivision;
use openswos_core::world::{CompetitionRef, LeagueLink, Source, TableContent};
use openswos_oracle::tables::{BakedWorld, world_2627};
use openswos_rng::Rng;
use openswos_team_resource::TeamControls;
use openswos_test_utils::tactics_path;
use openswos_world_extract::check::{builtin_tactics, game_data};
use openswos_world_extract::commands::complete_2627;
use openswos_world_package_resource::WorldPackage;
use openswos_world_rules_resource::league_splits::table;
use openswos_world_rules_resource::{Confederation, RoundKind};

mod common;
use common::completed;

/// World 2026-27's other confederations' cups.
const CONTINENTAL_CUPS: usize = 12;

/// The Copa Libertadores' rounds.
const LIBERTADORES_ROUNDS: usize = 8;

/// Its countries: 96/97's 71 and the 26 its leagues bring.
const COUNTRIES: usize = 97;

/// Its leagues: its 91, and 96/97's customs league, which it does not replace.
const LEAGUES: usize = 92;

/// Its rosters: 101 countries' clubs, the six continents' national teams.
const ROSTERS: usize = 107;

/// The clubs of Italy's team file (`resize_country(20, 256)`).
const ITALY_CLUBS: u16 = 256;

/// The national teams of its Europe file (`fit_world_national_files`: upstream logs "55
/// national teams in file 80").
const EUROPE_NATIONAL_TEAMS: u16 = 55;

/// The countries of its season end.
const SEASON_COUNTRIES: usize = 91;

/// The players of its foreign pool (`teams/POOLPLYR.DAT`, unpacked).
const POOL_PLAYERS: usize = 900;

/// The clubs of a league phase.
const LEAGUE_PHASE_CLUBS: usize = 36;

/// Its cups: 96/97's 76, and the 50 of its 101 national and league cups that are not 96/97's
/// (`kWorld2627Cups`; the other 51 replace 96/97's of their ids).
const CUPS: usize = 126;

/// The clubs of its English cup's real bracket (`kWorld2627_englishCupExt`).
const ENGLISH_CUP_CLUBS: usize = 64;

/// The European Championships' groups' clubs.
const EURO_GROUP: u8 = 4;

/// Its split divisions (`kWorld2627Splits`).
const SPLITS: usize = 38;

/// Its leagues with play-off rules (`kWorld2627Playoffs`).
const PLAYOFF_LEAGUES: usize = 35;

/// Italy's team file: its play-offs the fixed tiers' (Serie B, Serie C's groups).
const ITALY: u8 = 20;

/// Serie C's groups.
const ITALY_GROUPS: u8 = 3;

/// Its leagues with parallel groups (`kWorld2627Groups`).
const GROUP_LEAGUES: usize = 4;

/// Serie D's groups.
const SERIE_D_GROUPS: usize = 9;

/// Its off-file pools (`kWorld2627Pools`).
const POOLS: usize = 6;

/// Brazil's team file: its state championships (`kWorld2627States46`).
const BRAZIL: u8 = 46;

/// Brazil's states.
const BRAZIL_STATES: usize = 13;

/// Argentina's team file: its promedio.
const ARGENTINA: u8 = 43;

/// The clubs of Argentina's promedio history (`kWorld2627Promedio43`).
const PROMEDIO_CLUBS: usize = 30;

/// World 2026-27's UEFA associations seeded.
const UEFA_ASSOCIATIONS: usize = 54;

/// World 2026-27's clubs seeded.
const UEFA_CLUBS: usize = 376;

/// World 2026-27's association with a cup winner and no league (Liechtenstein).
const CUP_ONLY: u8 = 90;

/// The league slots a division's start reads its clubs from (at most a table's rows).
const LEAGUE_SLOTS: u8 = 64;

/// The most matches a split division's season plays (World 2026-27's: 480 at most).
const MAX_MATCHES: usize = 1000;

/// The goals a home side scores here: its match's number modulo this.
const HOME_GOALS: usize = 3;

/// The goals an away side scores here: its match's number modulo this.
const AWAY_GOALS: usize = 2;

/// A split division's clubs, its team file's in their order: each one's name its ordinal's
/// digits, its numbers the world's.
struct Clubs<'a> {
    /// The world.
    world: &'a World,
    /// The division's team file.
    country: TeamFileNumber,
}

impl TableTeams for Clubs<'_> {
    fn name(&self, identity: i32) -> Option<Vec<u8>> {
        Some(identity.to_string().into_bytes())
    }

    fn numbers(&self, identity: i32) -> Option<TeamNumbers> {
        let ordinal = u8::try_from(identity).ok()?;
        let team = TeamId {
            file: self.country,
            ordinal: TeamOrdinal(ordinal),
        };
        Some(TeamNumbers {
            word: u16::from_be_bytes([self.country.0, ordinal]),
            global: self.world.team_numbering().global_number(team),
        })
    }
}

/// A season's results: each match's goals by its number, draws among them.
#[derive(Default)]
struct Results {
    /// The matches given.
    given: usize,
}

impl MatchResults for Results {
    fn normal_time(
        &mut self,
        _competition: &RunningCompetition,
        _sides: Sides,
        _setup: &MatchSetup,
        _rng: &mut Rng,
    ) -> Result<Score, SimError> {
        let goals = |modulo: usize| u16::try_from(self.given % modulo).expect("a few goals");
        let score = Score {
            home: goals(HOME_GOALS),
            away: goals(AWAY_GOALS),
        };
        self.given += 1;
        Ok(score)
    }

    fn extra_time(&mut self, _sides: Sides, _rng: &mut Rng) -> Result<Score, SimError> {
        Ok(Score { home: 0, away: 0 })
    }

    fn penalties(&mut self, _sides: Sides, _rng: &mut Rng) -> Result<Score, SimError> {
        Ok(Score { home: 0, away: 0 })
    }
}

/// The clubs of the Welsh league, which splits.
const WALES_CLUBS: u8 = 12;

#[test]
fn world_2627_completes_into_a_valid_world() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("2026-27");
    let Some(completed) = completed(complete_2627, &out) else {
        return;
    };
    assert_eq!(
        (completed.countries, completed.leagues, completed.rosters),
        (COUNTRIES, LEAGUES, ROSTERS)
    );
    assert_eq!(completed.pool, POOL_PLAYERS);

    let opened = WorldPackage::open_dir(&out).expect("the package opens");
    assert!(opened.fingerprint.is_match(), "it states its own files'");
    assert!(opened.ignored.is_empty(), "{:?}", opened.ignored);
    assert_eq!(
        opened.package.pool.as_ref().map(|pool| pool.players.len()),
        Some(POOL_PLAYERS),
        "written unpacked, and read back"
    );
    let tactics = builtin_tactics(&tactics_path()).expect("the tactics");
    let data = game_data(&opened.package, tactics).unwrap_or_else(|error| panic!("{error}"));
    let world = data.world();
    assert_eq!(world.name(), "World 2026-27");
    assert_eq!(world.first_year(), 2026);
    // Andorra and Canada: new countries, their continents from the baked countries' table.
    assert_eq!(world.continent(TeamFileNumber(47)), Some(Continent::Europe));
    assert_eq!(
        world.continent(TeamFileNumber(56)),
        Some(Continent::NorthAmerica)
    );
    let andorra = world.competition(&SymbolId("_worldAndLeague".to_owned()));
    assert!(matches!(andorra, Some(CompetitionRef::League(_))));

    let numbering = world.team_numbering();
    let first = |file: u8| {
        numbering.global_number(TeamId {
            file: TeamFileNumber(file),
            ordinal: TeamOrdinal(0),
        })
    };
    assert_eq!(first(21) - first(20), ITALY_CLUBS);
    assert_eq!(first(81) - first(80), EUROPE_NATIONAL_TEAMS);
    assert!(numbering.squad_numbers);
    // The other confederations' guest clubs: files of no country (`World_CountryTeamFile`).
    assert_eq!(
        numbering
            .guest_files
            .iter()
            .map(|guest| (guest.number.0, guest.roster.as_str()))
            .collect::<Vec<_>>(),
        [
            (186, "GUESTS_CAF.json"),
            (187, "GUESTS_AFC.json"),
            (188, "GUESTS_OFC.json"),
            (189, "GUESTS_CONCACAF.json")
        ]
    );
    assert_eq!(world.season_end().countries.len(), SEASON_COUNTRIES);
    // Its odd round robins are real rounds (`FixtureRounds_Install`), 3 clubs' the original's, a
    // match a day; the European Championships play their own, as in 96/97.
    let schedules = world.schedules();
    let rounds = |teams| schedules.of_size(teams).map(|schedule| schedule.rounds());
    assert_eq!(
        (rounds(3), rounds(5), rounds(23), rounds(24)),
        (Some(true), Some(true), Some(true), Some(true))
    );
    let euro = world
        .competition(&SymbolId("_europeanChampionships".to_owned()))
        .expect("the European Championships");
    assert_eq!(
        schedules
            .of(euro, EURO_GROUP)
            .and_then(|schedule| schedule.pairs().first().copied()),
        Some(Pair { home: 1, away: 0 })
    );
    assert!(world.odd_tournament_groups());

    // England's league is the world's, its play-off links 96/97's (`install_league`).
    let Some(CompetitionRef::League(english)) =
        world.competition(&SymbolId("_englishLeague".to_owned()))
    else {
        panic!("England's league");
    };
    let links = world
        .league(english)
        .playoff_links
        .as_ref()
        .expect("its links");
    assert!(matches!(links.first(), Some(Some(LeagueLink::Playoff(_)))));

    // The league phases take the European cups' places; 96/97's stay, unplayed.
    let career: Vec<_> = world
        .career()
        .iter()
        .take(3)
        .filter_map(|contest| contest.competition)
        .map(|competition| world.competition_id(competition).as_str().to_owned())
        .collect();
    assert_eq!(
        career,
        [
            "_uefaChampionsLeague",
            "_uefaEuropaLeague",
            "_uefaConferenceLeague"
        ]
    );
    let Some(champions @ CompetitionRef::Tournament(tournament)) =
        world.competition(&SymbolId("_uefaChampionsLeague".to_owned()))
    else {
        panic!("a tournament");
    };
    assert!(world.is_played(champions));
    assert_eq!(world.tournament(tournament).seeds.len(), LEAGUE_PHASE_CLUBS);
    let euro_cup = world
        .competition(&SymbolId("_euroCup".to_owned()))
        .expect("96/97's record, a template");
    assert!(!world.is_played(euro_cup));

    // Each national and league cup in its country's table, in its slot (`WorldCups_Install`).
    assert_eq!(world.cups().len(), CUPS);
    let cups_of = |number: u8| -> Vec<&str> {
        world
            .country_tables()
            .iter()
            .filter(|table| table.number == TeamFileNumber(number))
            .flat_map(|table| match &table.content {
                TableContent::Own { cups, .. } => cups.clone(),
                TableContent::Region(_) => Vec::new(),
            })
            .map(|cup| world.competition_id(CompetitionRef::Cup(cup)).as_str())
            .collect()
    };
    assert_eq!(cups_of(20), ["_italianCup", "_italianLeagueCup"]);
    assert_eq!(cups_of(40), ["_welshCup", "_worldWalLeagueCup"], "grown");
    assert_eq!(cups_of(47), ["_worldAndCup"], "a new country's");
    let Some(english @ CompetitionRef::Cup(cup)) =
        world.competition(&SymbolId("_englishCup".to_owned()))
    else {
        panic!("England's cup");
    };
    assert!(world.is_played(english));
    assert_eq!(world.cup(cup).seeds.len(), ENGLISH_CUP_CLUBS);

    // Its split divisions: the Mod's tables decoded into `rules/league_splits.json`, each
    // encoded back byte for byte as its compiler lays it out, each one the world serves.
    let baked = world_2627().expect("the install, run once");
    assert_eq!(baked.league_splits.len(), SPLITS);
    for split in &baked.league_splits {
        let decoded = table::decode(&split.table).expect("a table the compiler writes");
        assert_eq!(
            table::encode(&decoded, split.table[0]).expect("a table"),
            split.table,
            "country {}, division {}",
            split.country,
            split.division
        );
        let served = world
            .league_split(TeamFileNumber(split.country), split.division, decoded.clubs)
            .expect("served");
        assert_eq!(served.data(), &decoded);
    }
    // Wales: two groups of six after three meetings, a single round robin each, hosted by the
    // matrix.
    let wales = world
        .league_split(TeamFileNumber(37), 0, WALES_CLUBS)
        .expect("Wales' split");
    assert_eq!((wales.days_before(), wales.days().len()), (33, 5));
    assert_eq!(wales.stages()[0].groups.len(), 2);
    each_split_starts(world);
    play_off_rules(world, &baked);
    groups_and_pools(world, &baked);
    state_championships(world, &baked);
    national_cups(world, &baked);
    uefa_seeds(world, &baked);
    continental_cups(world, &baked);
}

/// World 2026-27's UEFA coefficients' seeds: its install's 54 associations and 376 clubs, each
/// served field for field in its order; Liechtenstein its cup-only association.
fn uefa_seeds(world: &World, baked: &BakedWorld) {
    let seeds = world.uefa_seeds().expect("seeds");
    let installed = baked.uefa_seeds.as_ref().expect("the install's");
    assert_eq!(
        (
            seeds.associations.len(),
            seeds.clubs.len(),
            seeds.cup_only.0
        ),
        (UEFA_ASSOCIATIONS, UEFA_CLUBS, CUP_ONLY)
    );
    assert_eq!(installed.cup_only, CUP_ONLY);
    let associations: Vec<_> = seeds
        .associations
        .iter()
        .map(|association| (association.country.0, association.seasons))
        .collect();
    assert_eq!(associations, installed.countries);
    let clubs: Vec<_> = seeds
        .clubs
        .iter()
        .map(|club| (club.team.file.0, club.team.ordinal.0, club.units))
        .collect();
    assert_eq!(clubs, installed.clubs);
}

/// World 2026-27's national and league cups' draws: each of its install's served in its order,
/// its record the world's cup of its id, its fields the install's; its league phases its three
/// European cups'.
fn national_cups(world: &World, baked: &BakedWorld) {
    let served = world.national_cups();
    assert_eq!(served.len(), baked.cups.len());
    for (draw, cup) in served.iter().zip(&baked.cups) {
        let record = &world.cup(draw.cup).record;
        assert_eq!(record.comp.comp_id.byte(), cup.record.comp.comp_id);
        assert_eq!(
            (draw.country.0, u8::from(draw.slot), usize::from(draw.clubs)),
            (cup.country, cup.slot, cup.record.team_seed_list.len())
        );
        assert_eq!(
            (draw.ties, draw.rounds, &draw.flips, draw.order1.as_ref()),
            (cup.ties, cup.rounds, &cup.flips, cup.order1.as_ref())
        );
    }
    let phases = world.league_phases();
    assert_eq!(
        [0, 1, 2, 3].map(|id| phases.format(id)),
        [
            Some(Format::FourPots),
            Some(Format::FourPots),
            Some(Format::SixPots),
            None
        ]
    );
}

/// World 2026-27's leagues with parallel groups and its pools: its install's, each served by
/// its country; Italy's four levels, Serie D's nine groups; each pool's roster the package's.
fn groups_and_pools(world: &World, baked: &BakedWorld) {
    for league in &baked.league_groups {
        let served = world
            .league_groups(TeamFileNumber(league.country))
            .unwrap_or_else(|| panic!("country {}: its groups", league.country));
        assert_eq!(served.levels.len(), league.levels.len());
        assert_eq!(served.clubs.len(), league.clubs.len());
    }
    assert_eq!(baked.league_groups.len(), GROUP_LEAGUES);
    let italy = world.league_groups(TeamFileNumber(ITALY)).expect("Italy's");
    assert_eq!(
        italy
            .levels
            .iter()
            .map(|level| level.sizes.len())
            .collect::<Vec<_>>(),
        [1, 1, 3, SERIE_D_GROUPS]
    );
    assert_eq!(baked.team_pools.len(), POOLS);
    for pool in &baked.team_pools {
        let served = world
            .team_pool(TeamFileNumber(pool.country))
            .unwrap_or_else(|| panic!("country {}: its pool", pool.country));
        assert_eq!(
            (served.file, served.areas.len()),
            (pool.file, pool.areas.len())
        );
    }
}

/// World 2026-27's state championships: its install's, Brazil's 13 states, each contest's
/// names, clubs and draws upstream's, each simulated state's clubs at upstream's words in its
/// table (`wordsAt`) and its strengths after them.
/// The other confederations' cups: the spec's twelve, the Libertadores' eight rounds its main
/// one a group stage of 8 groups of 4, the Intercontinental FIFA's with no contest of its own;
/// their names the table's.
fn continental_cups(world: &World, baked: &BakedWorld) {
    let cups = world.continental_cups().expect("its continental cups");
    let table = &baked.conti.as_ref().expect("the baked spec").cups;
    assert_eq!(cups.cups.len(), CONTINENTAL_CUPS);
    assert_eq!(
        cups.cups
            .iter()
            .map(|cup| cup.names.clone())
            .collect::<Vec<_>>(),
        table
            .iter()
            .map(|cup| cup.names.clone())
            .collect::<Vec<_>>()
    );
    let libertadores = &cups.cups[0];
    assert_eq!(libertadores.confederation, Confederation::Conmebol);
    assert_eq!(libertadores.rounds.len(), LIBERTADORES_ROUNDS);
    let main = libertadores
        .rounds
        .iter()
        .find(|round| round.main)
        .expect("its main round");
    assert_eq!(
        (main.kind, main.groups, main.group_size),
        (RoundKind::Groups, 8, 4)
    );
    let intercontinental = cups.cups.last().expect("the Intercontinental");
    assert_eq!(intercontinental.confederation, Confederation::Fifa);
    assert!(!intercontinental.contest);
    assert_eq!((cups.tie_comp_id, cups.main_comp_id), (242, 243));
    assert_eq!(cups.forced, None);
    let templates = world.continental_templates().expect("its templates");
    assert_eq!(
        [
            world.competition_id(CompetitionRef::Tournament(templates.groups)),
            world.competition_id(CompetitionRef::Cup(templates.knockout))
        ]
        .map(SymbolId::as_str),
        ["_euroCup", "_cupWinnersCup"],
        "96/97's records"
    );
}

fn state_championships(world: &World, baked: &BakedWorld) {
    assert_eq!(
        baked
            .states
            .iter()
            .map(|states| (states.country, states.contests.len()))
            .collect::<Vec<_>>(),
        [(BRAZIL, BRAZIL_STATES)]
    );
    for states in &baked.states {
        let served = world
            .state_championships(states.country)
            .unwrap_or_else(|| panic!("country {}: its states", states.country));
        assert_eq!(served.states.len(), states.contests.len());
        for ((state, contest), &words_at) in served
            .states
            .iter()
            .zip(&states.contests)
            .zip(&states.words_at)
        {
            let what = &contest.names[0];
            assert_eq!(state.contest.names, contest.names, "{what}");
            assert_eq!(state.contest.teams, contest.teams, "{what}");
            assert_eq!(state.key, contest.key, "{what}");
            assert_eq!(
                state.contest.draws.len(),
                usize::from(contest.draws),
                "{what}"
            );
            let clubs = state.simulation.clubs.len();
            let at = usize::from(words_at);
            let word = |at: usize| u16::from_le_bytes([states.sim[at], states.sim[at + 1]]);
            for (index, club) in state.simulation.clubs.iter().enumerate() {
                assert_eq!(club.word, word(at + 2 * index), "{what}");
                assert_eq!(club.strength, word(at + 2 * (clubs + index)), "{what}");
            }
        }
    }
}

/// World 2026-27's leagues' play-off rules: its install's 35, each served by its country,
/// its spec upstream's bytes, each taken by the rules library's own check; Italy's fixed tiers;
/// Argentina's promedio history of 30 clubs.
fn play_off_rules(world: &World, baked: &BakedWorld) {
    assert_eq!(world.play_off_rules().len(), PLAYOFF_LEAGUES);
    for league in &baked.league_playoffs {
        let what = format!("country {}", league.country);
        let rules = world
            .league_playoffs(TeamFileNumber(league.country))
            .unwrap_or_else(|| panic!("{what}: its play-offs"));
        assert_eq!(rules.data().spec, league.spec, "{what}: its spec");
        assert_eq!(rules.data().play_offs.len(), league.names.len(), "{what}");
        league_check(rules.league()).unwrap_or_else(|error| panic!("{what}: {error:?}"));
    }
    let italy = world
        .league_playoffs(TeamFileNumber(ITALY))
        .expect("Italy's");
    assert_eq!(
        italy.league().fixed_tiers.map(|tiers| tiers.lower_groups),
        Some(ITALY_GROUPS)
    );
    let argentina = world
        .league_playoffs(TeamFileNumber(ARGENTINA))
        .expect("Argentina's");
    assert_eq!(argentina.league().promedio_seeds.len(), PROMEDIO_CLUBS);
    let contests = world.playoff_contests().expect("the career's play-offs");
    assert_eq!(
        (contests.knockout_id, contests.groups_id),
        (200, 248),
        "upstream's COMPID_worldPlayoff, COMPID_worldGroups"
    );
    assert_eq!(contests.upper_play_off.name, "PLAY-OFF SERIE B");
    let template = world
        .playoff_groups_template()
        .expect("a contest of groups' template");
    assert_eq!(
        world.competition_id(CompetitionRef::Tournament(template)).0,
        "_euroCup",
        "groups_record's"
    );
}

/// Each of `world`'s split divisions starts as its split states (its country's league, the
/// division of its clubs, its own cycles, and with stages the split's days and its state), and
/// with stages plays its season through the port: every day, its split's stages played.
fn each_split_starts(world: &World) {
    let mut before = RunningCompetition::default();
    for ordinal in 0..LEAGUE_SLOTS {
        before.set_league_team(usize::from(ordinal), [0, ordinal]);
    }
    let splits = world.splits();
    for (index, split) in splits.iter().enumerate() {
        let what = format!(
            "country {}, division {}",
            split.country().0,
            split.division()
        );
        let league = world
            .country_tables()
            .iter()
            .find_map(|table| match &table.content {
                TableContent::Own { leagues, .. } if table.number == split.country() => {
                    leagues.first().copied()
                }
                TableContent::Own { .. } | TableContent::Region(_) => None,
            })
            .unwrap_or_else(|| panic!("{what}: its country's league"));
        let division = usize::from(split.division());
        let resolved = WorldDivision::resolve(
            world,
            CompetitionRef::League(league),
            Source::Record,
            division,
        )
        .unwrap_or_else(|error| panic!("{what}: {error}"));
        let mut ours = before.clone();
        start_division(
            &mut ours,
            &resolved.start(Pitch::Seasonal),
            world.schedules(),
            splits,
            |[_, ordinal]| {
                Some(LoadedTeam {
                    identity: i32::from(ordinal),
                    controls: TeamControls::Computer,
                    prices: [0; 16],
                })
            },
            &mut Rng::default(),
        )
        .unwrap_or_else(|error| panic!("{what}: {error}"));
        assert_eq!(
            ours.num_teams(),
            i16::from(split.clubs()),
            "{what}: its clubs"
        );
        assert_eq!(
            ours.play_each_team(),
            i16::from(split.cycles()),
            "{what}: its cycles"
        );
        if split.stages().is_empty() {
            assert_eq!(ours.split_magic(), 0, "{what}: no split");
            continue;
        }
        let days = usize::from(split.days_before()) + split.days().len();
        assert_eq!(
            usize::from(ours.league_total_matches()),
            days,
            "{what}: its days"
        );
        let entry = u8::try_from(index + 1).expect("38 splits");
        assert_eq!(
            (ours.split_magic(), ours.split_entry(), ours.split_clubs()),
            (SPLIT_MAGIC, entry, split.clubs()),
            "{what}: its state"
        );
        if let Some(weeks) = split.weeks() {
            let started: Vec<u8> = (0..days).map(|day| ours.phase_start_month(day)).collect();
            assert_eq!(started, weeks, "{what}: its weeks");
        }
        let rules = LeagueRules {
            schedule: world
                .schedules()
                .of(CompetitionRef::League(league), split.clubs()),
            splits,
            phases: world.league_phases(),
        };
        let mut state = SplitState::default();
        let mut results = Results::default();
        while ours.min_substitutes() != 0 {
            assert!(
                results.given < MAX_MATCHES,
                "{what}: a season that never ends"
            );
            play_result(
                &mut ours,
                &mut TournamentState::default(),
                &rules,
                &mut Components {
                    split: &mut state,
                    phase: &mut Quiet,
                },
                &mut results,
                &Clubs {
                    world,
                    country: split.country(),
                },
                &mut Rng::default(),
            )
            .unwrap_or_else(|error| panic!("{what}, match {}: {error}", results.given));
        }
        assert_eq!(
            usize::from(ours.league_match_progress()),
            days,
            "{what}: every day played"
        );
        let last = split
            .stages()
            .iter()
            .rposition(|stage| usize::from(stage.first_day) < split.days().len())
            .expect("a stage played");
        assert_eq!(
            usize::from(ours.split_frozen()),
            last + 1,
            "{what}: its last stage played"
        );
    }
}

/// The world around a league phase, for a country's league (which plays none: nothing is
/// asked of it).
struct Quiet;

impl PhaseHost for Quiet {
    fn file_country(&self, file: u8) -> u8 {
        file
    }

    fn season(&self) -> u8 {
        0
    }

    fn pot_key(&mut self, _competition: u8, _team: u16, value: u32) -> u32 {
        value
    }

    fn stage_started(&mut self, _competition: u8, _teams: &[u16; CLUBS]) {}

    fn played_cards(&mut self, _home: u16, _away: u16) -> Option<[Cards; 2]> {
        None
    }

    fn result(&mut self, _competition: u8, _home: u16, _away: u16, _score: Score) {}

    fn prized_club(&self) -> Option<u16> {
        None
    }

    fn career_result(&mut self, _result: CareerResult<'_>) {}

    fn phase_ended(&mut self, _competition: u8, _order: &[u16; CLUBS], _points: &[u16; CLUBS]) {}

    fn knockout_drawn(&mut self, _competition: u8, _stage: i16, _teams: &[u16]) {}

    fn state_contest(&mut self) -> Option<ContestHost<'_>> {
        None
    }
}
