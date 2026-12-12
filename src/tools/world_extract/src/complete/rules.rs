//! A completed world's rules (docs/WORLD_INVENTORY.md §4): what its baked install leaves in
//! upstream's tables, read through the oracle ([`BakedWorld`]), the national files grown to
//! the world's as upstream's SDL build grows them, and the facts upstream keeps in code.

use std::collections::{BTreeMap, BTreeSet};

use openswos_common::TeamFileNumber;
use openswos_competitions_json_resource::{CountriesFile, SymbolId};
use openswos_oracle::tables::{
    BakedBenches, BakedGroups, BakedKnockouts, BakedNationalGroup, BakedNationals, BakedPlayoffs,
    BakedPromedio, BakedSplit, BakedUefaSeeds, BakedWorld,
};
use openswos_team_json_resource::TeamJsonDocument;
use openswos_world_package_resource::TEAMS_FOLDER;
use openswos_world_rules_resource::league_splits::table;
use openswos_world_rules_resource::{
    Benches, BidRule, Calendar, CompetitionClasses, CountryDetails, CupPrizes, Draws, EuropeanEnd,
    Finance, FinanceSettings, Fixtures, GuestFile, LeagueSplits, MatchRules, NationalSeasons,
    RuleSettings, Rules, RulesFile, Season, SeasonEnd, SecondFile, StoppageEra, Strings, TeamFiles,
    TodaysName, TodaysNames, TransferMarket,
};
use openswos_world_rules_resource::{
    CompetitionCycle, CupClubs, CycleGroup, DivisionBench, EuropeanKnockouts, KnockoutPlaces,
    NationalCompetitions, TitleBench,
};
use openswos_world_rules_resource::{
    ContestNames, FixedTiers, GroupClub, GroupLeague, GroupLevel, LeagueGroups, LeaguePhases,
    LeaguePlayoffs, PhaseContest, PlayOffTexts, PlayoffContests, PlayoffLeague, PromedioClub,
    SecondTeam, TeamPool, TeamPools, TieContest, UefaAssociation, UefaClub, UefaSeeds, WinnersLine,
    WinnersSource,
};

use super::GLOBAL_TEAM_NUMBERS;
use super::continental_cups::continental_cups;
use super::simulated_cups::simulated_cups;
use super::state_championships::state_championships;
use super::super_cups::super_cups;
use crate::error::ExtractError;
use crate::extract::{OWN_COUNTRY_FIRST, country_detail};
use crate::schedules::schedules;

/// What upstream keeps in code of a completed world, by world: its first season's year, whether
/// it plays long benches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldFacts {
    /// The year its first season starts (upstream src/world.c `kFirstYear`: a `static` table
    /// the oracle cannot link).
    pub first_year: u16,
    /// Whether it plays long benches (src/long_bench.c `world_benches`: World 2026-27 alone).
    pub long_benches: bool,
}

/// World 2026-27's.
pub const WORLD_2627_FACTS: WorldFacts = WorldFacts {
    first_year: 2026,
    long_benches: true,
};

/// Europe 1984-85's.
pub const WORLD_8485_FACTS: WorldFacts = WorldFacts {
    first_year: 1984,
    long_benches: false,
};

/// The first year from which a world's national teams take today's names on load (upstream
/// src/teams.c `LoadTeamFile`: `World_FirstYear() >= 2019`).
const TODAYS_NAMES_FROM: u16 = 2019;

/// The country a world of its own countries must play for the Copa Libertadores to be played:
/// Brazil, the Copa's third (src/career_copa.c `copa_in_world`: `s_copaEligibleMaster[2]`).
const COPA_WORLD_COUNTRY: u8 = 46;

/// A world's European cups as league phases: their records, its career index's first three
/// (upstream `kWorld2627LeaguePhases`, `_euroCupCopy`'s, `_cupWinnersCupCopy`'s, `_uefaCupCopy`'s
/// contests).
const EUROPEAN_CUPS: [&str; 3] = [
    "_uefaChampionsLeague",
    "_uefaEuropaLeague",
    "_uefaConferenceLeague",
];

/// Whether a world's tournaments may have odd-sized groups: yes, in every world but 96/97
/// (upstream diy_competition.c `InitDIYLeagueFromRecord` refuses them in 96/97 alone).
const WORLD_ODD_TOURNAMENT_GROUPS: bool = true;

/// The national teams' files: countries 80 to 85 (Europe, Africa, South America, North
/// America, Asia, Oceania; upstream save_format_json.c `kNationalFiles`).
const NATIONAL_FILES: std::ops::RangeInclusive<u8> = 80..=85;

/// Whether a world's career saves name the national teams' files' sizes: yes, in every world
/// but 96/97 (upstream src/save_format_json.c `save_national_ok`, `national_file_sizes`).
const SAVES_NATIONAL_FILES: bool = true;

/// The national teams a world of today renames as their files load, and their names today
/// (upstream src/teams.c `LoadTeamFile`'s `kToday`: every world but 96/97 from 2019 on).
const TODAYS_NAMES: [(&str, &str); 4] = [
    ("YUGOSLAVIA", "SERBIA"),
    ("MACEDONIA", "NORTH MACEDONIA"),
    ("SWAZILAND", "ESWATINI"),
    ("CZECH REPUBLIC", "CZECHIA"),
];

/// The first year from which a world's career adds today's stoppage time (upstream
/// src/stoppage.c `Stoppage_Reset`: `World_FirstYear() >= 2000`).
const TODAYS_STOPPAGE_FROM: u16 = 2000;

/// Today's stoppage time (src/stoppage.c `kEraToday`: at most 3 minutes in the first half, 5 in
/// the second, 1 in each half of extra time; 1 every half; 233 dead-ball ticks a unit).
const ERA_TODAY: StoppageEra = StoppageEra {
    caps: [3, 5, 1],
    base: 1,
    dead_ball_ticks: 233,
};

/// 1996-97's stoppage time (src/stoppage.c `kEra1996`: at most 2, 3, then 1; 1 every half; no
/// dead ball counted).
const ERA_1996: StoppageEra = StoppageEra {
    caps: [2, 3, 1],
    base: 1,
    dead_ball_ticks: 0,
};

/// Each rule on where the player's settings hold none (src/world_rules.c `WorldRules_On`:
/// `ModApi_SettingInt(..., 1)`, the Mod's defaults).
const RULES_ON: RuleSettings = RuleSettings {
    stoppage_time: true,
    cpu_red_cards: true,
    cpu_injuries: true,
    goalkeeper_injuries: true,
};

/// A world's match rules: the SWOS 96/97 Mod's (src/world_rules.c, every world but 96/97), its
/// career's stoppage time today's when its first year (`first_year`) is past 2000, else
/// 1996-97's as every other game's, each rule on by default.
fn match_rules(first_year: u16) -> MatchRules {
    MatchRules {
        career_stoppage: if first_year >= TODAYS_STOPPAGE_FROM {
            ERA_TODAY
        } else {
            ERA_1996
        },
        stoppage: ERA_1996,
        defaults: RULES_ON,
    }
}

/// A completed world's bids for the career club's players: the SWOS 96/97 Mod's (upstream
/// src/transfer_market.c `offerRuleA`, every world but 96/97).
const TRANSFER_MARKET: TransferMarket = TransferMarket {
    bids: BidRule {
        best: 12,
        margin: 2,
    },
};

/// World 2026-27's TV and commercial money a season, by the club's level, the top division's
/// first (src/world_finance.c `kTvBase`).
const TV_BASE: [i32; 4] = [3_000_000, 1_200_000, 500_000, 200_000];

/// The UEFA prizes in euros of the Champions League, the Europa League and the Conference
/// League, by their competition ids (src/world_finance.c `kEuros`, `kValueEuros`: UEFA's
/// circular No. 48/2026, the 2026/27 distribution).
const PRIZES: [CupPrizes; 3] = [
    CupPrizes {
        participation: 18_620_000,
        win: 2_100_000,
        draw: 700_000,
        play_offs: 1_000_000,
        round_of_16: 11_000_000,
        quarter_finals: 12_500_000,
        semi_finals: 15_000_000,
        final_reached: 18_500_000,
        winner: 6_500_000,
        ranking_share: 275_000,
        top_8: 2_000_000,
        top_16: 1_000_000,
        value_shares: [935_000, 346_000],
    },
    CupPrizes {
        participation: 4_310_000,
        win: 450_000,
        draw: 150_000,
        play_offs: 300_000,
        round_of_16: 1_750_000,
        quarter_finals: 2_500_000,
        semi_finals: 4_200_000,
        final_reached: 7_000_000,
        winner: 6_000_000,
        ranking_share: 75_000,
        top_8: 600_000,
        top_16: 300_000,
        value_shares: [217_000, 80_000],
    },
    CupPrizes {
        participation: 3_170_000,
        win: 400_000,
        draw: 133_000,
        play_offs: 200_000,
        round_of_16: 800_000,
        quarter_finals: 1_300_000,
        semi_finals: 2_500_000,
        final_reached: 4_000_000,
        winner: 3_000_000,
        ranking_share: 28_000,
        top_8: 400_000,
        top_16: 200_000,
        value_shares: [63_000, 23_000],
    },
];

/// The game's money is the euros divided by this (src/world_finance.c `SCALE_DIV`).
const EUROS_PER_UNIT: u32 = 20;

/// The media markets' associations, biggest first: England, Spain, Germany, Italy, France
/// (src/world_finance.c `kMarket`, their league files).
const MEDIA_MARKETS: [u8; 5] = [8, 35, 14, 20, 13];

/// Financial fair play's limit: the wage bill's most per cent of last season's income
/// (src/world_finance.c `FFP_LIMIT`).
const FAIR_PLAY_LIMIT: i32 = 40;

/// Both switches on where the player's settings hold none (src/world_finance.c
/// `UefaPrize_NewCareer`, `Ffp_NewCareer`: `ModApi_SettingInt(..., 1)`).
const FINANCE_ON: FinanceSettings = FinanceSettings {
    uefa_prizes: true,
    financial_fair_play: true,
};

/// A world's club money: the SWOS 96/97 Mod's (src/world_finance.c, every world but 96/97).
fn finance() -> Finance {
    Finance {
        tv_base: TV_BASE.to_vec(),
        prizes: PRIZES.to_vec(),
        euros_per_unit: EUROS_PER_UNIT,
        media_markets: MEDIA_MARKETS.to_vec(),
        fair_play_limit: FAIR_PLAY_LIMIT,
        defaults: FINANCE_ON,
    }
}

/// A world's national teams renamed on load, its first year past 2019 (upstream
/// `LoadTeamFile`'s `World_FirstYear() >= 2019`), each national teams' file's.
fn todays_names() -> TodaysNames {
    TodaysNames {
        files: NATIONAL_FILES.map(TeamFileNumber).collect(),
        names: TODAYS_NAMES
            .iter()
            .map(|&(name, today)| TodaysName {
                name: name.to_owned(),
                today: today.to_owned(),
            })
            .collect(),
    }
}

/// The world's own team files of numbers `countries` does not list (upstream
/// `World_CountryTeamFile` past `countries.json`: its guest clubs'), each its roster in `teams/`.
fn guest_files(
    countries: &CountriesFile,
    baked: &BakedWorld,
) -> Result<Vec<GuestFile>, ExtractError> {
    baked
        .country_team_files
        .iter()
        .filter(|&&(number, _)| {
            !countries
                .countries
                .iter()
                .any(|country| country.number == TeamFileNumber(number))
        })
        .map(|(number, path)| {
            let roster = path
                .strip_prefix(TEAMS_FOLDER)
                .and_then(|rest| rest.strip_prefix('/'))
                .ok_or_else(|| ExtractError::NotARoster {
                    number: *number,
                    path: path.clone(),
                })?;
            Ok(GuestFile {
                number: TeamFileNumber(*number),
                roster: roster.to_owned(),
            })
        })
        .collect()
}

/// What a world's completion reads besides its install: its season's facts upstream keeps in
/// code, the ids its records take, its national coach's seasons.
#[derive(Debug, Clone)]
pub(super) struct WorldInputs<'a> {
    /// Its facts.
    pub(super) facts: &'a WorldFacts,
    /// The ids of `continental_record`'s records among its records (the continental class's).
    pub(super) continental: Vec<SymbolId>,
    /// Its own draws, as upstream picks them by id among its records.
    pub(super) draws: Draws,
    /// The ids of its European knockouts' records, upstream's table's names (none for none).
    pub(super) knockouts: &'a [SymbolId],
    /// Its national coach's seasons, when the compiled tables are its own (a world of no national
    /// teams of its own, upstream's install over them); none, the base's.
    pub(super) national: Option<NationalSeasons>,
}

/// A world's rules: its first year; each country of `countries`' details and the team files'
/// bases as its baked install leaves them, the national files grown to its rosters' (`teams`);
/// its season end's countries, its European cups (its league phases', its knockouts', else
/// `base`'s), the Copa when it plays it; its round robins as the install leaves them, and the
/// competitions that play their own, as in `base` (upstream picks them by competition id in
/// every world); its texts and its classes as `base`'s (upstream's compiled strings and lists,
/// which name 96/97's records and copies: the world keeps them), its finals' qualifiers as
/// `base`'s, the continental records joining the continental class; its own draws; and every
/// other table its install leaves, none where it leaves none.
pub(super) fn world(
    countries: &CountriesFile,
    teams: &BTreeMap<String, TeamJsonDocument>,
    baked: &BakedWorld,
    base: &Rules,
    inputs: WorldInputs<'_>,
) -> Result<Rules, ExtractError> {
    let WorldInputs {
        facts,
        continental,
        draws,
        knockouts,
        national,
    } = inputs;
    let competition_schedules = base
        .fixtures
        .as_ref()
        .map(|fixtures| fixtures.competition_schedules.clone())
        .ok_or(ExtractError::NoBaseRules(Fixtures::FILE_NAME))?;
    let strings = base
        .strings
        .clone()
        .ok_or(ExtractError::NoBaseRules(Strings::FILE_NAME))?;
    let mut classes = base
        .competition_classes
        .clone()
        .ok_or(ExtractError::NoBaseRules(CompetitionClasses::FILE_NAME))?;
    for id in continental {
        if !classes.continental.contains(&id) {
            classes.continental.push(id);
        }
    }
    let base_end = &base
        .season
        .as_ref()
        .ok_or(ExtractError::NoBaseRules(Season::FILE_NAME))?
        .end;
    let mut bases = baked.bases.clone();
    fit_national_files(&mut bases, |file| national_count(teams, file))?;
    let european_cups: Option<Vec<SymbolId>> = if baked.league_phases {
        Some(EUROPEAN_CUPS.map(|cup| SymbolId(cup.to_owned())).to_vec())
    } else if knockouts.is_empty() {
        None
    } else {
        Some(knockouts.to_vec())
    };
    let plays_copa = baked.conti.is_none()
        && (baked.season_countries.is_empty()
            || baked.season_countries.contains(&COPA_WORLD_COUNTRY));
    Ok(Rules {
        calendar: Some(Calendar {
            first_year: facts.first_year,
        }),
        country_details: Some(country_details(countries, baked)?),
        team_files: Some(TeamFiles {
            bases,
            second_files: baked
                .second_files
                .iter()
                .map(|&(country, file)| SecondFile {
                    country: TeamFileNumber(country),
                    file: TeamFileNumber(file),
                })
                .collect(),
            squad_numbers: baked.squad_numbers,
            national_files: SAVES_NATIONAL_FILES,
            todays_names: (facts.first_year >= TODAYS_NAMES_FROM).then(todays_names),
            guest_files: guest_files(countries, baked)?,
        }),
        season: Some(Season {
            end: SeasonEnd {
                countries: baked
                    .season_countries
                    .iter()
                    .copied()
                    .map(TeamFileNumber)
                    .collect(),
                own_country_first: OWN_COUNTRY_FIRST,
                // Other confederations' cups take the Copa's place (conti_season.c
                // `Conti_ReplacesCopa`), and a world of its own countries plays it only with
                // South America in it (career_copa.c `copa_in_world`).
                copa: if plays_copa {
                    base_end.copa.clone()
                } else {
                    None
                },
                // Its European cups' records (its league phases', league_phase.c; its knockouts',
                // world_europe.c), their qualification the components'; the original's seed groups
                // are still drawn (upstream's compiled tables, the same in every world:
                // `Career_PrepareEuropeanCupQualificationState`).
                european: base_end.european.as_ref().map(|base| EuropeanEnd {
                    cups: european_cups.unwrap_or_else(|| base.cups.clone()),
                    seeds: base.seeds.clone(),
                }),
                // Its finals' qualifiers as `base`'s (upstream's compiled lists, which name 96/97's
                // copies: the world keeps them).
                championship: base_end.championship.clone(),
                world_cup: base_end.world_cup.clone(),
            },
        }),
        fixtures: Some(Fixtures {
            odd_tournament_groups: WORLD_ODD_TOURNAMENT_GROUPS,
            schedules: schedules(&baked.schedules),
            competition_schedules,
        }),
        strings: Some(strings),
        competition_classes: Some(classes),
        draws: Some(draws),
        league_splits: (!baked.league_splits.is_empty())
            .then(|| league_splits(&baked.league_splits))
            .transpose()?,
        league_playoffs: (!baked.league_playoffs.is_empty())
            .then(|| league_playoffs(&baked.league_playoffs, &baked.promedio))
            .transpose()?,
        league_groups: (!baked.league_groups.is_empty())
            .then(|| league_groups(&baked.league_groups))
            .transpose()?,
        team_pools: (!baked.team_pools.is_empty()).then(|| TeamPools {
            pools: baked
                .team_pools
                .iter()
                .map(|pool| TeamPool {
                    country: pool.country,
                    file: pool.file,
                    roster: pool.roster.clone(),
                    areas: pool.areas.clone(),
                })
                .collect(),
        }),
        league_phases: baked.league_phases.then(league_phases),
        national_cups: None,
        uefa_seeds: baked.uefa_seeds.as_ref().map(uefa_seeds),
        // A world of national teams of its own: the base's national coach's seasons, its own
        // national teams all counted and drawn among (upstream's loader: `_numNationalTeams` and
        // `_natTeamsRandLimit2` its records'); else the compiled tables', as its install leaves
        // them.
        national_seasons: match national {
            Some(seasons) => Some(seasons),
            None => base
                .national_seasons
                .clone()
                .map(|seasons| NationalSeasons {
                    counted: None,
                    drawn: None,
                    ..seasons
                }),
        },
        // Its first season's foreign clubs its European cups' lists (a component's): no files.
        europe: None,
        match_rules: Some(match_rules(facts.first_year)),
        finance: Some(finance()),
        benches: facts.long_benches.then(|| benches(&baked.benches)),
        simulated_cups: simulated_cups(baked.level_cup.as_ref())?,
        super_cups: super_cups(&baked.super_cups)?,
        state_championships: state_championships(&baked.states)?,
        continental_cups: continental_cups(baked.conti.as_ref())?,
        european_knockouts: baked.europe_knockouts.as_ref().map(european_knockouts),
        national_competitions: baked
            .nationals
            .as_ref()
            .map(|(nationals, _)| national_competitions(nationals)),
        cup_clubs: (!baked.cup_clubs.is_empty())
            .then(|| league_groups(&baked.cup_clubs))
            .transpose()?
            .map(|groups| CupClubs {
                countries: groups.leagues,
            }),
        transfer_market: Some(TRANSFER_MARKET),
        // Upstream corrects World 1996-97's leagues alone (`TeamDb_ApplyLeagueTweaks`).
        corrections: None,
    })
}

/// A world's European knockouts' places (`WorldEuropeKO.places`), in its order.
fn european_knockouts(baked: &BakedKnockouts) -> EuropeanKnockouts {
    EuropeanKnockouts {
        places: baked
            .places
            .iter()
            .map(|&(country, places)| KnockoutPlaces {
                country: TeamFileNumber(country),
                places,
            })
            .collect(),
    }
}

/// A world's national competitions (`WorldNationals`): its holder, points and World Cup's
/// teams, each cycle's hosts, groups and direct qualifiers.
fn national_competitions(baked: &BakedNationals) -> NationalCompetitions {
    let groups = |groups: &[BakedNationalGroup]| -> Vec<CycleGroup> {
        groups
            .iter()
            .map(|group| CycleGroup {
                places: group.places,
                teams: group.teams.clone(),
            })
            .collect()
    };
    NationalCompetitions {
        holder: baked.holder,
        points_for_win: baked.points,
        world_cup_teams: baked.world_cup_teams,
        cycles: baked
            .cycles
            .iter()
            .map(|cycle| CompetitionCycle {
                world_cup_host: cycle.world_cup_host,
                championship_host: cycle.championship_host,
                world_cup_groups: groups(&cycle.world_cup_groups),
                championship_groups: groups(&cycle.championship_groups),
                direct: cycle.direct.clone(),
            })
            .collect(),
    }
}

/// A baked division's byte of its country's own bench (include/long_bench.h `LongBenchDiv`'s
/// `division` 0xFF).
const OWN_BENCH: u8 = 0xFF;

/// A baked contest's country of a continental contest, any country's (`LongBenchTitle`'s
/// `country` 0).
const ANY_COUNTRY: u8 = 0;

/// The world's long benches (`rules/benches.json`): its baked tables', entry for entry
/// (src/world_benches.c).
fn benches(baked: &BakedBenches) -> Benches {
    Benches {
        divisions: baked
            .divisions
            .iter()
            .map(|&[country, division, named, et]| DivisionBench {
                country,
                division: (division != OWN_BENCH).then_some(division),
                named,
                extra_time_sub: et != 0,
            })
            .collect(),
        titles: baked
            .titles
            .iter()
            .map(|(country, named, et, name)| TitleBench {
                country: (*country != ANY_COUNTRY).then_some(*country),
                name: name.clone(),
                named: *named,
                extra_time_sub: *et != 0,
            })
            .collect(),
    }
}

/// The world's UEFA coefficients' seeds (`rules/uefa_seeds.json`): its install's, field for
/// field.
fn uefa_seeds(baked: &BakedUefaSeeds) -> UefaSeeds {
    UefaSeeds {
        associations: baked
            .countries
            .iter()
            .map(|&(country, seasons)| UefaAssociation { country, seasons })
            .collect(),
        clubs: baked
            .clubs
            .iter()
            .map(|&(country, ordinal, units)| UefaClub {
                country,
                ordinal,
                units,
            })
            .collect(),
        cup_only: baked.cup_only,
    }
}

/// The European cups a world installs as league phases, by competition id: the Champions
/// League's, the Cup Winners' Cup's (the Europa League) and the UEFA Cup's (the Conference
/// League: upstream src/league_phase.c `ours_id`, `compId <= CONFERENCE`).
const PHASE_CONTESTS: [u8; 3] = [0, 1, 2];

/// The European cup whose league phase is of 6 pots (`CONFERENCE`).
const SIX_POT_CONTEST: u8 = 2;

/// A league phase's pots, and the Conference League's (`six`).
const FOUR_POTS: u8 = 4;

/// See [`FOUR_POTS`].
const SIX_POTS: u8 = 6;

/// The contests of the career club's qualifying ties, a cup's each, in the cups' order: their
/// competition ids (upstream include/comp_identity.h `COMPID_uefaTieChampionsLeague`,
/// `COMPID_uefaTieEuropaLeague`, `COMPID_uefaTieConferenceLeague`; src/uefa_coef.c
/// `UEFA_TIE_ID0 + c`) and names, long and short (src/uefa_coef.c `kTieName`).
const QUALIFYING_TIES: [(u8, [&str; 2]); 3] = [
    (239, ["QUAL. CHAMPIONS LEAGUE", "QUAL. CL"]),
    (240, ["QUAL. EUROPA LEAGUE", "QUAL. EL"]),
    (241, ["QUAL. CONFERENCE LEAGUE", "QUAL. UECL"]),
];

/// The world's league phases (`rules/league_phases.json`): its European cups, the Conference
/// League's of 6 pots, the others' of 4 (upstream src/league_phase.c `LeaguePhase_StageDays`,
/// `LeaguePhase_StageStart`); the contests of the career club's qualifying ties
/// ([`QUALIFYING_TIES`]).
fn league_phases() -> LeaguePhases {
    LeaguePhases {
        contests: PHASE_CONTESTS
            .into_iter()
            .map(|competition| PhaseContest {
                competition,
                pots: if competition == SIX_POT_CONTEST {
                    SIX_POTS
                } else {
                    FOUR_POTS
                },
            })
            .collect(),
        qualifying_ties: QUALIFYING_TIES
            .into_iter()
            .map(|(competition, names)| TieContest {
                competition,
                names: names.map(str::to_owned),
            })
            .collect(),
    }
}

/// The world's leagues with parallel groups (`rules/league_groups.json`), each its install
/// lists (`kWorld2627Groups`), in their order: a level's sizes its groups'.
fn league_groups(baked: &[BakedGroups]) -> Result<LeagueGroups, ExtractError> {
    let leagues = baked
        .iter()
        .map(|league| {
            let refused = |what| ExtractError::Groups {
                country: league.country,
                what,
            };
            let levels = league
                .levels
                .iter()
                .map(|(first, groups, sizes, name)| {
                    let groups = usize::from(*groups);
                    if groups == 0 || groups > sizes.len() {
                        return Err(refused("a level of no group, or of more than nine"));
                    }
                    if sizes[groups..].iter().any(|&size| size != 0) {
                        return Err(refused("a size past a level's groups"));
                    }
                    Ok(GroupLevel {
                        first: *first,
                        sizes: sizes[..groups].to_vec(),
                        name: name.clone(),
                    })
                })
                .collect::<Result<_, _>>()?;
            Ok::<_, ExtractError>(GroupLeague {
                country: league.country,
                levels,
                clubs: league
                    .clubs
                    .iter()
                    .map(|&(slot, division, areas)| GroupClub {
                        slot,
                        division,
                        areas,
                    })
                    .collect(),
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(LeagueGroups { leagues })
}

/// A byte upstream's data states none by (an ordinal, a level).
const NONE_BYTE: u8 = 0xFF;

/// A second teams' flag: they may go up through the play-offs.
const SECOND_PLAY_OFFS: u8 = 1;

/// A second teams' flag: they may leave the league from its lowest division.
const SECOND_LEAVE_LOWEST: u8 = 2;

/// The career club's play-off's contest id (upstream src/world_playoff.c
/// `COMPID_worldPlayoff`).
const PLAYOFF_KNOCKOUT_ID: u8 = 200;

/// A group contest's (include/comp_identity.h `COMPID_worldGroups`).
const PLAYOFF_GROUPS_ID: u8 = 248;

/// The tournament a contest of groups' record is written over (src/world_playoff.c
/// `groups_record`'s `_euroCup`).
const PLAYOFF_GROUPS_TEMPLATE: &str = "_euroCup";

/// A play-off's names when its league names none (src/world_playoff.c `k_names`).
const PLAYOFF_DEFAULT_NAMES: (&str, &str) = ("PLAY-OFF", "PLAY-OFF");

/// A group's play-out's: the text its level's name follows, its short one (`group_tie`,
/// `s_tieShort`).
const GROUP_PLAY_OUT_NAMES: (&str, &str) = ("PLAY-OUT ", "PLAY-OUT");

/// A group's placement play-off's (`group_placement`, `s_pShort`).
const GROUP_PLACEMENT_NAMES: (&str, &str) = ("PLAY-OFF ", "PLAY-OFF");

/// The fixed tiers' upper tier's play-out's (`s_outName`, `s_outShort`).
const UPPER_PLAY_OUT_NAMES: (&str, &str) = ("PLAY-OUT SERIE B", "PLAY-OUT");

/// Its play-off's (`s_offName`, `s_offShort`).
const UPPER_PLAY_OFF_NAMES: (&str, &str) = ("PLAY-OFF SERIE B", "PLAY-OFF");

/// The lower tier's play-off's (`s_cName`, `s_cShort`).
const LOWER_PLAY_OFF_NAMES: (&str, &str) = ("PLAY-OFF SERIE C", "PLAY-OFF");

/// The upper tier's play-off's first round's name (`s_prelim`).
const PRELIMINARY_ROUND: &str = "PRELIMINARY ROUND";

/// Names of `(name, short)`.
fn contest_names((name, short): (&str, &str)) -> ContestNames {
    ContestNames {
        name: name.to_owned(),
        short: short.to_owned(),
    }
}

/// The contests a career club plays of its league's play-offs, as src/world_playoff.c has
/// them: their ids and names.
fn playoff_contests() -> PlayoffContests {
    PlayoffContests {
        knockout_id: PLAYOFF_KNOCKOUT_ID,
        groups_id: PLAYOFF_GROUPS_ID,
        groups_template: SymbolId(PLAYOFF_GROUPS_TEMPLATE.to_owned()),
        default_names: contest_names(PLAYOFF_DEFAULT_NAMES),
        group_play_out: contest_names(GROUP_PLAY_OUT_NAMES),
        group_placement: contest_names(GROUP_PLACEMENT_NAMES),
        upper_play_out: contest_names(UPPER_PLAY_OUT_NAMES),
        upper_play_off: contest_names(UPPER_PLAY_OFF_NAMES),
        lower_play_off: contest_names(LOWER_PLAY_OFF_NAMES),
        preliminary_round: PRELIMINARY_ROUND.to_owned(),
    }
}

/// `byte`, none for [`NONE_BYTE`].
fn some(byte: u8) -> Option<u8> {
    (byte != NONE_BYTE).then_some(byte)
}

/// The world's play-off rules (`rules/league_playoffs.json`), each league its install lists
/// (`kWorld2627Playoffs`), in their order, with its promedio history (`kWorld2627Promedio43`);
/// the contests a career club plays of them ([`playoff_contests`]).
fn league_playoffs(
    baked: &[BakedPlayoffs],
    promedio: &[(u8, Vec<BakedPromedio>)],
) -> Result<LeaguePlayoffs, ExtractError> {
    let leagues = baked
        .iter()
        .map(|league| {
            let refused = |what| ExtractError::Playoffs {
                country: league.country,
                what,
            };
            let winners = league
                .winners
                .iter()
                .map(|(division, title, source)| {
                    Ok(WinnersLine {
                        division: *division,
                        title: title.clone(),
                        source: WinnersSource::try_from(source.as_str())
                            .map_err(|_| refused("a SEASON WINNERS title's source not one"))?,
                    })
                })
                .collect::<Result<_, ExtractError>>()?;
            let fixed_tiers = if league.italy != 0 {
                Some(FixedTiers {
                    upper: league.serie_b,
                    lower_first: league.group_first,
                    lower_groups: league.groups,
                })
            } else if (league.serie_b, league.group_first, league.groups) != (0, 0, 0) {
                return Err(refused("fixed tiers' divisions without the Italian rules"));
            } else {
                None
            };
            if league.second_flags & !(SECOND_PLAY_OFFS | SECOND_LEAVE_LOWEST) != 0 {
                return Err(refused("a second teams' flag past play-offs and the pool"));
            }
            let play_offs = league
                .names
                .iter()
                .zip(&league.then)
                .zip(&league.rounds)
                .zip(&league.records)
                .map(|((((name, short), &then), rounds), record)| PlayOffTexts {
                    name: name.clone(),
                    short: short.clone(),
                    then: then.checked_sub(1),
                    rounds: rounds.iter().map(|&round| some(round)).collect(),
                    record: record.clone(),
                })
                .collect();
            let promedio = promedio
                .iter()
                .find(|(country, _)| *country == league.country)
                .map_or_else(Vec::new, |(_, clubs)| {
                    clubs
                        .iter()
                        .map(|club| PromedioClub {
                            ordinal: club.ordinal,
                            points: [club.points_two, club.points_one],
                            matches: [club.matches_two, club.matches_one],
                        })
                        .collect()
                });
            Ok(PlayoffLeague {
                country: league.country,
                divisions: league.divisions,
                promoted: league.promoted.clone(),
                relegated: league.relegated.clone(),
                fixed_tiers,
                spec: league.spec.clone(),
                second_teams: league
                    .seconds
                    .iter()
                    .map(|&[ordinal, first]| SecondTeam {
                        ordinal,
                        first: some(first),
                    })
                    .collect(),
                second_top: some(league.second_top),
                second_play_offs: league.second_flags & SECOND_PLAY_OFFS != 0,
                second_leave_lowest: league.second_flags & SECOND_LEAVE_LOWEST != 0,
                play_offs,
                combined: league.combined.clone(),
                winners,
                promedio,
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(LeaguePlayoffs {
        leagues,
        contests: Some(playoff_contests()),
    })
}

/// The world's split divisions (`rules/league_splits.json`), each table its install lists
/// decoded from the Mod's bytes (`kWorld2627Splits`), in their order.
fn league_splits(baked: &[BakedSplit]) -> Result<LeagueSplits, ExtractError> {
    let splits = baked
        .iter()
        .map(|split| {
            let decoded =
                table::decode(&split.table).map_err(|source| ExtractError::SplitTable {
                    country: split.country,
                    division: split.division,
                    source,
                })?;
            if (decoded.country, decoded.division) != (split.country, split.division) {
                return Err(ExtractError::SplitListedElsewhere {
                    country: split.country,
                    division: split.division,
                });
            }
            Ok(decoded)
        })
        .collect::<Result<_, _>>()?;
    Ok(LeagueSplits { splits })
}

/// Each country of `countries`' details, from the countries' table the install leaves.
fn country_details(
    countries: &CountriesFile,
    baked: &BakedWorld,
) -> Result<CountryDetails, ExtractError> {
    let numbers: BTreeSet<u8> = countries
        .countries
        .iter()
        .map(|country| country.number.0)
        .collect();
    let countries = numbers
        .into_iter()
        .map(|number| {
            let entry = baked
                .countries
                .iter()
                .find(|(found, _)| *found == number)
                .map(|(_, entry)| entry)
                .ok_or(ExtractError::NoCountryEntry(number))?;
            country_detail(number, entry)
        })
        .collect::<Result<_, ExtractError>>()?;
    Ok(CountryDetails { countries })
}

/// The teams of the world's national file `file` (its roster whose country is `file`), if it
/// has one.
fn national_count(teams: &BTreeMap<String, TeamJsonDocument>, file: u8) -> Option<usize> {
    teams
        .values()
        .find(|document| document.file.country == Some(file))
        .map(|document| document.file.teams.len())
}

/// Each national file's range of global team numbers grown to the world's national teams,
/// every later file's base moving by the difference (upstream save_format_json.c
/// `fit_world_national_files`, the SDL build's: a world may hold more national teams than
/// 96/97, World 2026-27 the 211 FIFA members). Never shrunk.
fn fit_national_files(
    bases: &mut [u16],
    count: impl Fn(u8) -> Option<usize>,
) -> Result<(), ExtractError> {
    for file in NATIONAL_FILES {
        let index = usize::from(file);
        let (Some(&base), Some(&next)) = (bases.get(index), bases.get(index + 1)) else {
            continue;
        };
        let range = next.wrapping_sub(base);
        let Some(teams) = count(file).and_then(|teams| u16::try_from(teams).ok()) else {
            continue;
        };
        if teams <= range {
            continue;
        }
        let growth = teams - range;
        for later in bases.iter_mut().skip(index + 1) {
            *later = later.wrapping_add(growth);
        }
        if let Some(&last) = bases.last()
            && last > GLOBAL_TEAM_NUMBERS
        {
            return Err(ExtractError::TooManyTeamNumbers(last));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_oracle::tables::{
        BakedPlayoffs, BakedPool, BakedPromedio, CountryEntry, FixtureSchedule,
    };
    use openswos_world_rules_resource::{
        CompetitionSchedule, EuropeanEnd, FinalsQualifier, FinalsQualifying, LeagueSplit, OwnDraw,
        REGION_WEIGHTS, Ranking, RegionWeights, Schedule, StageDraw, TrophyClasses,
    };

    use super::*;

    /// Ten global numbers a file.
    fn bases() -> Vec<u16> {
        (0..256u16).map(|file| file * 10).collect()
    }

    #[test]
    fn a_national_file_grows_to_the_worlds_teams_and_moves_the_rest() {
        let mut grown = bases();
        fit_national_files(&mut grown, |file| match file {
            80 => Some(15),
            81 => Some(4),
            _ => None,
        })
        .expect("within the numbers");
        assert_eq!(grown[80], 800);
        assert_eq!(grown[81], 815, "Europe's 15 teams");
        assert_eq!(grown[82] - grown[81], 10, "Africa's 4 fit: never shrunk");
        assert_eq!(grown[255], 2555);
    }

    #[test]
    fn past_the_global_numbers_is_an_error() {
        let mut grown = bases();
        let error = fit_national_files(&mut grown, |file| (file == 80).then_some(1000))
            .expect_err("past 2560");
        assert!(error.to_string().contains("2560"), "{error}");
    }

    fn entry(continent: u8) -> CountryEntry {
        CountryEntry {
            continent,
            name: b"X".to_vec(),
            adjective: b"XAN".to_vec(),
        }
    }

    fn id(text: &str) -> SymbolId {
        SymbolId(text.to_owned())
    }

    /// World 2026-27's rules of `countries`, `teams`, `baked`, `base`, `continental` and
    /// `draws`: no knockouts, no national tables of its own.
    fn world_2627(
        countries: &CountriesFile,
        teams: &BTreeMap<String, TeamJsonDocument>,
        baked: &BakedWorld,
        base: &Rules,
        continental: Vec<SymbolId>,
        draws: Draws,
    ) -> Result<Rules, ExtractError> {
        world(
            countries,
            teams,
            baked,
            base,
            WorldInputs {
                facts: &WORLD_2627_FACTS,
                continental,
                draws,
                knockouts: &[],
                national: None,
            },
        )
    }

    fn baked(countries: Vec<(u8, CountryEntry)>) -> BakedWorld {
        BakedWorld {
            bases: bases(),
            countries,
            season_countries: vec![8, 47],
            second_files: Vec::new(),
            country_team_files: vec![
                (47, "teams/ANDORRA.json".to_owned()),
                (187, "teams/GUESTS_AFC.json".to_owned()),
            ],
            squad_numbers: true,
            schedules: vec![FixtureSchedule {
                teams: 3,
                rounds: true,
                pairs: vec![(0, 1), (2, 0), (1, 2)],
            }],
            league_phases: true,
            league_phase_cups: Vec::new(),
            cups: Vec::new(),
            league_splits: vec![BakedSplit {
                country: 47,
                division: 0,
                table: table::encode(&split(), 0).expect("a table"),
            }],
            league_playoffs: vec![playoffs()],
            league_groups: vec![BakedGroups {
                country: 47,
                levels: vec![
                    (0, 1, [18, 0, 0, 0, 0, 0, 0, 0, 0], None),
                    (
                        1,
                        2,
                        [10, 12, 0, 0, 0, 0, 0, 0, 0],
                        Some("LIGA B".to_owned()),
                    ),
                ],
                clubs: vec![(300, 1, [0x21, 0xFF])],
            }],
            team_pools: vec![BakedPool {
                country: 47,
                file: 190,
                roster: "X_POOL.json".to_owned(),
                areas: vec![[0xFF, 0xFF]],
            }],
            uefa_seeds: Some(BakedUefaSeeds {
                countries: vec![(47, [1500, 666, 1666, 1000, 2000])],
                clubs: vec![(47, 3, 12)],
                cup_only: 8,
            }),
            benches: BakedBenches {
                divisions: vec![[43, 0xFF, 12, 0], [43, 1, 9, 0]],
                titles: vec![
                    (8, 9, 1, "FA CUP".to_owned()),
                    (0, 7, 0, "OFC CHAMPIONS LEAGUE".to_owned()),
                ],
            },
            level_cup: None,
            super_cups: Vec::new(),
            states: Vec::new(),
            conti: None,
            cup_clubs: Vec::new(),
            europe_knockouts: None,
            nationals: None,
            promedio: vec![(
                47,
                vec![BakedPromedio {
                    ordinal: 3,
                    matches_two: 27,
                    matches_one: 26,
                    points_two: 50,
                    points_one: 44,
                }],
            )],
        }
    }

    /// Country 47's play-offs: two divisions, the Italian rules, a spec of one play-off, a
    /// second team, two titles.
    fn playoffs() -> BakedPlayoffs {
        let mut rounds = [0xFF; 12];
        rounds[0] = 8;
        BakedPlayoffs {
            country: 47,
            divisions: 2,
            promoted: vec![0, 2],
            relegated: vec![2, 0],
            italy: 1,
            serie_b: 1,
            group_first: 2,
            groups: 3,
            spec: Some(vec![1, 0]),
            seconds: vec![[30, 0xFF], [31, 2]],
            second_top: 0xFF,
            second_flags: 3,
            names: vec![("PLAY-OFF".to_owned(), "PO".to_owned())],
            then: vec![3],
            rounds: vec![rounds],
            records: vec![None],
            combined: None,
            winners: vec![
                (0, None, "S22000".to_owned()),
                (0xFE, Some("STATE".to_owned()), "K00".to_owned()),
            ],
        }
    }

    /// Country 47's split: four clubs, no stage, three meetings of their own.
    fn split() -> LeagueSplit {
        LeagueSplit {
            country: 47,
            division: 0,
            clubs: 4,
            cycles: 3,
            days_before: 9,
            days: Vec::new(),
            weeks: None,
            stages: Vec::new(),
        }
    }

    fn countries(numbers: &[u8]) -> CountriesFile {
        CountriesFile {
            count: numbers.len(),
            countries: numbers
                .iter()
                .map(|&number| openswos_competitions_json_resource::Country {
                    number: TeamFileNumber(number),
                    name: "X".to_owned(),
                    define: "CN_X".to_owned(),
                    team_file: None,
                })
                .collect(),
        }
    }

    /// The base's rules: a competition's own round robin, a string, a class each.
    /// The base's finals: one of one qualifier.
    fn base_finals() -> FinalsQualifying {
        FinalsQualifying {
            file: None,
            finals: id("_worldCup2"),
            qualifiers: vec![FinalsQualifier {
                competition: id("_worldCupQualifyingGroup1"),
                places: 2,
                counted: None,
            }],
        }
    }

    fn base() -> Rules {
        Rules {
            calendar: None,
            country_details: None,
            team_files: None,
            season: Some(Season {
                end: SeasonEnd {
                    countries: vec![TeamFileNumber(8)],
                    own_country_first: true,
                    copa: None,
                    european: Some(EuropeanEnd {
                        cups: vec![id("_euroCup")],
                        seeds: Vec::new(),
                    }),
                    championship: None,
                    world_cup: Some(base_finals()),
                },
            }),
            fixtures: Some(Fixtures {
                odd_tournament_groups: false,
                schedules: Vec::new(),
                competition_schedules: vec![CompetitionSchedule {
                    competitions: vec![id("_europeanChampionships")],
                    schedule: Schedule {
                        teams: 2,
                        rounds: true,
                        pairs: vec![[1, 0]],
                    },
                }],
            }),
            strings: Some(Strings {
                symbols: BTreeMap::from([("_aCup".to_owned(), "CUP".to_owned())]),
                league_reset_name: "_aCup".to_owned(),
                cup_reset_name: "_aCup".to_owned(),
                tournament_reset_name: "_aCup".to_owned(),
                division_names: Vec::new(),
                cup_name: "_aCup".to_owned(),
                tournament_name: "_aCup".to_owned(),
                cup_round_names: Vec::new(),
            }),
            competition_classes: Some(CompetitionClasses {
                national_teams: vec![id("_worldCup")],
                continental: vec![id("_euroCup"), id("_copaLibertadores")],
                promotion_play_offs: Vec::new(),
                advanced_from: Vec::new(),
                appended_contests: Vec::new(),
                trophies: TrophyClasses::default(),
            }),
            draws: None,
            league_splits: None,
            league_playoffs: None,
            league_groups: None,
            team_pools: None,
            league_phases: None,
            national_cups: None,
            uefa_seeds: None,
            national_seasons: None,
            europe: None,
            match_rules: None,
            finance: None,
            benches: None,
            simulated_cups: None,
            super_cups: None,
            state_championships: None,
            continental_cups: None,
            european_knockouts: None,
            national_competitions: None,
            cup_clubs: None,
            transfer_market: None,
            corrections: None,
        }
    }

    /// An own draw of the World Cup.
    fn own_draws() -> Draws {
        Draws {
            own_draws: vec![OwnDraw {
                competitions: vec![id("_worldCup")],
                ranking: Ranking::ByGroup,
                stages: vec![StageDraw::Keep(24)],
            }],
            region_weights: RegionWeights {
                cup: [0; REGION_WEIGHTS],
                tournament: [1; REGION_WEIGHTS],
            },
        }
    }

    #[test]
    fn the_rules_are_the_installs_and_the_worlds() {
        let rules = world_2627(
            &countries(&[8, 47]),
            &BTreeMap::new(),
            &baked(vec![(8, entry(0)), (47, entry(0))]),
            &base(),
            vec![id("_copaLibertadores"), id("_contiTie")],
            own_draws(),
        )
        .expect("rules");
        assert_eq!(
            rules.calendar.map(|calendar| calendar.first_year),
            Some(2026)
        );
        assert_eq!(
            rules.country_details.map(|details| details.countries.len()),
            Some(2)
        );
        assert_eq!(
            rules.season.as_ref().map(|season| &season.end.countries),
            Some(&vec![TeamFileNumber(8), TeamFileNumber(47)])
        );
        let end = &rules.season.as_ref().expect("its season").end;
        assert_eq!(
            (&end.european, &end.championship, &end.world_cup),
            (
                &Some(EuropeanEnd {
                    cups: EUROPEAN_CUPS.map(id).to_vec(),
                    seeds: Vec::new(),
                }),
                &None,
                &Some(base_finals())
            ),
            "its own European cups, the base's seed groups and finals"
        );
        let fixtures = rules.fixtures.expect("fixtures");
        assert!(fixtures.odd_tournament_groups);
        assert_eq!(
            fixtures.schedules,
            [Schedule {
                teams: 3,
                rounds: true,
                pairs: vec![[0, 1], [2, 0], [1, 2]],
            }],
            "the install's"
        );
        assert_eq!(
            fixtures.competition_schedules,
            base().fixtures.expect("fixtures").competition_schedules,
            "the base's"
        );
        assert_eq!(
            rules.team_files.as_ref().map(|files| files.squad_numbers),
            Some(true)
        );
        assert_eq!(
            rules
                .team_files
                .as_ref()
                .map(|files| files.guest_files.clone()),
            Some(vec![GuestFile {
                number: TeamFileNumber(187),
                roster: "GUESTS_AFC.json".to_owned(),
            }]),
            "the world's own files no country has"
        );
        let todays = rules
            .team_files
            .as_ref()
            .and_then(|files| files.todays_names.clone())
            .expect("a world of today's names");
        assert_eq!(
            todays.files.len(),
            NATIONAL_FILES.count(),
            "the national files"
        );
        assert_eq!(
            (
                todays.names[0].name.as_str(),
                todays.names[3].today.as_str()
            ),
            ("YUGOSLAVIA", "CZECHIA")
        );
        let matches = rules.match_rules.expect("the Mod's match rules");
        assert_eq!(
            (matches.career_stoppage, matches.stoppage),
            (ERA_TODAY, ERA_1996),
            "a career's today's"
        );
        assert_eq!(matches.defaults, RULES_ON);
        assert_eq!(
            rules.transfer_market,
            Some(TRANSFER_MARKET),
            "the Mod's bids"
        );
        assert_eq!(rules.finance, Some(finance()), "the Mod's money");
        assert_eq!(
            rules.benches,
            Some(Benches {
                divisions: vec![
                    DivisionBench {
                        country: 43,
                        division: None,
                        named: 12,
                        extra_time_sub: false,
                    },
                    DivisionBench {
                        country: 43,
                        division: Some(1),
                        named: 9,
                        extra_time_sub: false,
                    },
                ],
                titles: vec![
                    TitleBench {
                        country: Some(8),
                        name: "FA CUP".to_owned(),
                        named: 9,
                        extra_time_sub: true,
                    },
                    TitleBench {
                        country: None,
                        name: "OFC CHAMPIONS LEAGUE".to_owned(),
                        named: 7,
                        extra_time_sub: false,
                    },
                ],
            }),
            "the install's, a country's own and a continental contest's keys left out"
        );
        assert_eq!(rules.strings, base().strings, "the base's");
        assert_eq!(rules.draws, Some(own_draws()), "the world's");
        assert_eq!(
            rules.league_splits,
            Some(LeagueSplits {
                splits: vec![split()]
            }),
            "the install's, decoded"
        );
        let mut rounds = vec![None; 12];
        rounds[0] = Some(8);
        assert_eq!(
            rules.league_playoffs,
            Some(LeaguePlayoffs {
                leagues: vec![PlayoffLeague {
                    country: 47,
                    divisions: 2,
                    promoted: vec![0, 2],
                    relegated: vec![2, 0],
                    fixed_tiers: Some(FixedTiers {
                        upper: 1,
                        lower_first: 2,
                        lower_groups: 3,
                    }),
                    spec: Some(vec![1, 0]),
                    second_teams: vec![
                        SecondTeam {
                            ordinal: 30,
                            first: None,
                        },
                        SecondTeam {
                            ordinal: 31,
                            first: Some(2),
                        },
                    ],
                    second_top: None,
                    second_play_offs: true,
                    second_leave_lowest: true,
                    play_offs: vec![PlayOffTexts {
                        name: "PLAY-OFF".to_owned(),
                        short: "PO".to_owned(),
                        then: Some(2),
                        rounds,
                        record: None,
                    }],
                    combined: None,
                    winners: vec![
                        WinnersLine {
                            division: 0,
                            title: None,
                            source: WinnersSource::StageTable {
                                table: 2,
                                days: 0x20,
                                index: 0,
                            },
                        },
                        WinnersLine {
                            division: 0xFE,
                            title: Some("STATE".to_owned()),
                            source: WinnersSource::PlayOff { play_off: 0 },
                        },
                    ],
                    promedio: vec![PromedioClub {
                        ordinal: 3,
                        points: [50, 44],
                        matches: [27, 26],
                    }],
                }],
                contests: Some(playoff_contests()),
            }),
            "the install's"
        );
        assert_eq!(
            rules.league_groups,
            Some(LeagueGroups {
                leagues: vec![GroupLeague {
                    country: 47,
                    levels: vec![
                        GroupLevel {
                            first: 0,
                            sizes: vec![18],
                            name: None,
                        },
                        GroupLevel {
                            first: 1,
                            sizes: vec![10, 12],
                            name: Some("LIGA B".to_owned()),
                        },
                    ],
                    clubs: vec![GroupClub {
                        slot: 300,
                        division: 1,
                        areas: [0x21, 0xFF],
                    }],
                }],
            })
        );
        assert_eq!(
            rules.team_pools,
            Some(TeamPools {
                pools: vec![TeamPool {
                    country: 47,
                    file: 190,
                    roster: "X_POOL.json".to_owned(),
                    areas: vec![[0xFF, 0xFF]],
                }],
            })
        );
        assert_eq!(
            rules.uefa_seeds,
            Some(UefaSeeds {
                associations: vec![UefaAssociation {
                    country: 47,
                    seasons: [1500, 666, 1666, 1000, 2000],
                }],
                clubs: vec![UefaClub {
                    country: 47,
                    ordinal: 3,
                    units: 12,
                }],
                cup_only: 8,
            })
        );
        let classes = rules.competition_classes.expect("classes");
        assert_eq!(classes.national_teams, [id("_worldCup")]);
        assert_eq!(
            classes.continental,
            [id("_euroCup"), id("_copaLibertadores"), id("_contiTie")],
            "the base's, and the world's records of upstream's ids once"
        );
    }

    #[test]
    fn play_offs_the_file_cannot_hold_are_named() {
        let rules = |change: fn(&mut BakedPlayoffs)| {
            let mut baked = baked(vec![(8, entry(0)), (47, entry(0))]);
            change(&mut baked.league_playoffs[0]);
            world_2627(
                &countries(&[8, 47]),
                &BTreeMap::new(),
                &baked,
                &base(),
                Vec::new(),
                own_draws(),
            )
            .map(|rules| rules.league_playoffs)
        };
        let error = rules(|league| league.second_flags = 4).expect_err("a flag past");
        assert_eq!(
            error.to_string(),
            "the play-offs of country 47: a second teams' flag past play-offs and the pool"
        );
        let error = rules(|league| league.italy = 0).expect_err("tiers without the rules");
        assert!(
            error.to_string().contains("without the Italian rules"),
            "{error}"
        );
        let plain = rules(|league| {
            league.italy = 0;
            (league.serie_b, league.group_first, league.groups) = (0, 0, 0);
            league.second_flags = 0;
            league.second_top = 2;
        })
        .expect("rules")
        .expect("play-offs");
        let league = &plain.leagues[0];
        assert_eq!(
            (
                league.fixed_tiers,
                league.second_top,
                league.second_play_offs
            ),
            (None, Some(2), false)
        );
    }

    #[test]
    fn the_play_off_contests_are_upstream_s_ids_and_names() {
        let contests = playoff_contests();
        assert_eq!((contests.knockout_id, contests.groups_id), (200, 248));
        let names = |names: &ContestNames| (names.name.clone(), names.short.clone());
        assert_eq!(
            [
                &contests.default_names,
                &contests.group_play_out,
                &contests.group_placement,
                &contests.upper_play_out,
                &contests.upper_play_off,
                &contests.lower_play_off,
            ]
            .map(names),
            [
                ("PLAY-OFF", "PLAY-OFF"),
                ("PLAY-OUT ", "PLAY-OUT"),
                ("PLAY-OFF ", "PLAY-OFF"),
                ("PLAY-OUT SERIE B", "PLAY-OUT"),
                ("PLAY-OFF SERIE B", "PLAY-OFF"),
                ("PLAY-OFF SERIE C", "PLAY-OFF"),
            ]
            .map(|(name, short)| (name.to_owned(), short.to_owned()))
        );
        assert_eq!(contests.preliminary_round, "PRELIMINARY ROUND");
    }

    #[test]
    fn groups_the_file_cannot_hold_are_named() {
        let rules = |level: (u8, u8, [u8; 9], Option<String>)| {
            let mut baked = baked(vec![(8, entry(0)), (47, entry(0))]);
            baked.league_groups[0].levels = vec![level];
            world_2627(
                &countries(&[8, 47]),
                &BTreeMap::new(),
                &baked,
                &base(),
                Vec::new(),
                own_draws(),
            )
        };
        let error = rules((0, 0, [0; 9], None)).expect_err("no group");
        assert!(error.to_string().contains("a level of no group"), "{error}");
        let error = rules((0, 1, [5, 6, 0, 0, 0, 0, 0, 0, 0], None)).expect_err("a size past");
        assert_eq!(
            error.to_string(),
            "the groups of country 47: a size past a level's groups"
        );
        assert!(rules((0, 9, [1; 9], None)).is_ok());
    }

    #[test]
    fn a_split_table_that_does_not_decode_or_is_listed_elsewhere_is_named() {
        let rules = |table: Vec<u8>, division: u8| {
            let mut baked = baked(vec![(8, entry(0)), (47, entry(0))]);
            baked.league_splits = vec![BakedSplit {
                country: 47,
                division,
                table,
            }];
            world_2627(
                &countries(&[8, 47]),
                &BTreeMap::new(),
                &baked,
                &base(),
                Vec::new(),
                own_draws(),
            )
        };
        let table = table::encode(&split(), 0).expect("a table");
        let error = rules(table[..15].to_vec(), 0).expect_err("cut short");
        assert!(
            error
                .to_string()
                .starts_with("the split table of country 47, division 0: "),
            "{error}"
        );
        let error = rules(table, 1).expect_err("listed elsewhere");
        assert_eq!(
            error.to_string(),
            "a split listed as country 47, division 1 states another"
        );
    }

    #[test]
    fn each_country_takes_its_adjective() {
        let rules = world_2627(
            &countries(&[8]),
            &BTreeMap::new(),
            &baked(vec![(8, entry(0))]),
            &base(),
            Vec::new(),
            own_draws(),
        )
        .expect("rules");
        let details = rules.country_details.expect("details");
        assert_eq!(details.countries[0].adjective, "XAN");
    }

    #[test]
    fn the_league_phases_name_each_cup_s_qualifying_ties() {
        let phases = league_phases();
        let ties: Vec<(u8, &str)> = phases
            .qualifying_ties
            .iter()
            .map(|tie| (tie.competition, tie.names[1].as_str()))
            .collect();
        assert_eq!(
            ties,
            [(239, "QUAL. CL"), (240, "QUAL. EL"), (241, "QUAL. UECL")]
        );
        assert_eq!(
            phases.qualifying_ties[2].names[0], "QUAL. CONFERENCE LEAGUE",
            "its long name"
        );
    }

    #[test]
    fn a_guest_file_outside_the_rosters_is_named() {
        let mut outside = baked(vec![(8, entry(0)), (47, entry(0))]);
        outside.country_team_files = vec![(187, "data/GUESTS.json".to_owned())];
        let error = world_2627(
            &countries(&[8, 47]),
            &BTreeMap::new(),
            &outside,
            &base(),
            Vec::new(),
            own_draws(),
        )
        .expect_err("not a roster");
        assert_eq!(
            error.to_string(),
            "upstream's team file 187 is data/GUESTS.json, not a roster in teams/"
        );
    }

    #[test]
    fn a_country_the_table_lacks_is_named() {
        let error = world_2627(
            &countries(&[8, 47]),
            &BTreeMap::new(),
            &baked(vec![(8, entry(0))]),
            &base(),
            Vec::new(),
            own_draws(),
        )
        .expect_err("no entry");
        assert!(error.to_string().contains("country 47"), "{error}");
    }

    #[test]
    fn a_base_without_fixtures_is_named() {
        let error = world_2627(
            &countries(&[8]),
            &BTreeMap::new(),
            &baked(vec![(8, entry(0))]),
            &Rules::default(),
            Vec::new(),
            own_draws(),
        )
        .expect_err("no fixtures");
        assert_eq!(
            error.to_string(),
            "the base package has no rules/fixtures.json"
        );
        let mut without_strings = base();
        without_strings.strings = None;
        let error = world_2627(
            &countries(&[8]),
            &BTreeMap::new(),
            &baked(vec![(8, entry(0))]),
            &without_strings,
            Vec::new(),
            own_draws(),
        )
        .expect_err("no strings");
        assert_eq!(
            error.to_string(),
            "the base package has no rules/strings.json"
        );
    }
}
