//! The world: what a world package says the football world is, typed and validated
//! (docs/PLAN.md §5.2). Today a package gives its identity, its countries and its
//! competitions with the tables that tie them together; the rules upstream hardcodes join
//! as the inventory (M4 #4) and the competition and career ports (M5, M7) give them files.
//!
//! [`World::from_package`] checks the package whole and reports every problem, each naming
//! its file and field: the ten competition files at their paths, one definition per id,
//! every reference naming a record of the right kind, every country a country of the world,
//! each record of a type its file holds. References become typed handles ([`LeagueRef`],
//! [`CompetitionRef`]…) into the world that made them. The records' numbers are kept as
//! read: their meaning is the competition engine's (M5).
// The original game has no floating point: every decision is integer arithmetic, and
// results must be bit-exact on every platform.
#![deny(clippy::float_arithmetic)]

mod classes;
mod competitions;
pub mod continental_cups;
mod corrections;
mod countries;
pub mod data;
mod draws;
mod files;
mod groups;
mod ids;
mod knockouts;
mod national_cups;
mod phases;
mod playoffs;
mod resolved;
mod rules;
mod schedules;
mod simulated_cups;
mod splits;
pub(crate) mod state_championships;
mod super_cups;
mod tables;
mod texts;
mod uefa_seeds;
pub mod validation;

#[cfg(any(test, feature = "testing"))]
pub mod fixture;

use std::collections::{BTreeMap, BTreeSet};

use openswos_common::{BugFixes, Exporter, TeamFileNumber};
use openswos_competitions_json_resource::{CompetitionHeader, Continent, SymbolId};
use openswos_national_teams_json_resource::NationalTeams;
use openswos_tmd_resource::TmdFileFormat;
use openswos_world_package_resource::{BTeams, WorldPackage, WorldTag};
use openswos_world_rules_resource::{
    Benches, BidRule, ContinentalCups, CopaQualifying, EuropeanKnockouts, Finance, FinanceSettings,
    FirstSeasonFile, KNOCKOUT_CUPS, NationalCompetitions, NationalSeasons, RegionWeights,
    RuleSettings, SeasonEnd, SimulatedCups, StateChampionships, StateCountry, SuperCups,
    TieContest,
};

pub use classes::{Class, Source};
pub use competitions::{
    CompetitionRef, Cup, CupRef, League, LeagueLink, LeagueRef, Playoff, PlayoffRef, Tournament,
    TournamentRef,
};
pub use continental_cups::ContinentalTemplates;
pub use countries::{Countries, Country};
pub use data::GameData;
pub use resolved::{
    ContestSlot, GroupRules, ResolveError, WorldDivision, WorldKnockout, WorldTournament,
    slot_header,
};
pub use rules::{SECOND_FILE_SLOTS, TEAM_FILES, TeamNumbering};
pub(crate) use state_championships::StateContests;
pub use tables::{
    Berths, BlockLeague, CareerContest, GroupEntry, LeagueBlock, QualifyingGroup, SeedBucket,
    TableContent,
};
pub(crate) use tables::{BlockRef, CountryTable, GroupRef};
pub use texts::NameBytes;
pub(crate) use texts::Texts;
pub use validation::{Invalid, Location, Problem, StateLimit, ValidationError};

use self::classes::{Classes, SeasonClasses};
use self::competitions::{Resolver, competition_ref};
pub(crate) use self::files::Slot;
use self::ids::Ids;
use self::rules::Details;
use crate::validation::Problems;
use openswos_competition::league::split::Split;
use openswos_competition::league_phase::PhaseContests;
use openswos_competition::league_playoffs::{PlayoffRules, rules_of};
use openswos_competition::national_cups::NationalCup;
use openswos_competition::running::RunningCompetition;
use openswos_competition::schedule::{Schedule, Schedules};
use openswos_competition::tournament::OwnDraws;
use openswos_competition::uefa_access::CUPS;
use openswos_competition::uefa_coef::{CoefWorld, UefaSeeds};
use openswos_sim::{GameType, ModRules, StoppageEra};

/// The division of a club of no league (`Team_IsOutsideLeague`'s 4, a country of no league's).
const NO_LEAGUE_DIVISION: u8 = 4;
use openswos_world_rules_resource::{
    GroupLeague, MatchRules, PlayoffContests, TeamPool, TodaysNames,
};

/// The setting of a new career's computer clubs' replacements (upstream src/cpu_repl.c
/// `CpuRepl_NewCareer`: `cpu_replacements`, read in every world): on FROM SQUAD, off INVENTED.
pub const REPLACEMENTS_SETTING: &str = "cpu_replacements";

/// A world's setting of no rule (a key not one of [`RuleSettings::KEYS`],
/// [`FinanceSettings::KEYS`] or [`REPLACEMENTS_SETTING`]).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("no world setting {0}")]
pub struct NoSetting(pub String);

/// `changed`'s keys checked: each a world's setting's ([`RuleSettings::KEYS`],
/// [`FinanceSettings::KEYS`], [`REPLACEMENTS_SETTING`]).
fn check_settings(changed: &[(String, bool)]) -> Result<(), NoSetting> {
    match changed.iter().find(|(key, _)| {
        !RuleSettings::KEYS.contains(&key.as_str())
            && !FinanceSettings::KEYS.contains(&key.as_str())
            && key != REPLACEMENTS_SETTING
    }) {
        Some((key, _)) => Err(NoSetting(key.clone())),
        None => Ok(()),
    }
}

/// A world, valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct World {
    /// Its tag.
    tag: WorldTag,
    /// Its name.
    name: String,
    /// Its countries.
    countries: Countries,
    /// Its ids.
    ids: Ids,
    /// Its leagues, in `leagues.json`'s order.
    leagues: Vec<League>,
    /// Its cups, in `cups.json`'s order.
    cups: Vec<Cup>,
    /// Its tournaments, in `tournaments.json`'s order.
    tournaments: Vec<Tournament>,
    /// Its play-offs, in `playoffs.json`'s order.
    playoffs: Vec<Playoff>,
    /// Its qualifying groups.
    qualifying_groups: Vec<QualifyingGroup>,
    /// Its league blocks.
    league_blocks: Vec<LeagueBlock>,
    /// Its career index.
    career: Vec<CareerContest>,
    /// Its competition tables.
    country_tables: Vec<CountryTable>,
    /// Its UEFA Cup berths.
    seed_buckets: Vec<SeedBucket>,
    /// The year its first season starts.
    first_year: u16,
    /// Each country's continent and adjective.
    details: BTreeMap<TeamFileNumber, Details>,
    /// How it numbers its clubs.
    team_numbering: TeamNumbering,
    /// How its seasons end.
    season_end: SeasonEnd,
    /// Its round robins.
    schedules: Schedules,
    /// Whether its tournaments' groups may hold an odd number of clubs.
    odd_tournament_groups: bool,
    /// Its texts.
    texts: Texts,
    /// Its classes of competition.
    classes: Classes,
    /// Its season end's classes: the leagues of promotion play-offs, the cups advanced from
    /// another record.
    season_classes: SeasonClasses,
    /// Its tournaments drawn by their own tables, with the places a first stage keeps.
    own_draws: OwnDraws,
    /// The divisions its careers' cups and tournaments draw their clubs from
    /// (`rules/draws.json`).
    region_weights: RegionWeights,
    /// Its split divisions (`rules/league_splits.json`), in their order.
    splits: Vec<Split>,
    /// Its leagues' play-off rules (`rules/league_playoffs.json`), in their order.
    play_off_rules: Vec<PlayoffRules>,
    /// The contests a career club plays of them, none for none
    /// (`rules/league_playoffs.json`'s `contests`).
    playoff_contests: Option<PlayoffContests>,
    /// The tournament a career club's contest of groups is written over, none for none.
    playoff_groups_template: Option<TournamentRef>,
    /// Its leagues with parallel groups (`rules/league_groups.json`), in their order.
    league_groups: Vec<GroupLeague>,
    /// Its off-file pools (`rules/team_pools.json`), in their order.
    team_pools: Vec<TeamPool>,
    /// Its national teams renamed as their files load (`rules/team_files.json`), none for
    /// none.
    todays_names: Option<TodaysNames>,
    /// The SWOS 96/97 Mod's match rules it plays (`rules/match_rules.json`), none for none.
    match_rules: Option<MatchRules>,
    /// The SWOS 96/97 Mod's club money it pays (`rules/finance.json`), none for none.
    finance: Option<Finance>,
    /// Its long benches (`rules/benches.json`), none for none.
    benches: Option<Benches>,
    /// Its cups the game simulates (`rules/simulated_cups.json`), none for none.
    simulated_cups: Option<SimulatedCups>,
    /// Its Super Cups (`rules/super_cups.json`), none for none.
    super_cups: Option<SuperCups>,
    /// Its other confederations' club cups (`rules/continental_cups.json`), none for none.
    continental_cups: Option<ContinentalCups>,
    /// The records its career club's main rounds' contests are written over, none for a world
    /// of no continental cups.
    continental_templates: Option<ContinentalTemplates>,
    /// Its state championships (`rules/state_championships.json`), none for none.
    state_championships: Option<StateChampionships>,
    /// Its state contests' record, none for a world of no state championships.
    state_contests: Option<StateContests>,
    /// The play-off its slots' cups' records are written over, none for a world of none.
    slot_header: Option<PlayoffRef>,
    /// The contests it plays as league phases (`rules/league_phases.json`).
    league_phases: PhaseContests,
    /// The contests of the career club's qualifying ties, a cup's each (`rules/league_phases.json`).
    qualifying_ties: Option<[TieContest; CUPS]>,
    /// Its national and league cups' draws (`rules/national_cups.json`), in their order.
    national_cups: Vec<NationalCup>,
    /// Its UEFA coefficients' seeds, none for none.
    uefa_seeds: Option<UefaSeeds>,
    /// A national coach's seasons (`rules/national_seasons.json`), none for none.
    national_seasons: Option<NationalSeasons>,
    /// Its European cups played as knockouts, each country's places
    /// (`rules/european_knockouts.json`), none for none.
    european_knockouts: Option<EuropeanKnockouts>,
    /// Its national competitions' cycles (`rules/national_competitions.json`), none for none.
    national_competitions: Option<NationalCompetitions>,
    /// The clubs its countries' cups draw from (`rules/cup_clubs.json`), in their order.
    cup_clubs: Vec<GroupLeague>,
    /// Which players its clubs bid for (`rules/transfer_market.json`), none for the original's.
    bid_rule: Option<BidRule>,
    /// Its national teams (`competitions/national_teams.json`), none for none.
    national_teams: Option<NationalTeams>,
    /// Its B teams and their countries' call-up rules (`competitions/bteams.json`), none for
    /// none.
    b_teams: Option<BTeams>,
    /// Its European cups' first season's clubs' files (`rules/europe.json`), none for none.
    first_season_files: Option<Vec<FirstSeasonFile>>,
    /// The first season's clubs' records of each file the package holds (`teams/*.TMD`).
    first_season_clubs: BTreeMap<String, Vec<[u8; openswos_sim::RECORD_LEN]>>,
    /// The competitions it plays: those its career index, its country tables or its
    /// qualifying groups name, and the play-offs and blocks their leagues lead to.
    played: BTreeSet<CompetitionRef>,
}

impl World {
    /// The world `package` describes, every one of the original's bugs fixed
    /// ([`World::with_fixes`]).
    ///
    /// # Errors
    ///
    /// [`Invalid`], with every problem the package has.
    pub fn from_package(package: &WorldPackage) -> Result<Self, Invalid> {
        Self::with_fixes(package, BugFixes::default())
    }

    /// The world `package` describes, its leagues as its `rules/corrections.json` corrects them
    /// or, without [`BugFixes::LEAGUES`] in `fixes`, as its competition files give them.
    ///
    /// # Errors
    ///
    /// [`Invalid`], with every problem the package has.
    pub fn with_fixes(package: &WorldPackage, fixes: BugFixes) -> Result<Self, Invalid> {
        let mut problems = Problems::default();
        let world = build(package, fixes, &mut problems);
        problems.finish(world)
    }

    /// Its tag (`9697`, `2627`).
    #[must_use]
    pub fn tag(&self) -> &WorldTag {
        &self.tag
    }

    /// Its name (`World 1996-97`).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Its countries.
    #[must_use]
    pub fn countries(&self) -> &Countries {
        &self.countries
    }

    /// The competition called `id`.
    #[must_use]
    pub fn competition(&self, id: &SymbolId) -> Option<CompetitionRef> {
        competition_ref(&self.ids, id)
    }

    /// The id of `competition`.
    #[must_use]
    pub fn competition_id(&self, competition: CompetitionRef) -> &SymbolId {
        match competition {
            CompetitionRef::League(league) => &self.league(league).record.id,
            CompetitionRef::Cup(cup) => &self.cup(cup).record.id,
            CompetitionRef::Tournament(tournament) => &self.tournament(tournament).record.id,
            CompetitionRef::Playoff(playoff) => &self.playoff(playoff).record.id,
        }
    }

    /// The header of `competition`'s record.
    #[must_use]
    pub fn header(&self, competition: CompetitionRef) -> &CompetitionHeader {
        match competition {
            CompetitionRef::League(league) => &self.league(league).record.comp,
            CompetitionRef::Cup(cup) => &self.cup(cup).record.comp,
            CompetitionRef::Tournament(tournament) => &self.tournament(tournament).record.comp,
            CompetitionRef::Playoff(playoff) => &self.playoff(playoff).record.comp,
        }
    }

    /// The name table of `competition`'s record, resolved (upstream `comp_name_table`'s: a
    /// league's two a division).
    #[must_use]
    pub fn names(&self, competition: CompetitionRef) -> &[NameBytes] {
        match competition {
            CompetitionRef::League(league) => &self.league(league).names,
            CompetitionRef::Cup(cup) => &self.cup(cup).names,
            CompetitionRef::Tournament(tournament) => &self.tournament(tournament).names,
            CompetitionRef::Playoff(playoff) => &self.playoff(playoff).names,
        }
    }

    /// Its leagues.
    #[must_use]
    pub fn leagues(&self) -> &[League] {
        &self.leagues
    }

    /// The league `league`, which must be this world's.
    #[must_use]
    pub fn league(&self, league: LeagueRef) -> &League {
        &self.leagues[league.0]
    }

    /// Its cups.
    #[must_use]
    pub fn cups(&self) -> &[Cup] {
        &self.cups
    }

    /// The cup `cup`, which must be this world's.
    #[must_use]
    pub fn cup(&self, cup: CupRef) -> &Cup {
        &self.cups[cup.0]
    }

    /// Its tournaments.
    #[must_use]
    pub fn tournaments(&self) -> &[Tournament] {
        &self.tournaments
    }

    /// The tournament `tournament`, which must be this world's.
    #[must_use]
    pub fn tournament(&self, tournament: TournamentRef) -> &Tournament {
        &self.tournaments[tournament.0]
    }

    /// Its play-offs.
    #[must_use]
    pub fn playoffs(&self) -> &[Playoff] {
        &self.playoffs
    }

    /// The play-off `playoff`, which must be this world's.
    #[must_use]
    pub fn playoff(&self, playoff: PlayoffRef) -> &Playoff {
        &self.playoffs[playoff.0]
    }

    /// Its qualifying groups.
    #[must_use]
    pub fn qualifying_groups(&self) -> &[QualifyingGroup] {
        &self.qualifying_groups
    }

    /// The qualifying group `group`, which must be this world's.
    #[must_use]
    pub fn qualifying_group(&self, group: GroupRef) -> &QualifyingGroup {
        &self.qualifying_groups[group.0]
    }

    /// Its league blocks.
    #[must_use]
    pub fn league_blocks(&self) -> &[LeagueBlock] {
        &self.league_blocks
    }

    /// The league block `block`, which must be this world's.
    #[must_use]
    pub fn league_block(&self, block: BlockRef) -> &LeagueBlock {
        &self.league_blocks[block.0]
    }

    /// Its career index.
    #[must_use]
    pub fn career(&self) -> &[CareerContest] {
        &self.career
    }

    /// Its competition tables.
    #[must_use]
    pub fn country_tables(&self) -> &[CountryTable] {
        &self.country_tables
    }

    /// Whether a club of country `country`'s file in division `division` plays outside the
    /// country's league (upstream src/teams.c `Team_IsOutsideLeague`): past the divisions of its
    /// table's first competition when that is a league; else in the division of none (a country
    /// of no league, or a region's table, which upstream reads as no competition's: the
    /// national teams' files, of no club).
    #[must_use]
    pub fn outside_league(&self, country: TeamFileNumber, division: u8) -> bool {
        let first = self
            .country_tables
            .iter()
            .find(|table| table.number == country)
            .and_then(|table| match &table.content {
                TableContent::Own { leagues, cups, .. } => leagues
                    .first()
                    .map(|&league| CompetitionRef::League(league))
                    .or_else(|| cups.first().map(|&cup| CompetitionRef::Cup(cup))),
                TableContent::Region(_) => None,
            });
        match first {
            Some(CompetitionRef::League(league)) => {
                usize::from(division) >= self.league(league).record.divisions.len()
            }
            Some(
                CompetitionRef::Cup(_) | CompetitionRef::Tournament(_) | CompetitionRef::Playoff(_),
            )
            | None => division == NO_LEAGUE_DIVISION,
        }
    }

    /// Its UEFA Cup berths.
    #[must_use]
    pub fn seed_buckets(&self) -> &[SeedBucket] {
        &self.seed_buckets
    }

    /// The year its first season starts (`rules/calendar.json`).
    #[must_use]
    pub fn first_year(&self) -> u16 {
        self.first_year
    }

    /// The continent of `country` (`rules/country_details.json`); every country of the world
    /// has one.
    #[must_use]
    pub fn continent(&self, country: TeamFileNumber) -> Option<Continent> {
        self.details.get(&country).map(|details| details.continent)
    }

    /// The adjective of `country`, a byte a character (`rules/country_details.json`); every
    /// country of the world has one.
    #[must_use]
    pub fn adjective(&self, country: TeamFileNumber) -> Option<&[u8]> {
        self.details
            .get(&country)
            .map(|details| details.adjective.as_slice())
    }

    /// Its texts (`rules/strings.json`): the names a league falls back on. The records' names
    /// are resolved already (`League::names`…).
    #[must_use]
    pub fn texts(&self) -> &Texts {
        &self.texts
    }

    /// The class of the competition of id `comp_id` (a record's `compId`, which its career copy
    /// shares: `rules/competition_classes.json`'s `trophies`), [`Class::Other`] when it is in
    /// none.
    #[must_use]
    pub fn class_of(&self, comp_id: u8) -> Class {
        self.classes
            .trophies
            .iter()
            .find(|&&(competition, _)| self.header(competition).comp_id.byte() == comp_id)
            .map_or(Class::Other, |&(_, class)| class)
    }

    /// The round robin the groups of `competition`, running, play (upstream
    /// `getCurrentFixtureTeamPtrs`): its record's own, by its id, when the world gives it one
    /// (the European Championships'), else its groups' size's; none without one of their size.
    #[must_use]
    pub fn round_robin(&self, competition: &RunningCompetition) -> Option<&Schedule> {
        let teams = u8::try_from(competition.total_matches_in_round()).ok()?;
        let own = self
            .schedules
            .own()
            .find(|&own| self.header(own).comp_id.byte() == competition.comp_id());
        match own {
            Some(own) => self.schedules.of(own, teams),
            None => self.schedules.of_size(teams),
        }
    }

    /// Whether `competition`, played from `source`, is a national teams' competition: its
    /// name takes no country (`rules/competition_classes.json`).
    #[must_use]
    pub fn is_national_teams(&self, competition: CompetitionRef, source: Source) -> bool {
        self.classes.national_teams.contains(&(competition, source))
    }

    /// The adjective `competition`'s name takes before it, played from `source`: its record's
    /// country's, unless it is a national teams' competition (upstream diy_competition.c
    /// `prependCountryNameIfClub`); none for a record of no country.
    #[must_use]
    pub(crate) fn name_prefix(&self, competition: CompetitionRef, source: Source) -> Option<&[u8]> {
        if self.is_national_teams(competition, source) {
            return None;
        }
        let country = self.header(competition).team_number.byte();
        self.adjective(TeamFileNumber(country))
    }

    /// Its tournaments' own draws, whose stages are drawn by their own tables
    /// (`rules/draws.json`): every other the engine's.
    #[must_use]
    pub fn own_draws(&self) -> &OwnDraws {
        &self.own_draws
    }

    /// The divisions its careers' cups and tournaments draw their clubs from
    /// (`rules/draws.json`; upstream `_careerRegionPickWeightsTable`, `…2`).
    #[must_use]
    pub fn region_weights(&self) -> &RegionWeights {
        &self.region_weights
    }

    /// Its split divisions (`rules/league_splits.json`), in their order: a running split league
    /// names its own by its place among them.
    #[must_use]
    pub fn splits(&self) -> &[Split] {
        &self.splits
    }

    /// The split of `country`'s league division `division` when it has `clubs` clubs, none
    /// for none (`rules/league_splits.json`). Faithful to the original: of two splits of one
    /// division the last (upstream `LeagueSplit_Init`).
    #[must_use]
    pub fn league_split(&self, country: TeamFileNumber, division: u8, clubs: u8) -> Option<&Split> {
        self.splits.iter().rev().find(|split| {
            split.country() == country && split.division() == division && split.clubs() == clubs
        })
    }

    /// The play-off rules of `country`'s league, none for the original's play-offs
    /// (`rules/league_playoffs.json`). Faithful to the original: of two of one country the last
    /// (upstream `playoffs_of`).
    #[must_use]
    pub fn league_playoffs(&self, country: TeamFileNumber) -> Option<&PlayoffRules> {
        rules_of(&self.play_off_rules, country)
    }

    /// Every league's play-off rules (`rules/league_playoffs.json`), in their order.
    #[must_use]
    pub fn play_off_rules(&self) -> &[PlayoffRules] {
        &self.play_off_rules
    }

    /// The contests a career club plays of its league's play-offs (upstream
    /// src/world_playoff.c): their ids and names; none in a world whose career plays none,
    /// each decided at the season end (`rules/league_playoffs.json`'s `contests`).
    #[must_use]
    pub fn playoff_contests(&self) -> Option<&PlayoffContests> {
        self.playoff_contests.as_ref()
    }

    /// The tournament a career club's contest of groups is written over (upstream
    /// src/world_playoff.c `groups_record`'s `_euroCup`), none in a world of no such contests.
    #[must_use]
    pub fn playoff_groups_template(&self) -> Option<TournamentRef> {
        self.playoff_groups_template
    }

    /// `country`'s league with parallel groups, none for a chain of single divisions
    /// (`rules/league_groups.json`; upstream `LeagueGroups_ForCountry`: the first of the
    /// country's).
    #[must_use]
    pub fn league_groups(&self, country: TeamFileNumber) -> Option<&GroupLeague> {
        self.league_groups
            .iter()
            .find(|league| league.country == country.0)
    }

    /// Its leagues with parallel groups (`rules/league_groups.json`; upstream
    /// `World_LeagueGroups`), in their order.
    #[must_use]
    pub fn group_leagues(&self) -> &[GroupLeague] {
        &self.league_groups
    }

    /// Its off-file pools (`rules/team_pools.json`), in their order.
    #[must_use]
    pub fn team_pools(&self) -> &[TeamPool] {
        &self.team_pools
    }

    /// Its national teams renamed as their files load (`rules/team_files.json`), none for
    /// none.
    #[must_use]
    pub fn todays_names(&self) -> Option<&TodaysNames> {
        self.todays_names.as_ref()
    }

    /// The SWOS 96/97 Mod's match rules it plays (`rules/match_rules.json`; upstream
    /// `WorldRules_World`), none for none: the original game's matches.
    #[must_use]
    pub fn match_rules(&self) -> Option<&MatchRules> {
        self.match_rules.as_ref()
    }

    /// The Mod's rules it plays, each by its default ([`MatchRules::defaults`]) but those the
    /// player's settings `changed` turn on or off (upstream `WorldRules_On`: SWOS.ini's
    /// `[mod.world<tag>]`, by their keys, [`RuleSettings::KEYS`]); none of them in a world
    /// without them.
    ///
    /// # Errors
    ///
    /// [`NoSetting`] for a setting of no rule.
    pub fn mod_rules(&self, changed: &[(String, bool)]) -> Result<ModRules, NoSetting> {
        check_settings(changed)?;
        let Some(rules) = &self.match_rules else {
            return Ok(ModRules::NONE);
        };
        let mut settings = rules.defaults;
        for (key, on) in changed {
            settings.set(key, *on);
        }
        Ok(ModRules::of(&settings))
    }

    /// The SWOS 96/97 Mod's club money it pays (`rules/finance.json`; upstream
    /// src/world_finance.c, every world but 96/97), none for none: the original game's money.
    #[must_use]
    pub fn finance(&self) -> Option<&Finance> {
        self.finance.as_ref()
    }

    /// Which of the career club's players its clubs bid for (`rules/transfer_market.json`;
    /// upstream `offerRuleA`), none for none: whoever else a club has, as in the original.
    #[must_use]
    pub fn bid_rule(&self) -> Option<BidRule> {
        self.bid_rule
    }

    /// The Mod's money's switches a new career starts with, each by its default
    /// ([`Finance::defaults`]) but those the player's settings `changed` turn on or off
    /// (upstream `UefaPrize_NewCareer`, `Ffp_NewCareer`: `ModApi_SettingInt`, by their keys,
    /// [`FinanceSettings::KEYS`]; upstream reads them under World 2026-27's mod in every world,
    /// each world its own here); none in a world without the money.
    ///
    /// # Errors
    ///
    /// [`NoSetting`] for a setting of no rule.
    pub fn finance_settings(
        &self,
        changed: &[(String, bool)],
    ) -> Result<Option<FinanceSettings>, NoSetting> {
        check_settings(changed)?;
        Ok(self.finance.as_ref().map(|finance| {
            let mut settings = finance.defaults;
            for (key, on) in changed {
                settings.set(key, *on);
            }
            settings
        }))
    }

    /// The stoppage time a match of game `game` adds by `rules` (upstream `Stoppage_Reset`'s
    /// era: a career's, or every other game's): none in a world without the Mod's rules, without
    /// STOPPAGE TIME, or in a training game (`Stoppage_Wanted`).
    #[must_use]
    pub fn stoppage(
        &self,
        rules: &ModRules,
        game: GameType,
        training: bool,
    ) -> Option<StoppageEra> {
        let eras = self.match_rules.as_ref()?;
        if !rules.stoppage || training {
            return None;
        }
        let era = match game {
            GameType::Career => eras.career_stoppage,
            GameType::NoCompetition | GameType::Competition | GameType::Season => eras.stoppage,
        };
        Some(StoppageEra {
            caps: era.caps,
            base: era.base,
            dead_ball_ticks: era.dead_ball_ticks,
        })
    }

    /// The contests it plays as league phases (`rules/league_phases.json`; upstream
    /// src/league_phase.c `ours_id`).
    #[must_use]
    pub fn league_phases(&self) -> &PhaseContests {
        &self.league_phases
    }

    /// The contests of the career club's qualifying ties, the Champions League's, the Europa
    /// League's, the Conference League's (`rules/league_phases.json`; upstream src/uefa_coef.c
    /// `make_tie`'s ids and `kTieName`); none, it plays none.
    #[must_use]
    pub fn qualifying_ties(&self) -> Option<&[TieContest; CUPS]> {
        self.qualifying_ties.as_ref()
    }

    /// Its national and league cups' draws (`rules/national_cups.json`; upstream
    /// `World_Cups`), in their order.
    #[must_use]
    pub fn national_cups(&self) -> &[NationalCup] {
        &self.national_cups
    }

    /// Its UEFA coefficients' seeds (`rules/uefa_seeds.json`; upstream `World_UefaSeeds`), none
    /// when it keeps no coefficients.
    #[must_use]
    pub fn uefa_seeds(&self) -> Option<&UefaSeeds> {
        self.uefa_seeds.as_ref()
    }

    /// A national coach's seasons (`rules/national_seasons.json`), none for a world without
    /// them (`career::national_data` reads them).
    #[must_use]
    pub fn national_seasons(&self) -> Option<&NationalSeasons> {
        self.national_seasons.as_ref()
    }

    /// Its European cups played as knockouts (`rules/european_knockouts.json`; upstream
    /// `World_EuropeKnockouts`, a classic world's), none for a world without them: the original
    /// qualification, or its league phases.
    #[must_use]
    pub fn european_knockouts(&self) -> Option<&EuropeanKnockouts> {
        self.european_knockouts.as_ref()
    }

    /// `country`'s places in each European knockout cup (upstream `WorldEurope_Places`: the
    /// first entry of the country's), none for a country of no entry or a world without them.
    #[must_use]
    pub fn knockout_places(&self, country: TeamFileNumber) -> Option<&[u8; KNOCKOUT_CUPS]> {
        self.european_knockouts
            .as_ref()?
            .places
            .iter()
            .find(|entry| entry.country == country)
            .map(|entry| &entry.places)
    }

    /// The competition ids of its European cups played as knockouts (`rules/season.json`'s
    /// European cups', upstream `kWorld8485EuropeKO`'s records'), none for a world without
    /// knockouts, or whose season end names not three European cups of its competitions.
    #[must_use]
    pub fn knockout_comp_ids(&self) -> Option<[u8; KNOCKOUT_CUPS]> {
        self.european_knockouts.as_ref()?;
        let cups = &self.season_end.european.as_ref()?.cups;
        let [first, second, third] = cups.as_slice() else {
            return None;
        };
        let comp_id = |id| {
            self.competition(id)
                .map(|competition| self.header(competition).comp_id.byte())
        };
        Some([comp_id(first)?, comp_id(second)?, comp_id(third)?])
    }

    /// Its national competitions' cycles (`rules/national_competitions.json`; upstream
    /// `World_Nationals`, a classic world's), none for a world without them: the game's.
    #[must_use]
    pub fn national_competitions(&self) -> Option<&NationalCompetitions> {
        self.national_competitions.as_ref()
    }

    /// The clubs `country`'s cups draw from (`rules/cup_clubs.json`; upstream `World_CupClubs`,
    /// a classic world's: the first of the country's), none.
    #[must_use]
    pub fn cup_clubs(&self, country: TeamFileNumber) -> Option<&GroupLeague> {
        self.cup_clubs
            .iter()
            .find(|clubs| clubs.country == country.0)
    }

    /// Its national teams (`competitions/national_teams.json`), none for a world without its
    /// own.
    #[must_use]
    pub fn national_teams(&self) -> Option<&NationalTeams> {
        self.national_teams.as_ref()
    }

    /// Its long benches by contest, division and country (`rules/benches.json`; upstream
    /// src/world_benches.c, World 2026-27's), none for a world without them: the game's
    /// benches.
    #[must_use]
    pub fn benches(&self) -> Option<&Benches> {
        self.benches.as_ref()
    }

    /// Its cups the game simulates but for the career club's ties (`rules/simulated_cups.json`;
    /// upstream src/world_cupd.c and src/ic2026.c, World 2026-27's), none for a world without
    /// them.
    #[must_use]
    pub fn simulated_cups(&self) -> Option<&SimulatedCups> {
        self.simulated_cups.as_ref()
    }

    /// Its Super Cups, the career club's ties played (`rules/super_cups.json`; upstream
    /// src/world_supercup.c, World 2026-27's), none for a world without them.
    #[must_use]
    pub fn super_cups(&self) -> Option<&SuperCups> {
        self.super_cups.as_ref()
    }

    /// Its other confederations' club cups (`rules/continental_cups.json`; upstream
    /// src/world_conti.c and src/conti_season.c, World 2026-27's), none for a world without
    /// them.
    #[must_use]
    pub fn continental_cups(&self) -> Option<&ContinentalCups> {
        self.continental_cups.as_ref()
    }

    /// The records its career club's main rounds' contests are written over: a group stage's
    /// tournament, a knockout round's cup (`rules/continental_cups.json`; upstream
    /// src/conti_season.c `make_main`), none for a world of no continental cups.
    #[must_use]
    pub fn continental_templates(&self) -> Option<ContinentalTemplates> {
        self.continental_templates
    }

    /// A country's state championships, its states' contests, simulations and pools
    /// (`rules/state_championships.json`; upstream src/world_baked.c `World_States`, World
    /// 2026-27's Brazil's), none for a country of none.
    #[must_use]
    pub fn state_championships(&self, country: u8) -> Option<&StateCountry> {
        self.state_championships
            .as_ref()?
            .countries
            .iter()
            .find(|states| states.country == country)
    }

    /// Its state contests' record: their competition id and the tournament whose record each
    /// one's is written over (`rules/state_championships.json`; upstream src/states.c
    /// `make_contest`), none for a world of no state championships.
    #[must_use]
    pub fn state_contests(&self) -> Option<StateContests> {
        self.state_contests
    }

    /// The play-off whose record's header its slots' cups' records (its level cup's, its first
    /// season's cup's, its Super Cups') are written over: their cup type and substitutes
    /// (`rules/simulated_cups.json` `slot_header`; upstream's `make_record`s' `_div1Playoffs`),
    /// none for a world of none.
    #[must_use]
    pub fn slot_header(&self) -> Option<PlayoffRef> {
        self.slot_header
    }

    /// Its B teams and their countries' call-up rules (`competitions/bteams.json`; upstream
    /// src/bteam.c `load`, every world but 96/97), none for a world without them.
    #[must_use]
    pub fn b_teams(&self) -> Option<&BTeams> {
        self.b_teams.as_ref()
    }

    /// Its European cups' first season's clubs' files (`rules/europe.json`), in their loading
    /// order; none for a world without them (`career::opening` reads them).
    #[must_use]
    pub fn first_season_files(&self) -> Option<&[FirstSeasonFile]> {
        self.first_season_files.as_deref()
    }

    /// The records of the first season's clubs' file `file` (`teams/<file>`, its records as
    /// they are), none when the package does not hold it (the committed one: your copy of the
    /// game's, which the assembled one holds).
    #[must_use]
    pub fn first_season_clubs(&self, file: &str) -> Option<&[[u8; openswos_sim::RECORD_LEN]]> {
        self.first_season_clubs.get(file).map(Vec::as_slice)
    }

    /// The off-file pool serving `country`'s team file, none for none (`rules/team_pools.json`;
    /// upstream `pool_for`: the first of the country's).
    #[must_use]
    pub fn team_pool(&self, country: TeamFileNumber) -> Option<&TeamPool> {
        self.team_pools
            .iter()
            .find(|pool| pool.country == country.0)
    }

    /// The Copa Libertadores' career contest and its qualification (`rules/season.json`), none
    /// when the world plays none (or it is no career contest).
    #[must_use]
    pub fn copa(&self) -> Option<(usize, &CopaQualifying)> {
        let copa = self.season_end.copa.as_ref()?;
        Some((self.career_contest(&copa.competition)?, copa))
    }

    /// The career contest of the competition of id `id` (its copy the career plays), none when
    /// it is no career contest's.
    #[must_use]
    pub fn career_contest(&self, id: &SymbolId) -> Option<usize> {
        let competition = self.competition(id)?;
        self.career
            .iter()
            .position(|contest| contest.competition == Some(competition))
    }

    /// Whether league `league`'s divisions play their promotion play-offs at the season's end
    /// (`rules/competition_classes.json`).
    #[must_use]
    pub fn promotion_play_offs(&self, league: LeagueRef) -> bool {
        self.season_classes.promotion_play_offs.contains(&league)
    }

    /// The record cup `cup` is advanced from (`rules/competition_classes.json`): another
    /// cup's, else its own.
    #[must_use]
    pub fn advanced_from(&self, cup: CupRef) -> CupRef {
        self.season_classes
            .advanced_from
            .get(&cup)
            .copied()
            .unwrap_or(cup)
    }

    /// Whether `competition`, played from `source`, is a contest of the continental
    /// suspensions' track (`rules/competition_classes.json`).
    #[must_use]
    pub(crate) fn is_continental(&self, competition: CompetitionRef, source: Source) -> bool {
        self.classes.continental.contains(&(competition, source))
    }

    /// How it numbers its clubs (`rules/team_files.json`).
    #[must_use]
    pub fn team_numbering(&self) -> &TeamNumbering {
        &self.team_numbering
    }

    /// How its seasons end (`rules/season.json`).
    #[must_use]
    pub fn season_end(&self) -> &SeasonEnd {
        &self.season_end
    }

    /// Its round robins (`rules/fixtures.json`): each size's, and the competitions' own.
    #[must_use]
    pub fn schedules(&self) -> &Schedules {
        &self.schedules
    }

    /// Whether its tournaments' groups may hold an odd number of clubs (`rules/fixtures.json`;
    /// upstream diy_competition.c `InitDIYLeagueFromRecord` refuses them in the original).
    #[must_use]
    pub fn odd_tournament_groups(&self) -> bool {
        self.odd_tournament_groups
    }

    /// Whether it plays `competition`: its career index, a country table or a qualifying
    /// group names it, or a league it plays leads to it (a play-off, a block's leagues and
    /// play-offs). A record nothing names is never drawn: a package may keep records only to
    /// copy them.
    #[must_use]
    pub fn is_played(&self, competition: CompetitionRef) -> bool {
        self.played.contains(&competition)
    }
}

/// The competitions the parts of a world play.
struct Parts<'a> {
    /// Its career index.
    career: &'a [CareerContest],
    /// The competitions of its career contests that no rule qualifies clubs for
    /// ([`unqualified`]).
    unqualified: &'a [CompetitionRef],
    /// Its country tables.
    tables: &'a [CountryTable],
    /// Its qualifying groups.
    groups: &'a [QualifyingGroup],
    /// Its leagues.
    leagues: &'a [League],
    /// Its league blocks.
    blocks: &'a [LeagueBlock],
}

/// The competitions `parts` play: those the career, the tables and the groups name, then
/// what the leagues among them lead to, until nothing more is reached.
fn played(parts: &Parts<'_>) -> BTreeSet<CompetitionRef> {
    let mut played = named(parts.career, parts.tables, parts.groups);
    played.retain(|competition| !parts.unqualified.contains(competition));
    let mut blocks = BTreeSet::new();
    loop {
        let mut reached = Vec::new();
        for competition in &played {
            let CompetitionRef::League(league) = competition else {
                continue;
            };
            let links = parts.leagues[league.0].playoff_links.iter().flatten();
            for link in links.flatten() {
                match link {
                    LeagueLink::Playoff(playoff) => reached.push(CompetitionRef::Playoff(*playoff)),
                    LeagueLink::Block(block) => {
                        blocks.insert(*block);
                    }
                }
            }
        }
        let mut next_blocks = Vec::new();
        for block in &blocks {
            let block = &parts.blocks[block.0];
            reached.extend(
                block
                    .leagues
                    .iter()
                    .filter_map(|entry| entry.league)
                    .map(CompetitionRef::League),
            );
            reached.extend(block.playoffs.map(CompetitionRef::Playoff));
            next_blocks.extend(block.next);
        }
        let before = (played.len(), blocks.len());
        played.extend(reached);
        blocks.extend(next_blocks);
        if (played.len(), blocks.len()) == before {
            return played;
        }
    }
}

/// The competitions of the contests appended to the career index (`appended`, from
/// `rules/competition_classes.json`) that the season's rules (`end`) qualify no clubs for: the
/// world never plays them. Faithful to the original: upstream appends the Copa Libertadores to
/// every world's career index, and plays it only when the world qualifies clubs for it
/// (`Career_CopaWorkingCopy`, src/career_copa.c, has no copy when a world's own cups replace it
/// or South America is not in the world).
fn unqualified(appended: &[SymbolId], end: Option<&SeasonEnd>, ids: &Ids) -> Vec<CompetitionRef> {
    let qualified = end
        .and_then(|end| end.copa.as_ref())
        .map(|copa| &copa.competition);
    appended
        .iter()
        .filter(|id| Some(*id) != qualified)
        .filter_map(|id| competition_ref(ids, id))
        .collect()
}

/// The competitions `career`, `tables` and `groups` name.
fn named(
    career: &[CareerContest],
    tables: &[CountryTable],
    groups: &[QualifyingGroup],
) -> BTreeSet<CompetitionRef> {
    let careers = career.iter().filter_map(|contest| contest.competition);
    let own = tables.iter().flat_map(|table| match &table.content {
        TableContent::Own { leagues, cups, .. } => leagues
            .iter()
            .map(|&league| CompetitionRef::League(league))
            .chain(cups.iter().map(|&cup| CompetitionRef::Cup(cup)))
            .collect(),
        TableContent::Region(_) => Vec::new(),
    });
    let grouped = groups.iter().flat_map(|group| {
        group.entries.iter().filter_map(|entry| match entry {
            GroupEntry::Competition(competition) => Some(*competition),
            GroupEntry::Marker(_) => None,
        })
    });
    careers.chain(own).chain(grouped).collect()
}

/// The world, or `None` with the problems reported.
fn build(package: &WorldPackage, fixes: BugFixes, problems: &mut Problems) -> Option<World> {
    let files = files::pick(package, problems);
    let rules = rules::pick(&package.rules, problems);
    let (files, rules) = (files?, rules?);
    let countries = Countries::build(files.countries, problems);
    let ids = Ids::build(&files, problems);
    let texts = Texts::build(rules.strings, problems);
    let mut resolver = Resolver {
        ids: &ids,
        countries: &countries,
        texts: &texts,
        problems,
    };
    let leagues = competitions::leagues(&files, &mut resolver).map(|leagues| {
        let corrections = package.rules.corrections.as_ref();
        let corrected = corrections::corrected(&leagues, corrections, &mut resolver);
        if fixes.contains(BugFixes::LEAGUES) {
            corrected
        } else {
            leagues
        }
    });
    let cups = competitions::cups(&files, &mut resolver);
    let tournaments = competitions::tournaments(&files, &mut resolver);
    let playoffs = competitions::playoffs(&files, &mut resolver);
    let qualifying_groups = tables::qualifying_groups(&files, &mut resolver);
    let league_blocks = tables::league_blocks(&files, &mut resolver);
    let career = tables::career(&files, &mut resolver)
        .and_then(|career| classes::appended(career, rules.competition_classes, &mut resolver));
    let country_tables = tables::country_tables(&files, &mut resolver);
    let seed_buckets = tables::seed_buckets(&files, &mut resolver);
    let details = rules::country_details(rules.country_details, &countries, problems);
    let team_numbering = rules::team_numbering(rules.team_files, &countries, problems);
    let season_end = rules::season_end(rules.season, &countries, problems);
    // Every builder has run, its problems reported: what is missing now ends the world.
    let (career, country_tables, qualifying_groups) =
        (career?, country_tables?, qualifying_groups?);
    let classes = classes::classes(rules.competition_classes, &ids, &career, problems);
    if let Some(end) = &season_end {
        rules::season_contests(end, (&ids, &career, &countries), problems);
    }
    let season_classes = classes::season_classes(
        rules.competition_classes,
        &mut Resolver {
            ids: &ids,
            countries: &countries,
            texts: &texts,
            problems,
        },
    );
    let own_draws = draws::own_draws(rules.draws, &ids, problems);
    let splits = splits::splits(rules.league_splits, problems);
    let team_numbering = team_numbering?;
    let play_off_rules = playoffs::playoffs(rules.league_playoffs, &team_numbering, problems);
    let league_groups = groups::league_groups(rules.league_groups, problems);
    let finance = rules::finance(package.rules.finance.as_ref(), problems);
    let simulated_cups =
        simulated_cups::simulated_cups(package.rules.simulated_cups.as_ref(), problems);
    let super_cups = super_cups::super_cups(package.rules.super_cups.as_ref(), problems);
    let continental_cups =
        continental_cups::continental_cups(package.rules.continental_cups.as_ref(), problems);
    let continental_templates = continental_cups::templates(
        package.rules.continental_cups.as_ref(),
        &mut Resolver {
            ids: &ids,
            countries: &countries,
            texts: &texts,
            problems,
        },
    );
    let playoff_groups_template = playoffs::groups_template(
        package.rules.league_playoffs.as_ref(),
        &mut Resolver {
            ids: &ids,
            countries: &countries,
            texts: &texts,
            problems,
        },
    );
    let state_championships = state_championships::state_championships(
        package.rules.state_championships.as_ref(),
        &mut Resolver {
            ids: &ids,
            countries: &countries,
            texts: &texts,
            problems,
        },
    );
    let slot_header = simulated_cups::slot_header(
        (
            package.rules.simulated_cups.as_ref(),
            package.rules.super_cups.is_some(),
        ),
        playoffs.as_deref(),
        &mut Resolver {
            ids: &ids,
            countries: &countries,
            texts: &texts,
            problems,
        },
    );
    let team_pools = groups::team_pools(rules.team_pools, &package.teams, problems);
    let league_phases = phases::league_phases(rules.league_phases, problems);
    let qualifying_ties = phases::qualifying_ties(rules.league_phases, problems);
    let national_cups = cups
        .as_deref()
        .map(|cups| national_cups::national_cups(rules.national_cups, (&ids, cups), problems));
    let uefa_seeds =
        uefa_seeds::uefa_seeds(rules.uefa_seeds, (&countries, &team_numbering), problems);
    let associations = CoefWorld {
        seeds: uefa_seeds.as_ref().and_then(Option::as_ref),
        phases: league_phases.as_ref().is_some_and(PhaseContests::plays_any),
        numbering: &team_numbering,
    }
    .associations();
    let european_knockouts = knockouts::european_knockouts(
        package.rules.european_knockouts.as_ref(),
        &countries,
        problems,
    );
    let (leagues, league_blocks) = (leagues?, league_blocks?);
    let (cups, tournaments) = (cups?, tournaments?);
    let own_draws = own_draws?
        .into_iter()
        .map(|(tournament, draw): (TournamentRef, _)| {
            let record = &tournaments[tournament.0].record;
            (record.comp.comp_id.byte(), draw)
        })
        .collect();
    let unqualified = unqualified(
        &rules.competition_classes.appended_contests,
        season_end.as_ref(),
        &ids,
    );
    let played = played(&Parts {
        career: &career,
        unqualified: &unqualified,
        tables: &country_tables,
        groups: &qualifying_groups,
        leagues: &leagues,
        blocks: &league_blocks,
    });
    let schedules = schedules::schedules(
        rules.fixtures,
        &schedules::Records {
            leagues: &leagues,
            cups: &cups,
            tournaments: &tournaments,
        },
        &mut Resolver {
            ids: &ids,
            countries: &countries,
            texts: &texts,
            problems,
        },
    );
    Some(World {
        tag: package.identity.tag.clone(),
        name: package.identity.name.clone(),
        leagues,
        cups,
        tournaments,
        playoffs: playoffs?,
        qualifying_groups,
        league_blocks,
        career,
        country_tables,
        seed_buckets: seed_buckets?,
        first_year: rules.calendar.first_year,
        details: details?,
        team_numbering,
        season_end: season_end?,
        schedules: schedules?,
        odd_tournament_groups: rules.fixtures.odd_tournament_groups,
        texts,
        classes: classes?,
        season_classes: season_classes?,
        own_draws: OwnDraws::new(own_draws),
        region_weights: rules.draws.region_weights,
        splits: splits?,
        play_off_rules: play_off_rules?,
        playoff_contests: rules.league_playoffs.and_then(|file| file.contests.clone()),
        playoff_groups_template: playoff_groups_template?,
        league_groups: league_groups?,
        team_pools: team_pools?,
        todays_names: package
            .rules
            .team_files
            .as_ref()
            .and_then(|files| files.todays_names.clone()),
        match_rules: package.rules.match_rules,
        finance: finance?,
        benches: package.rules.benches.clone(),
        simulated_cups: simulated_cups?,
        super_cups: super_cups?,
        continental_cups: continental_cups?,
        continental_templates: continental_templates?,
        state_championships: state_championships
            .clone()?
            .map(|(championships, _)| championships),
        state_contests: state_championships?.map(|(_, contests)| contests),
        slot_header: slot_header?,
        league_phases: league_phases?.with_associations(associations),
        qualifying_ties: qualifying_ties?,
        national_cups: national_cups??,
        uefa_seeds: uefa_seeds?,
        national_seasons: package.rules.national_seasons.clone(),
        european_knockouts: european_knockouts?,
        national_competitions: package.rules.national_competitions.clone(),
        cup_clubs: package
            .rules
            .cup_clubs
            .as_ref()
            .map(|file| file.countries.clone())
            .unwrap_or_default(),
        bid_rule: package.rules.transfer_market.map(|market| market.bids),
        national_teams: package
            .national_teams
            .as_ref()
            .map(|document| document.teams.clone()),
        b_teams: package
            .bteams
            .as_ref()
            .map(|document| document.content.clone()),
        first_season_files: package
            .rules
            .europe
            .as_ref()
            .map(|europe| europe.first_season.clone()),
        first_season_clubs: package
            .first_season
            .iter()
            .filter_map(|(file, clubs)| {
                let bytes = TmdFileFormat::export(clubs).ok()?;
                let (records, _) = bytes.as_chunks::<{ openswos_sim::RECORD_LEN }>();
                Some((file.clone(), records.to_vec()))
            })
            .collect(),
        played,
        countries,
        ids,
    })
}

#[cfg(test)]
mod tests {
    use openswos_common::{TeamFileNumber, TeamId, TeamOrdinal};
    use openswos_competitions_json_resource::{Marker, SymbolId};
    use openswos_world_package_resource::WorldPackage;
    use openswos_world_rules_resource as rules_file;
    use openswos_world_rules_resource::{Pattern, StageDraw};

    use super::*;
    use crate::fixture::{ALBANIA, ENGLAND, package, package_with};
    use openswos_competition::league_phase::Format;
    use openswos_competition::national_cups::CupSlot;
    use openswos_competition::schedule::{Pair, Schedule};
    use openswos_competition::tournament::Ranking;
    use openswos_competition::uefa_coef::{SeedAssociation, SeedClub};

    fn id(text: &str) -> SymbolId {
        SymbolId(text.to_owned())
    }

    fn team(file: TeamFileNumber, ordinal: u8) -> TeamId {
        TeamId {
            file,
            ordinal: TeamOrdinal(ordinal),
        }
    }

    /// The problems `package` has, a line each.
    fn problems(package: &WorldPackage) -> Vec<String> {
        match World::from_package(package) {
            Ok(_) => Vec::new(),
            Err(invalid) => invalid.0.iter().map(ToString::to_string).collect(),
        }
    }

    #[test]
    fn the_small_world_builds() {
        let world = World::from_package(&package()).expect("a valid world");
        assert_eq!(world.tag().0, "9697");
        assert_eq!(world.name(), "World 1996-97");
        assert_eq!(world.countries().iter().count(), 3);
        assert_eq!(world.countries().listed().count(), 4);
        assert_eq!(
            (
                world.leagues().len(),
                world.cups().len(),
                world.tournaments().len(),
                world.playoffs().len()
            ),
            (2, 3, 1, 1)
        );
        assert_eq!(world.seed_buckets().len(), 1);
    }

    #[test]
    fn a_world_s_benches_are_its_package_s() {
        let mut package = package();
        assert_eq!(
            World::from_package(&package)
                .expect("a valid world")
                .benches(),
            None
        );
        let benches = rules_file::Benches {
            divisions: vec![rules_file::DivisionBench {
                country: 43,
                division: None,
                named: 12,
                extra_time_sub: false,
            }],
            titles: Vec::new(),
        };
        package.rules.benches = Some(benches.clone());
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(world.benches(), Some(&benches));
    }

    #[test]
    fn a_world_s_bid_rule_is_its_package_s() {
        let mut package = package();
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(world.bid_rule(), None, "the original's");
        let bids = BidRule {
            best: 12,
            margin: 2,
        };
        package.rules.transfer_market = Some(rules_file::TransferMarket { bids });
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(world.bid_rule(), Some(bids));
    }

    #[test]
    fn a_classic_world_s_knockouts_nationals_and_cup_clubs_are_its_package_s() {
        let mut package = package();
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(world.european_knockouts(), None);
        assert_eq!(world.knockout_places(ENGLAND), None);
        assert_eq!(world.national_competitions(), None);
        assert_eq!(world.cup_clubs(ENGLAND), None);
        let places = |country, places| rules_file::KnockoutPlaces { country, places };
        let knockouts = rules_file::EuropeanKnockouts {
            places: vec![places(ENGLAND, [1, 1, 4]), places(ENGLAND, [0, 0, 0])],
        };
        let nationals = rules_file::NationalCompetitions {
            holder: 0x5000,
            points_for_win: 2,
            world_cup_teams: 24,
            cycles: Vec::new(),
        };
        let clubs = rules_file::GroupLeague {
            country: ENGLAND.0,
            levels: Vec::new(),
            clubs: Vec::new(),
        };
        package.rules.european_knockouts = Some(knockouts.clone());
        package.rules.national_competitions = Some(nationals.clone());
        package.rules.cup_clubs = Some(rules_file::CupClubs {
            countries: vec![clubs.clone()],
        });
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(world.european_knockouts(), Some(&knockouts));
        assert_eq!(
            world.knockout_places(ENGLAND),
            Some(&[1, 1, 4]),
            "the first"
        );
        assert_eq!(world.knockout_places(ALBANIA), None);
        assert_eq!(world.national_competitions(), Some(&nationals));
        assert_eq!(world.cup_clubs(ENGLAND), Some(&clubs));
        assert_eq!(world.cup_clubs(ALBANIA), None);
        assert_eq!(
            world.knockout_comp_ids(),
            None,
            "no European cups end the season"
        );
        let european = rules_file::season::EuropeanEnd {
            cups: vec![id("_euroCup"), id("_friendly"), id("_euroCup")],
            seeds: vec![Vec::new(); KNOCKOUT_CUPS],
        };
        package
            .rules
            .season
            .as_mut()
            .expect("a season")
            .end
            .european = Some(european);
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(world.knockout_comp_ids(), Some([0, 5, 0]));

        package.rules.european_knockouts = Some(rules_file::EuropeanKnockouts {
            places: vec![
                places(ENGLAND, [1, 1, 4]),
                places(TeamFileNumber(5), [1, 0, 0]),
            ],
        });
        assert_eq!(
            problems(&package),
            [
                "rules/european_knockouts.json: places[1].country: country 5 is not a country of \
              the world"
            ]
        );
    }

    #[test]
    fn a_world_s_simulated_cups_are_its_package_s_when_valid() {
        let mut package = package();
        assert_eq!(
            World::from_package(&package)
                .expect("a valid world")
                .simulated_cups(),
            None
        );
        let cups = rules_file::SimulatedCups {
            level_cup: None,
            first_season_cup: None,
            slot_header: None,
        };
        package.rules.simulated_cups = Some(cups.clone());
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(world.simulated_cups(), Some(&cups));
        assert_eq!(world.slot_header(), None, "no slot's cup: no header");
        package.rules.simulated_cups = Some(rules_file::SimulatedCups {
            level_cup: Some(rules_file::LevelCup {
                country: 20,
                tie_comp_id: 201,
                round_of_64_comp_id: 202,
                names: [String::new(), String::new()],
                rounds: Vec::new(),
                ties: Vec::new(),
                first_division: 5,
                groups: 9,
                base: Vec::new(),
                strength: Vec::new(),
                pool_strength: Vec::new(),
            }),
            first_season_cup: None,
            slot_header: Some(SymbolId("_div1Playoffs".to_owned())),
        });
        let invalid = World::from_package(&package).expect_err("no rounds");
        assert_eq!(
            invalid.0[0].problem,
            crate::validation::Problem::LevelCupRounds(0)
        );
    }

    #[test]
    fn a_world_s_state_contests_name_the_tournament_their_records_are_written_over() {
        let mut package = package();
        assert_eq!(
            World::from_package(&package)
                .expect("a valid world")
                .state_contests(),
            None
        );
        let named = |id: &str| rules_file::StateChampionships {
            comp_id: 247,
            template: SymbolId(id.to_owned()),
            countries: Vec::new(),
        };
        package.rules.state_championships = Some(named("_euroCup"));
        let world = World::from_package(&package).expect("a valid world");
        let Some(CompetitionRef::Tournament(template)) =
            world.competition(&SymbolId("_euroCup".to_owned()))
        else {
            panic!("a tournament");
        };
        assert_eq!(
            world.state_contests(),
            Some(StateContests {
                comp_id: 247,
                template
            })
        );
        package.rules.state_championships = Some(named("_englishLeague"));
        let invalid = World::from_package(&package).expect_err("a league");
        assert!(matches!(
            invalid.0[0].problem,
            crate::validation::Problem::WrongKind { .. }
        ));
    }

    #[test]
    fn a_world_s_slots_cups_name_the_play_off_their_records_are_written_over() {
        let mut package = package();
        package.rules.super_cups = Some(rules_file::SuperCups {
            comp_id: 249,
            cups: Vec::new(),
        });
        let invalid = World::from_package(&package).expect_err("no header");
        assert_eq!(
            invalid.0[0].problem,
            crate::validation::Problem::NoSlotHeader
        );
        let named = |id: &str| rules_file::SimulatedCups {
            level_cup: None,
            first_season_cup: None,
            slot_header: Some(SymbolId(id.to_owned())),
        };
        package.rules.simulated_cups = Some(named("_div1Playoffs"));
        let world = World::from_package(&package).expect("a valid world");
        let Some(CompetitionRef::Playoff(playoff)) =
            world.competition(&SymbolId("_div1Playoffs".to_owned()))
        else {
            panic!("a play-off");
        };
        assert_eq!(world.slot_header(), Some(playoff));
        package.rules.simulated_cups = Some(named("_englishLeague"));
        let invalid = World::from_package(&package).expect_err("a league");
        assert!(matches!(
            invalid.0[0].problem,
            crate::validation::Problem::WrongKind { .. }
        ));
    }

    #[test]
    fn a_world_s_continental_cups_are_its_package_s_when_valid() {
        let mut package = package();
        assert_eq!(
            World::from_package(&package)
                .expect("a valid world")
                .continental_cups(),
            None
        );
        let cups = rules_file::ContinentalCups {
            tie_comp_id: 242,
            main_comp_id: 243,
            groups_template: SymbolId("_euroCup".to_owned()),
            knockout_template: SymbolId("_cupWinnersCup".to_owned()),
            associations: Vec::new(),
            cups: Vec::new(),
            access: Vec::new(),
            holders: Vec::new(),
            ranking: Vec::new(),
            guests: Vec::new(),
            world_files: Vec::new(),
            forced: None,
        };
        package.rules.continental_cups = Some(cups.clone());
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(world.continental_cups(), Some(&cups));
        let (Some(CompetitionRef::Tournament(groups)), Some(CompetitionRef::Cup(knockout))) = (
            world.competition(&SymbolId("_euroCup".to_owned())),
            world.competition(&SymbolId("_cupWinnersCup".to_owned())),
        ) else {
            panic!("a tournament and a cup");
        };
        assert_eq!(
            world.continental_templates(),
            Some(ContinentalTemplates { groups, knockout })
        );
        let mut a_league = cups.clone();
        a_league.knockout_template = SymbolId("_englishLeague".to_owned());
        package.rules.continental_cups = Some(a_league);
        let invalid = World::from_package(&package).expect_err("a league");
        assert!(matches!(
            invalid.0[0].problem,
            crate::validation::Problem::WrongKind { .. }
        ));
        let mut of_no_cup = cups;
        of_no_cup.access.push(rules_file::AccessPlace {
            cup: 0,
            round: 0,
            entrant: rules_file::AccessEntrant::Guest(0),
        });
        package.rules.continental_cups = Some(of_no_cup);
        let invalid = World::from_package(&package).expect_err("an access place of no cup");
        assert_eq!(
            invalid.0[0].problem,
            crate::validation::Problem::ContinentalCups(
                crate::validation::ContinentalLimit::Access(0)
            )
        );
    }

    #[test]
    fn a_world_s_super_cups_are_its_package_s_when_valid() {
        let mut package = package();
        assert_eq!(
            World::from_package(&package)
                .expect("a valid world")
                .super_cups(),
            None
        );
        let cups = rules_file::SuperCups {
            comp_id: 249,
            cups: Vec::new(),
        };
        package.rules.super_cups = Some(cups.clone());
        package.rules.simulated_cups = Some(rules_file::SimulatedCups {
            level_cup: None,
            first_season_cup: None,
            slot_header: Some(SymbolId("_div1Playoffs".to_owned())),
        });
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(world.super_cups(), Some(&cups));
        package.rules.super_cups = Some(rules_file::SuperCups {
            comp_id: 249,
            cups: vec![rules_file::SuperCup {
                league: rules_file::SuperCupLeague::Uefa,
                seed: 0,
                from_second_season: true,
                early: true,
                week: 58,
                final_week: 58,
                extra_time: false,
                entrants: Vec::new(),
                titles: [0, 0],
                names: [String::new(), String::new()],
                record: String::new(),
            }],
        });
        let invalid = World::from_package(&package).expect_err("no entrants");
        assert_eq!(
            invalid.0[0].problem,
            crate::validation::Problem::SuperCupEntrants(0)
        );
    }

    #[test]
    fn a_world_s_b_teams_are_its_package_s() {
        let mut package = package();
        assert_eq!(
            World::from_package(&package)
                .expect("a valid world")
                .b_teams(),
            None
        );
        let text =
            br#"{"rules": [{"u23": 21}], "teams": [{"b": 2561, "parent": 2562, "rules": 0}]}"#;
        let document =
            openswos_world_package_resource::BTeamsDocument::read(text).expect("B teams");
        package.bteams = Some(document.clone());
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(world.b_teams(), Some(&document.content));
    }

    #[test]
    fn a_world_s_money_s_switches_are_its_defaults_but_the_settings_changed() {
        let none = World::from_package(&package()).expect("a valid world");
        assert_eq!(none.finance(), None);
        assert_eq!(none.finance_settings(&[]), Ok(None));
        let finance = rules_file::Finance {
            tv_base: vec![1],
            prizes: Vec::new(),
            euros_per_unit: 1,
            media_markets: Vec::new(),
            fair_play_limit: 0,
            defaults: FinanceSettings {
                uefa_prizes: true,
                financial_fair_play: false,
            },
        };
        let mut package = package();
        package.rules.finance = Some(finance.clone());
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(world.finance(), Some(&finance));
        assert_eq!(world.finance_settings(&[]), Ok(Some(finance.defaults)));
        let changed = [
            ("uefa_prizes".to_owned(), false),
            ("financial_fair_play".to_owned(), true),
            ("cpu_injuries".to_owned(), false),
        ];
        let flipped = FinanceSettings {
            uefa_prizes: false,
            financial_fair_play: true,
        };
        assert_eq!(world.finance_settings(&changed), Ok(Some(flipped)));
        assert_eq!(
            world.mod_rules(&changed),
            Ok(ModRules::NONE),
            "the money's keys a world's settings too"
        );
        let unknown = [("bench_info".to_owned(), true)];
        assert_eq!(
            world.finance_settings(&unknown),
            Err(NoSetting("bench_info".to_owned()))
        );
        // A money without a level's TV money or with euros divided by 0: not valid.
        package.rules.finance = Some(rules_file::Finance {
            tv_base: Vec::new(),
            euros_per_unit: 0,
            ..finance
        });
        let invalid = World::from_package(&package).expect_err("not valid");
        assert_eq!(invalid.0.len(), 2, "{invalid}");
    }

    #[test]
    fn a_world_s_mod_rules_are_its_defaults_but_the_settings_changed() {
        /// The career's era's caps and dead-ball ticks.
        const CAREER: u8 = 3;
        /// The other games' era's.
        const OTHER: u8 = 2;
        let all = ModRules {
            stoppage: true,
            cpu_cards: true,
            cpu_injuries: true,
            keeper_injuries: true,
        };
        let none = World::from_package(&package()).expect("a valid world");
        assert_eq!(none.match_rules(), None);
        assert_eq!(none.mod_rules(&[]), Ok(ModRules::NONE));
        assert_eq!(none.stoppage(&all, GameType::Career, false), None);
        let era = |cap| rules_file::StoppageEra {
            caps: [cap; 3],
            base: 1,
            dead_ball_ticks: cap,
        };
        let match_rules = rules_file::MatchRules {
            career_stoppage: era(CAREER),
            stoppage: era(OTHER),
            defaults: RuleSettings {
                stoppage_time: true,
                cpu_red_cards: true,
                cpu_injuries: true,
                goalkeeper_injuries: true,
            },
        };
        let mut package = package();
        package.rules.match_rules = Some(match_rules);
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(world.match_rules(), Some(&match_rules));
        assert_eq!(world.mod_rules(&[]), Ok(all));
        let changed = world.mod_rules(&[
            ("cpu_injuries".to_owned(), false),
            ("stoppage_time".to_owned(), false),
            ("stoppage_time".to_owned(), true),
        ]);
        let no_injuries = ModRules {
            cpu_injuries: false,
            ..all
        };
        assert_eq!(changed, Ok(no_injuries), "the last of a key's");
        let unknown = [("bench_info".to_owned(), true)];
        let error = Err(NoSetting("bench_info".to_owned()));
        assert_eq!(world.mod_rules(&unknown), error);
        assert_eq!(none.mod_rules(&unknown), error, "a world without them");
        let core_era = |cap| StoppageEra {
            caps: [cap; 3],
            base: 1,
            dead_ball_ticks: cap,
        };
        assert_eq!(
            world.stoppage(&all, GameType::Career, false),
            Some(core_era(CAREER))
        );
        for game in [
            GameType::NoCompetition,
            GameType::Competition,
            GameType::Season,
        ] {
            assert_eq!(world.stoppage(&all, game, false), Some(core_era(OTHER)));
        }
        assert_eq!(
            world.stoppage(&all, GameType::Career, true),
            None,
            "training"
        );
        let without = ModRules {
            stoppage: false,
            ..all
        };
        assert_eq!(world.stoppage(&without, GameType::Career, false), None);
    }

    #[test]
    fn a_club_past_its_country_s_league_s_divisions_plays_outside_it() {
        let world = World::from_package(&package()).expect("a valid world");
        let england = crate::fixture::ENGLAND;
        let table = world
            .country_tables()
            .iter()
            .find(|table| table.number == england)
            .expect("England's table");
        let TableContent::Own { leagues, .. } = &table.content else {
            panic!("a country's table");
        };
        let divisions = world.league(leagues[0]).record.divisions.len();
        let last = u8::try_from(divisions).expect("few") - 1;
        assert!(!world.outside_league(england, last), "its last division");
        assert!(world.outside_league(england, last + 1), "past it");
        let none = TeamFileNumber(u8::MAX);
        assert!(
            world.outside_league(none, NO_LEAGUE_DIVISION),
            "no table: division 4"
        );
        assert!(!world.outside_league(none, 0));
    }

    #[test]
    fn the_rules_are_the_worlds() {
        let world = World::from_package(&package()).expect("a valid world");
        assert_eq!(world.first_year(), crate::fixture::FIRST_YEAR);
        assert_eq!(world.continent(ENGLAND), Some(Continent::Europe));
        assert_eq!(world.continent(TeamFileNumber(9)), None);
        assert_eq!(
            world.team_numbering().global_number(team(ENGLAND, 3)),
            83,
            "England's base is 80"
        );
        assert_eq!(world.season_end().countries, [ENGLAND, ALBANIA]);
        assert!(!world.odd_tournament_groups());
        let schedules = world.schedules();
        let first = |schedule: Option<&Schedule>| schedule.and_then(|s| s.pairs().first().copied());
        let pair = |home, away| Some(Pair { home, away });
        assert_eq!(first(schedules.of_size(2)), pair(1, 0));
        let friendly = world.competition(&id("_friendly")).expect("the friendly");
        let league = world.competition(&id("_albanianLeague")).expect("a league");
        assert_eq!(first(schedules.of(friendly, 2)), pair(0, 1), "its own");
        assert_eq!(first(schedules.of(league, 2)), pair(1, 0), "its size's");
    }

    #[test]
    fn a_competition_is_played_when_the_career_a_table_or_a_group_names_it() {
        let world = World::from_package(&package()).expect("a valid world");
        let played = |id: &str| {
            let competition = world.competition(&self::id(id)).expect("a competition");
            world.is_played(competition)
        };
        // The career's `_euroCup` and `_friendly`, Albania's `_albanianCup`, Europe's group's
        // `_cupWinnersCup`, the leagues of the tables.
        for id in [
            "_euroCup",
            "_friendly",
            "_albanianCup",
            "_cupWinnersCup",
            "_englishLeague",
        ] {
            assert!(played(id), "{id}");
        }
        assert!(
            played("_div1Playoffs"),
            "England's league leads to its play-off"
        );
        let world = World::from_package(&package_with(&[(
            "qualifying.json",
            r#""_euroCup", "_cupWinnersCup", -1"#,
            r#""_euroCup", -1"#,
        )]))
        .expect("a valid world");
        let cup = world
            .competition(&id("_cupWinnersCup"))
            .expect("still a record");
        assert!(!world.is_played(cup));
    }

    #[test]
    fn an_appended_contest_is_played_only_when_the_rules_qualify_clubs_for_it() {
        let appended = |copa: Option<CopaQualifying>| {
            let mut package = package_with(&[
                ("career.json", r#""count": 3"#, r#""count": 2"#),
                (
                    "career.json",
                    r#"{"competition": "_euroCup", "competition_copy": "_euroCupCopy"},"#,
                    "",
                ),
            ]);
            let rules = &mut package.rules;
            let classes = rules.competition_classes.as_mut().expect("classes");
            classes.appended_contests = vec![id("_euroCup")];
            rules.season.as_mut().expect("a season").end.copa = copa;
            let world = World::from_package(&package).expect("a valid world");
            let cup = world.competition(&id("_euroCup")).expect("a record");
            (world.is_played(cup), world.career_contest(&id("_euroCup")))
        };
        assert_eq!(
            appended(None),
            (false, Some(1)),
            "still in the career index"
        );
        let copa = CopaQualifying {
            competition: id("_euroCup"),
            countries: Vec::new(),
            entrants: 0,
        };
        assert_eq!(appended(Some(copa)), (true, Some(1)));
    }

    #[test]
    fn missing_rules_are_reported_with_the_other_files() {
        let mut package = package();
        package.rules = openswos_world_rules_resource::Rules::default();
        package.competitions.remove("career.json");
        assert_eq!(
            problems(&package),
            [
                "competitions/career.json: the file is missing",
                "rules/calendar.json: the file is missing",
                "rules/country_details.json: the file is missing",
                "rules/team_files.json: the file is missing",
                "rules/season.json: the file is missing",
                "rules/fixtures.json: the file is missing",
                "rules/strings.json: the file is missing",
                "rules/competition_classes.json: the file is missing",
                "rules/draws.json: the file is missing",
            ]
        );
    }

    #[test]
    fn the_records_names_are_resolved_through_the_texts() {
        let world = World::from_package(&package_with(&[(
            "leagues.json",
            r#""reserved1": 0, "name": []},"#,
            r#""reserved1": 0, "name": ["_aDivision1", "D1", "SUPERLIGA Ë"]},"#,
        )]))
        .expect("a valid world");
        let league = world
            .competition(&id("_albanianLeague"))
            .and_then(|competition| match competition {
                CompetitionRef::League(league) => Some(world.league(league)),
                CompetitionRef::Cup(_)
                | CompetitionRef::Tournament(_)
                | CompetitionRef::Playoff(_) => None,
            })
            .expect("a league");
        assert_eq!(
            league.names,
            [
                Some(b"DIVISION 1".to_vec()),
                Some(b"D1".to_vec()),
                Some(b"SUPERLIGA \xCB".to_vec())
            ]
        );
        let playoff = &world.playoffs()[0];
        assert_eq!(playoff.names[1].as_deref(), Some(&b"PLAY-OFFS"[..]));
        assert_eq!(world.texts().league_reset_name(), b"DIY LEAGUE");
        assert_eq!(world.texts().cup_reset_name(), b"DIY CUP");
        assert_eq!(world.texts().cup_name(), b"CUP");
        assert_eq!(world.texts().tournament_reset_name(), b"DIY TOURNAMENT");
        assert_eq!(world.texts().tournament_name(), b"LEAGUE");
        assert_eq!(world.texts().division_name(1), Some(&b"DIVISION 1"[..]));
        assert_eq!(world.adjective(ENGLAND), Some(&b"ENGLISH"[..]));
        assert_eq!(world.adjective(TeamFileNumber(9)), None);
    }

    #[test]
    fn a_name_beyond_a_byte_a_character_is_reported() {
        let package = package_with(&[(
            "cups.json",
            r#""name": [], "team_seed_list": []}]}"#,
            r#""name": [null, "COPA ✓"], "team_seed_list": []}]}"#,
        )]);
        assert_eq!(
            problems(&package),
            [
                "competitions/cups.json: competitions[2] (_friendly).name[1]: '✓' is no character \
              of the game's texts (one byte each, not NUL)"
            ]
        );
    }

    #[test]
    fn a_class_names_records_and_career_copies_apart() {
        let world = World::from_package(&package()).expect("a valid world");
        let friendly = world.competition(&id("_friendly")).expect("the friendly");
        let euro_cup = world
            .competition(&id("_euroCup"))
            .expect("the European Cup");
        assert!(world.is_national_teams(friendly, Source::CareerCopy));
        assert!(!world.is_national_teams(friendly, Source::Record));
        assert!(world.is_continental(euro_cup, Source::Record));
        assert!(world.is_continental(euro_cup, Source::CareerCopy));
        let league = world.competition(&id("_albanianLeague")).expect("a league");
        assert!(!world.is_continental(league, Source::Record));
    }

    #[test]
    fn a_class_names_only_competitions_and_career_copies() {
        let mut package = package();
        let classes = package
            .rules
            .competition_classes
            .as_mut()
            .expect("the classes");
        classes.national_teams = ["_albanianLeagueCopy", "_europeTable", "_euroCupCopy"]
            .map(id)
            .to_vec();
        assert_eq!(
            problems(&package),
            [
                "rules/competition_classes.json: national_teams[0]: no competition or career \
                 copy is called _albanianLeagueCopy",
                "rules/competition_classes.json: national_teams[1]: no competition or career \
                 copy is called _europeTable",
            ]
        );
    }

    #[test]
    fn the_season_ends_classes_name_leagues_and_cups() {
        let mut package = package();
        let classes = package
            .rules
            .competition_classes
            .as_mut()
            .expect("the classes");
        classes.promotion_play_offs = vec![id("_englishLeague")];
        classes.advanced_from = vec![rules_file::AdvancedFrom {
            cup: id("_albanianCup"),
            record: id("_cupWinnersCup"),
        }];
        let world = World::from_package(&package).expect("a valid world");
        let league = |name| match world.competition(&id(name)) {
            Some(CompetitionRef::League(league)) => league,
            other => panic!("{name}: {other:?}"),
        };
        let cup = |name| match world.competition(&id(name)) {
            Some(CompetitionRef::Cup(cup)) => cup,
            other => panic!("{name}: {other:?}"),
        };
        assert!(world.promotion_play_offs(league("_englishLeague")));
        assert!(!world.promotion_play_offs(league("_albanianLeague")));
        assert_eq!(
            world.advanced_from(cup("_albanianCup")),
            cup("_cupWinnersCup")
        );
        assert_eq!(world.advanced_from(cup("_friendly")), cup("_friendly"));
    }

    #[test]
    fn the_season_ends_classes_name_only_leagues_and_cups() {
        let mut package = package();
        let classes = package
            .rules
            .competition_classes
            .as_mut()
            .expect("the classes");
        classes.promotion_play_offs = vec![id("_albanianCup"), id("_nowhere")];
        classes.advanced_from = vec![rules_file::AdvancedFrom {
            cup: id("_englishLeague"),
            record: id("_friendly"),
        }];
        assert_eq!(
            problems(&package),
            [
                "rules/competition_classes.json: promotion_play_offs[0]: _albanianCup is a cup, \
                 not a league",
                "rules/competition_classes.json: promotion_play_offs[1]: no league is called \
                 _nowhere",
                "rules/competition_classes.json: advanced_from[0].cup: _englishLeague is a \
                 league, not a cup",
            ]
        );
    }

    #[test]
    fn the_season_s_update_names_career_contests_and_the_world_s_countries() {
        let mut package = package();
        let season = package.rules.season.as_mut().expect("the season");
        season.end.european = Some(rules_file::EuropeanEnd {
            cups: vec![id("_euroCup"), id("_albanianCup")],
            seeds: vec![vec![rules_file::SeedGroup {
                countries: vec![ENGLAND, TeamFileNumber(99)],
                take: 1,
            }]],
        });
        season.end.world_cup = Some(rules_file::FinalsQualifying {
            file: None,
            finals: id("_friendly"),
            qualifiers: vec![rules_file::FinalsQualifier {
                competition: id("_nowhere"),
                places: 2,
                counted: Some(2),
            }],
        });
        assert_eq!(
            problems(&package),
            [
                "rules/season.json: end.european.cups[1]: _albanianCup is no career contest's \
                 competition",
                "rules/season.json: end.european.seeds[0][0].countries[1]: country 99 is not a \
                 country of the world",
                "rules/season.json: end.world_cup.qualifiers[0].competition: _nowhere is no \
                 career contest's competition",
                "rules/season.json: end.world_cup.qualifiers[0].counted: count 2 is none of the \
                 career's two",
            ]
        );
        let world = World::from_package(&self::package()).expect("a valid world");
        assert_eq!(world.career_contest(&id("_friendly")), Some(1));
        assert_eq!(world.career_contest(&id("_albanianCup")), None);
    }

    /// An own draw of `stages`, ranked by group, for `competitions`.
    fn own_draw(competitions: &[&str], stages: Vec<StageDraw>) -> rules_file::OwnDraw {
        rules_file::OwnDraw {
            competitions: competitions.iter().map(|name| id(name)).collect(),
            ranking: rules_file::Ranking::ByGroup,
            stages,
        }
    }

    #[test]
    fn an_own_draw_is_a_tournament_s_once() {
        let mut package = package();
        let draws = package.rules.draws.as_mut().expect("the draws");
        draws.own_draws = vec![own_draw(
            &["_euroCup"],
            vec![StageDraw::Keep(16), StageDraw::Order(vec![1, 0])],
        )];
        let world = World::from_package(&package).expect("a valid world");
        let euro_cup = world
            .competition(&id("_euroCup"))
            .expect("the European Cup");
        let of = |competition| {
            let comp_id = world.header(competition).comp_id.byte();
            world.own_draws().of(comp_id)
        };
        let drawn = of(euro_cup).expect("its own draw");
        assert_eq!(drawn.ranking(), Ranking::ByGroup);
        assert_eq!(
            drawn.stage(3),
            &openswos_competition::tournament::StageDraw::Order(vec![1, 0])
        );
        let cup = world.competition(&id("_albanianCup")).expect("a cup");
        assert_eq!(of(cup), None);
        let draws = package.rules.draws.as_mut().expect("the draws");
        draws.own_draws = vec![
            own_draw(&["_euroCup", "_albanianCup"], vec![StageDraw::Keep(0)]),
            own_draw(&["_euroCup"], vec![StageDraw::Keep(65)]),
        ];
        assert_eq!(
            problems(&package),
            [
                "rules/draws.json: own_draws[0].stages[0].keep: an own draw keeping 0 places: 1 to \
                 64",
                "rules/draws.json: own_draws[0].competitions[1]: _albanianCup is a cup, not a \
                 tournament",
                "rules/draws.json: own_draws[1].stages[0].keep: an own draw keeping 65 places: 1 \
                 to 64",
                "rules/draws.json: own_draws[1].competitions[0]: the tournament has an own draw \
                 already (at rules/draws.json: own_draws[0].competitions[0])",
            ]
        );
    }

    /// A split of `country`'s division `division` of `clubs` clubs, of no stage and `cycles`
    /// cycles.
    fn split(country: u8, division: u8, clubs: u8, cycles: u8) -> rules_file::LeagueSplit {
        rules_file::LeagueSplit {
            country,
            division,
            clubs,
            cycles,
            days_before: 0,
            days: Vec::new(),
            weeks: None,
            stages: Vec::new(),
        }
    }

    #[test]
    fn a_division_s_split_is_the_last_of_its_country_division_and_clubs() {
        let mut package = package();
        assert!(package.rules.league_splits.is_none(), "no file: no split");
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(world.league_split(TeamFileNumber(0), 0, 4), None);
        package.rules.league_splits = Some(rules_file::LeagueSplits {
            splits: vec![
                split(0, 0, 4, 3),
                split(0, 0, 4, 5),
                split(0, 1, 4, 2),
                split(0, 0, 6, 2),
            ],
        });
        let world = World::from_package(&package).expect("a valid world");
        let cycles = |division, clubs| {
            world
                .league_split(TeamFileNumber(0), division, clubs)
                .map(Split::cycles)
        };
        assert_eq!(
            (cycles(0, 4), cycles(1, 4), cycles(0, 6), cycles(2, 4)),
            (Some(5), Some(2), Some(2), None)
        );
        package.rules.league_splits = Some(rules_file::LeagueSplits {
            splits: vec![split(0, 0, 4, 3), split(0, 0, 40, 3)],
        });
        assert_eq!(
            problems(&package),
            ["rules/league_splits.json: splits[1]: 40 clubs: at most 32"]
        );
    }

    /// Country `country`'s play-off rules of two divisions: one promoted by place, a play-off
    /// of the given spec, a second team, an Argentine promedio club.
    fn playoff_league(country: u8, spec: Vec<u8>) -> rules_file::PlayoffLeague {
        rules_file::PlayoffLeague {
            country,
            divisions: 2,
            promoted: vec![0, 1],
            relegated: vec![1, 0],
            fixed_tiers: None,
            spec: Some(spec),
            second_teams: vec![rules_file::SecondTeam {
                ordinal: 5,
                first: Some(1),
            }],
            second_top: Some(1),
            second_play_offs: true,
            second_leave_lowest: false,
            play_offs: vec![rules_file::PlayOffTexts {
                name: "PLAY-OFF".to_owned(),
                short: "PO".to_owned(),
                then: None,
                rounds: vec![None; 12],
                record: None,
            }],
            combined: None,
            winners: Vec::new(),
            promedio: vec![rules_file::PromedioClub {
                ordinal: 2,
                points: [40, 50],
                matches: [30, 31],
            }],
        }
    }

    /// A contest's names, `name` and its short one alike.
    fn contest_names(name: &str) -> rules_file::ContestNames {
        rules_file::ContestNames {
            name: name.to_owned(),
            short: name.to_owned(),
        }
    }

    #[test]
    fn a_league_s_play_off_rules_are_the_last_of_its_country_as_the_library_reads_them() {
        let mut package = package();
        let world = World::from_package(&package).expect("a valid world");
        assert!(
            world.league_playoffs(TeamFileNumber(0)).is_none(),
            "no file: none"
        );
        assert!(world.playoff_contests().is_none());
        assert!(world.playoff_groups_template().is_none());
        let contests = rules_file::PlayoffContests {
            knockout_id: 200,
            groups_id: 248,
            groups_template: SymbolId("_euroCup".to_owned()),
            default_names: contest_names("PLAY-OFF"),
            group_play_out: contest_names("PLAY-OUT "),
            group_placement: contest_names("PLAY-OFF "),
            upper_play_out: contest_names("PLAY-OUT SERIE B"),
            upper_play_off: contest_names("PLAY-OFF SERIE B"),
            lower_play_off: contest_names("PLAY-OFF SERIE C"),
            preliminary_round: "PRELIMINARY ROUND".to_owned(),
        };
        package.rules.league_playoffs = Some(rules_file::LeaguePlayoffs {
            leagues: vec![playoff_league(0, vec![1, 0]), playoff_league(0, vec![2, 0])],
            contests: Some(contests.clone()),
        });
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(world.playoff_contests(), Some(&contests));
        assert_eq!(
            world
                .playoff_groups_template()
                .map(CompetitionRef::Tournament),
            world.competition(&SymbolId("_euroCup".to_owned()))
        );
        let rules = world.league_playoffs(TeamFileNumber(0)).expect("served");
        assert_eq!(world.play_off_rules().len(), 2);
        assert_eq!(rules.data().spec, Some(vec![2, 0]), "the last");
        let league = rules.league();
        assert_eq!(
            (league.divisions, &league.promoted, &league.relegated),
            (2, &vec![0, 1], &vec![1, 0])
        );
        assert!(league.team_file_high);
        assert_eq!(league.second_teams.teams[0].team, 5);
        assert_eq!(league.second_teams.top, Some(1));
        assert!(league.second_teams.play_offs && league.second_teams.words.is_none());
        assert!(!league.second_teams.leave_lowest);
        let seed = league.promedio_seeds[0];
        assert_eq!(
            (
                seed.glob,
                seed.points_two,
                seed.points_one,
                seed.matches_two,
                seed.matches_one
            ),
            (
                world.team_numbering().global_number(TeamId {
                    file: TeamFileNumber(0),
                    ordinal: TeamOrdinal(2)
                }),
                40,
                50,
                30,
                31
            )
        );
        assert!(world.league_playoffs(TeamFileNumber(1)).is_none());
        // Counts that are not the divisions' or the play-offs': named.
        let mut wrong = playoff_league(0, vec![0]);
        wrong.promoted = vec![0];
        wrong.play_offs[0].rounds = vec![None; 11];
        wrong.combined = Some(vec![None; 3]);
        package.rules.league_playoffs = Some(rules_file::LeaguePlayoffs {
            leagues: vec![wrong],
            contests: None,
        });
        assert_eq!(
            problems(&package),
            [
                "rules/league_playoffs.json: leagues[0].promoted: 1 entries, where the league has 2",
                "rules/league_playoffs.json: leagues[0].rounds: 11 entries, where the league has 12",
                "rules/league_playoffs.json: leagues[0].combined: 3 entries, where the league has 32",
            ]
        );
    }

    #[test]
    fn a_league_s_groups_and_a_pool_are_the_first_of_their_country_s() {
        let level = |first, sizes: Vec<u8>| rules_file::GroupLevel {
            first,
            sizes,
            name: None,
        };
        let league = |country, levels| rules_file::GroupLeague {
            country,
            levels,
            clubs: Vec::new(),
        };
        let mut package = package();
        let world = World::from_package(&package).expect("a valid world");
        assert!(
            world.league_groups(TeamFileNumber(0)).is_none(),
            "no file: none"
        );
        assert!(
            world.team_pool(TeamFileNumber(0)).is_none(),
            "no file: none"
        );
        package.teams = crate::fixture::teams();
        let roster = package.teams.keys().next().expect("a roster").clone();
        package.rules.league_groups = Some(rules_file::LeagueGroups {
            leagues: vec![
                league(0, vec![level(0, vec![4]), level(1, vec![4, 4])]),
                league(0, vec![level(0, vec![4])]),
            ],
        });
        package.rules.team_pools = Some(rules_file::TeamPools {
            pools: vec![
                rules_file::TeamPool {
                    country: 0,
                    file: 190,
                    roster: roster.clone(),
                    areas: vec![[0xFF, 0xFF]],
                },
                rules_file::TeamPool {
                    country: 0,
                    file: 191,
                    roster,
                    areas: Vec::new(),
                },
            ],
        });
        let world = World::from_package(&package).expect("a valid world");
        let groups = world.league_groups(TeamFileNumber(0)).expect("served");
        assert_eq!(groups.levels.len(), 2, "the first");
        assert_eq!(
            world.team_pool(TeamFileNumber(0)).map(|pool| pool.file),
            Some(190),
            "the first"
        );
        assert!(world.league_groups(TeamFileNumber(1)).is_none());
        // At the library's 8 levels: a league.
        package.rules.league_groups = Some(rules_file::LeagueGroups {
            leagues: vec![league(
                0,
                (0..8).map(|first| level(first, vec![4])).collect(),
            )],
        });
        assert!(World::from_package(&package).is_ok());
        // Past the library's levels and groups, a pool's roster not the package's: named.
        package.rules.league_groups = Some(rules_file::LeagueGroups {
            leagues: vec![
                league(0, Vec::new()),
                league(0, vec![level(0, vec![1; 10]), level(1, Vec::new())]),
                league(0, (0..9).map(|first| level(first, vec![4])).collect()),
            ],
        });
        package.rules.team_pools = Some(rules_file::TeamPools {
            pools: vec![rules_file::TeamPool {
                country: 0,
                file: 190,
                roster: "NONE_POOL.json".to_owned(),
                areas: Vec::new(),
            }],
        });
        assert_eq!(
            problems(&package),
            [
                "rules/league_groups.json: leagues[0].levels: 0 levels: 1 to 8",
                "rules/league_groups.json: leagues[1].levels[0].sizes: 10 groups at a level: 1 to 9",
                "rules/league_groups.json: leagues[1].levels[1].sizes: 0 groups at a level: 1 to 9",
                "rules/league_groups.json: leagues[2].levels: 9 levels: 1 to 8",
                "rules/team_pools.json: pools[0].roster: no roster teams/NONE_POOL.json",
            ]
        );
    }

    #[test]
    fn a_world_s_national_cups_draws_are_of_its_cups() {
        let mut package = package();
        let world = World::from_package(&package).expect("valid");
        assert!(world.national_cups().is_empty(), "none without the file");
        let draw =
            |id: &str, slot, order1: Option<Vec<u8>>, flips: Vec<u16>| rules_file::NationalCup {
                id: id.to_owned(),
                country: 0,
                slot,
                clubs: 2,
                ties: 1,
                europe: true,
                rounds: 2,
                flips,
                quotas: vec![[0, 2, 0]],
                order1,
                numbered_from: Some(4),
            };
        package.rules.national_cups = Some(rules_file::NationalCups {
            cups: vec![
                draw("_albanianCup", 1, Some(vec![0]), vec![1]),
                draw("_cupWinnersCup", 2, None, vec![0]),
            ],
        });
        let world = World::from_package(&package).expect("valid");
        let [cup, winners] = world.national_cups() else {
            panic!("two cups");
        };
        assert_eq!(world.cup(cup.cup).record.id.as_str(), "_albanianCup");
        assert_eq!(
            (cup.slot, cup.europe, cup.numbered_from, cup.quotas.len()),
            (CupSlot::National, true, Some(4), 1)
        );
        assert_eq!((cup.comp_id, cup.bracket, cup.real.len()), (109, 2, 0));
        assert_eq!((winners.comp_id, winners.bracket), (1, 2));
        assert_eq!(winners.slot, CupSlot::League);
        assert_eq!(winners.real, [0x0800, 0x0001], "England's 0, Albania's 1");
        package.rules.national_cups = Some(rules_file::NationalCups {
            cups: vec![
                draw("_none", 1, None, vec![0]),
                draw("_euroCup", 3, Some(vec![0, 1]), Vec::new()),
            ],
        });
        assert_eq!(
            problems(&package),
            [
                "rules/national_cups.json: cups[0].id: no cup is called _none",
                "rules/national_cups.json: cups[1].id: _euroCup is a tournament, not a cup",
                "rules/national_cups.json: cups[1].slot: slot 3: 1 or 2",
                "rules/national_cups.json: cups[1].order1: 2 entries, not 1",
                "rules/national_cups.json: cups[1].flips: 0 entries, not 1",
            ]
        );
    }

    #[test]
    fn a_world_s_uefa_seeds_are_of_its_countries() {
        let mut package = package();
        let world = World::from_package(&package).expect("valid");
        assert_eq!(world.uefa_seeds(), None, "none without the file");
        let association = |country| rules_file::UefaAssociation {
            country,
            seasons: [1, 2, 3, 4, 5],
        };
        let club = |country, ordinal| rules_file::UefaClub {
            country,
            ordinal,
            units: 12,
        };
        package.rules.uefa_seeds = Some(rules_file::UefaSeeds {
            associations: vec![association(8), association(0)],
            clubs: vec![club(8, 3)],
            cup_only: 0,
        });
        let world = World::from_package(&package).expect("valid");
        let seeds = world.uefa_seeds().expect("seeds");
        assert_eq!(
            seeds.associations[0],
            SeedAssociation {
                country: TeamFileNumber(8),
                seasons: [1, 2, 3, 4, 5]
            }
        );
        assert_eq!(
            seeds.clubs,
            [SeedClub {
                team: TeamId {
                    file: TeamFileNumber(8),
                    ordinal: TeamOrdinal(3)
                },
                units: 12
            }]
        );
        assert_eq!(seeds.cup_only, TeamFileNumber(0));
        // Its league phases' tables read the clubs' coefficients by them.
        let coefficient = |package: &WorldPackage| {
            let world = World::from_package(package).expect("valid");
            let career = openswos_competition::uefa_coef::Coefficients::new();
            world.league_phases().club_coefficient(&career, 0x0803)
        };
        assert_eq!(coefficient(&package), None, "no league phase");
        package.rules.league_phases = Some(rules_file::LeaguePhases {
            contests: vec![rules_file::PhaseContest {
                competition: 0,
                pots: 4,
            }],
            qualifying_ties: Vec::new(),
        });
        assert_eq!(coefficient(&package), Some(0));
        let mut seedless = package.clone();
        seedless.rules.uefa_seeds = None;
        assert_eq!(coefficient(&seedless), None, "no seeds");
        package.rules.uefa_seeds = Some(rules_file::UefaSeeds {
            associations: vec![association(8), association(5), association(8)],
            clubs: vec![club(8, 3), club(6, 0)],
            cup_only: 9,
        });
        assert_eq!(
            problems(&package),
            [
                "rules/uefa_seeds.json: associations[1].country: country 5 is not a country of \
                 the world",
                "rules/uefa_seeds.json: associations[2].country: country 8 is listed again \
                 (first at rules/uefa_seeds.json: associations[0].country)",
                "rules/uefa_seeds.json: clubs[1].country: country 6 is not a country of the world",
                "rules/uefa_seeds.json: cup_only: country 9 is not a country of the world",
            ]
        );
        package.rules.uefa_seeds = Some(rules_file::UefaSeeds {
            associations: vec![association(8); 65],
            clubs: Vec::new(),
            cup_only: 0,
        });
        assert_eq!(
            problems(&package).first().map(String::as_str),
            Some("rules/uefa_seeds.json: associations: 65 associations: at most 64")
        );
    }

    #[test]
    fn a_world_s_league_phases_are_its_contests_of_4_or_6_pots() {
        let mut package = package();
        let world = World::from_package(&package).expect("valid");
        assert_eq!(
            world.league_phases(),
            &PhaseContests::none(),
            "none without the file"
        );
        let contest = |competition, pots| rules_file::PhaseContest { competition, pots };
        package.rules.league_phases = Some(rules_file::LeaguePhases {
            contests: vec![contest(0, 4), contest(2, 6), contest(0, 6)],
            qualifying_ties: Vec::new(),
        });
        let world = World::from_package(&package).expect("valid");
        let phases = world.league_phases();
        assert_eq!(
            phases.format(0),
            Some(Format::FourPots),
            "the first of an id's"
        );
        assert_eq!(phases.format(2), Some(Format::SixPots));
        assert_eq!(phases.format(1), None);
        assert_eq!(
            phases.ids().collect::<Vec<_>>(),
            [0, 2, 0],
            "in their order"
        );
        package.rules.league_phases = Some(rules_file::LeaguePhases {
            contests: vec![contest(0, 5)],
            qualifying_ties: Vec::new(),
        });
        assert_eq!(
            problems(&package),
            ["rules/league_phases.json: contests[0].pots: 5 pots: 4 or 6"]
        );
    }

    #[test]
    fn a_world_s_qualifying_ties_are_one_a_cup_s_or_none() {
        let mut package = package();
        let tie = |competition: u8| rules_file::TieContest {
            competition,
            names: [format!("QUAL. {competition}"), format!("Q{competition}")],
        };
        let phases = |ties: Vec<rules_file::TieContest>| rules_file::LeaguePhases {
            contests: vec![rules_file::PhaseContest {
                competition: 0,
                pots: 4,
            }],
            qualifying_ties: ties,
        };
        assert_eq!(
            World::from_package(&package)
                .expect("valid")
                .qualifying_ties(),
            None,
            "none without the file"
        );
        package.rules.league_phases = Some(phases(Vec::new()));
        assert_eq!(
            World::from_package(&package)
                .expect("valid")
                .qualifying_ties(),
            None,
            "none of none"
        );
        package.rules.league_phases = Some(phases(vec![tie(239), tie(240), tie(241)]));
        let world = World::from_package(&package).expect("valid");
        let ties = world.qualifying_ties().expect("the ties");
        assert_eq!(ties.each_ref().map(|tie| tie.competition), [239, 240, 241]);
        package.rules.league_phases = Some(phases(vec![tie(239), tie(240)]));
        assert_eq!(
            problems(&package),
            ["rules/league_phases.json: qualifying_ties: 2 contests: one a cup's, 3"]
        );
    }

    #[test]
    fn an_own_draw_s_tables_are_checked() {
        let mut package = package();
        let draws = package.rules.draws.as_mut().expect("the draws");
        draws.own_draws = vec![
            own_draw(&["_euroCup"], Vec::new()),
            own_draw(
                &[],
                vec![
                    StageDraw::Order(Vec::new()),
                    StageDraw::Order(vec![3, 64]),
                    StageDraw::BestPlaced(rules_file::BestPlaced {
                        first: 63,
                        patterns: vec![
                            Pattern {
                                groups: vec![0, 8],
                                order: vec![1, 2],
                            },
                            Pattern {
                                groups: vec![1],
                                order: vec![0],
                            },
                        ],
                        places: vec![None, Some(70), None],
                    }),
                ],
            ),
        ];
        assert_eq!(
            problems(&package),
            [
                "rules/draws.json: own_draws[0].stages: an own draw of no stage",
                "rules/draws.json: own_draws[1].stages[0].order: a draw of 0 places: 1 to 64",
                "rules/draws.json: own_draws[1].stages[1].order[1]: place 64 is past the order's 64",
                "rules/draws.json: own_draws[1].stages[2].best_placed.places[1]: place 70 is past \
                 the order's 64",
                "rules/draws.json: own_draws[1].stages[2].best_placed.first: 2 best placed from \
                 place 63: past the order's 64",
                "rules/draws.json: own_draws[1].stages[2].best_placed.patterns[0].groups[1]: group \
                 8 is past a pattern's 8",
                "rules/draws.json: own_draws[1].stages[2].best_placed.patterns[0].order[1]: rank 2 \
                 is past the 2 best placed",
                "rules/draws.json: own_draws[1].stages[2].best_placed.patterns[1].order: a pattern \
                 ordering 1 of 2 best placed",
            ]
        );
    }

    #[test]
    fn competitions_are_found_by_id_and_name_it_back() {
        let world = World::from_package(&package()).expect("a valid world");
        for name in [
            "_albanianLeague",
            "_englishLeague",
            "_albanianCup",
            "_cupWinnersCup",
            "_friendly",
            "_euroCup",
            "_div1Playoffs",
        ] {
            let competition = world.competition(&id(name)).expect(name);
            assert_eq!(world.competition_id(competition), &id(name));
        }
        assert_eq!(
            world.competition(&id("_euroCup")),
            Some(CompetitionRef::Tournament(TournamentRef(0)))
        );
        assert_eq!(world.competition(&id("_europeTable")), None, "a group");
        assert_eq!(world.competition(&id("_nowhere")), None);
    }

    #[test]
    fn a_leagues_links_name_its_play_offs_and_its_block() {
        let world = World::from_package(&package()).expect("a valid world");
        let english = world.league(LeagueRef(1));
        assert_eq!(english.record.id, id("_englishLeague"));
        assert_eq!(
            english.playoff_links,
            Some(vec![
                Some(LeagueLink::Playoff(PlayoffRef(0))),
                Some(LeagueLink::Block(BlockRef(0))),
                None
            ])
        );
        assert_eq!(world.league(LeagueRef(0)).playoff_links, None);
        assert_eq!(world.playoff(PlayoffRef(0)).record.id, id("_div1Playoffs"));
    }

    #[test]
    fn seeds_are_teams_of_their_countries() {
        let world = World::from_package(&package()).expect("a valid world");
        assert_eq!(world.cup(CupRef(0)).seeds, []);
        assert_eq!(
            world.cup(CupRef(1)).seeds,
            [team(ENGLAND, 0), team(ALBANIA, 1)],
            "by define and by number"
        );
        assert_eq!(world.tournament(TournamentRef(0)).seeds, [team(ALBANIA, 0)]);
    }

    #[test]
    fn a_qualifying_group_lists_competitions_markers_and_countries() {
        let world = World::from_package(&package()).expect("a valid world");
        let europe = world.qualifying_group(GroupRef(0));
        assert_eq!(europe.id, id("_europeTable"));
        assert_eq!(
            europe.entries,
            [
                GroupEntry::Marker(Marker::LeagueMenu),
                GroupEntry::Competition(CompetitionRef::Tournament(TournamentRef(0))),
                GroupEntry::Competition(CompetitionRef::Cup(CupRef(1))),
                GroupEntry::Marker(Marker::End),
            ]
        );
        assert_eq!(
            europe.countries,
            [ALBANIA, ENGLAND],
            "up to the end byte; what follows it is not read"
        );
        assert_eq!(world.qualifying_group(GroupRef(1)).countries, []);
    }

    #[test]
    fn a_league_block_names_its_leagues_play_offs_and_next_block() {
        let world = World::from_package(&package()).expect("a valid world");
        let first = world.league_block(BlockRef(0));
        assert_eq!(
            first
                .leagues
                .iter()
                .map(|league| league.league)
                .collect::<Vec<_>>(),
            [Some(LeagueRef(1)), None]
        );
        assert_eq!(first.playoffs, Some(PlayoffRef(0)));
        assert_eq!(first.next, Some(BlockRef(1)));
        let second = world.league_block(BlockRef(1));
        assert_eq!(
            (second.playoffs, second.next),
            (None, None),
            "absent and null"
        );
    }

    #[test]
    fn the_career_index_names_competitions_and_their_copies() {
        let world = World::from_package(&package()).expect("a valid world");
        assert_eq!(
            world.career(),
            [
                CareerContest {
                    competition: Some(CompetitionRef::Tournament(TournamentRef(0))),
                    copy: Some(id("_euroCupCopy")),
                },
                CareerContest {
                    competition: Some(CompetitionRef::Cup(CupRef(2))),
                    copy: Some(id("_friendlyCopy")),
                },
                CareerContest {
                    competition: None,
                    copy: None,
                },
            ]
        );
    }

    #[test]
    fn the_competition_tables_are_countries_and_regions() {
        let world = World::from_package(&package()).expect("a valid world");
        let contents: Vec<(u8, &TableContent)> = world
            .country_tables()
            .iter()
            .map(|table| (table.number.0, &table.content))
            .collect();
        assert_eq!(
            contents,
            [
                (
                    0,
                    &TableContent::Own {
                        table: id("_albaniaTable"),
                        leagues: vec![LeagueRef(0)],
                        cups: vec![CupRef(0)],
                    }
                ),
                (
                    8,
                    &TableContent::Own {
                        table: id("_englandTable"),
                        leagues: vec![LeagueRef(1)],
                        cups: vec![],
                    }
                ),
                (80, &TableContent::Region(GroupRef(0))),
                (72, &TableContent::Region(GroupRef(1))),
            ],
            "a region's slot needs no country"
        );
    }

    #[test]
    fn the_berths_are_countries() {
        let world = World::from_package(&package()).expect("a valid world");
        let [bucket] = world.seed_buckets() else {
            panic!("one tier");
        };
        assert_eq!((bucket.tier.as_str(), bucket.size), ("bucket2", 2));
        assert_eq!(
            bucket.allocation,
            [
                Berths {
                    country: ENGLAND,
                    berths: 1
                },
                Berths {
                    country: ALBANIA,
                    berths: 1
                },
            ]
        );
    }

    #[test]
    fn missing_misplaced_and_unknown_files_are_reported() {
        let mut package = package();
        let leagues = package
            .competitions
            .remove("leagues.json")
            .expect("leagues");
        package.competitions.insert("cups.json".to_owned(), leagues);
        package.competitions.remove("seed_buckets.json");
        let career = package.competitions["career.json"].clone();
        package.competitions.insert("rules.json".to_owned(), career);
        assert_eq!(
            problems(&package),
            [
                "competitions/cups.json: a `competition_leagues` file, where the world reads \
             `competition_cups`",
                "competitions/rules.json: not one of the world's competition files",
                "competitions/leagues.json: the file is missing",
                "competitions/cups.json: the file is missing",
                "competitions/seed_buckets.json: the file is missing",
            ]
        );
    }

    #[test]
    fn an_id_defined_twice_is_reported() {
        let package = package_with(&[("playoffs.json", r#""_div1Playoffs""#, r#""_euroCup""#)]);
        assert_eq!(
            problems(&package),
            [
                "competitions/playoffs.json: playoffs[0]: _euroCup is defined again (first at \
             competitions/tournaments.json: competitions[0])",
                "competitions/leagues.json: leagues[1] (_englishLeague).playoff_links[0]: no \
             play-off or league block is called _div1Playoffs",
                "competitions/league_blocks.json: groups[0] (_englishLeagues1).playoffs: no \
             play-off is called _div1Playoffs",
            ]
        );
    }

    #[test]
    fn every_wrong_reference_is_reported_where_it_is() {
        let package = package_with(&[
            (
                "leagues.json",
                r#""_englishLeagues1", null"#,
                r#""_nowhere", null"#,
            ),
            (
                "qualifying.json",
                r#""_euroCup", "_cup"#,
                r#""_englishLeagues1", "_cup"#,
            ),
            (
                "league_blocks.json",
                r#""next_group": "_englishLeagues2""#,
                r#""next_group": "_div1Playoffs""#,
            ),
            (
                "league_blocks.json",
                r#"[{"league": "_englishLeague""#,
                r#"[{"league": "_albanianCup""#,
            ),
            ("career.json", r#""_friendly""#, r#""_europeTable""#),
            (
                "country_competitions.json",
                r#"["_englishLeague"]}"#,
                r#"["_englishLeague"], "cups": ["_euroCup"]}"#,
            ),
            (
                "country_competitions.json",
                r#""table": "_europeTable""#,
                r#""table": "_albanianLeague""#,
            ),
        ]);
        assert_eq!(
            problems(&package),
            [
                "competitions/leagues.json: leagues[1] (_englishLeague).playoff_links[1]: no \
             play-off or league block is called _nowhere",
                "competitions/qualifying.json: groups[0] (_europeTable).comp_cup[1]: \
             _englishLeagues1 is a league block, not a league, cup, tournament or play-off",
                "competitions/league_blocks.json: groups[0] (_englishLeagues1).leagues[0].league: \
             _albanianCup is a cup, not a league",
                "competitions/league_blocks.json: groups[0] (_englishLeagues1).next_group: \
             _div1Playoffs is a play-off, not a league block",
                "competitions/career.json: contests[1].competition: _europeTable is a qualifying \
             group, not a league, cup, tournament or play-off",
                "competitions/country_competitions.json: countries[1].cups[0]: _euroCup is a \
             tournament, not a cup",
                "competitions/country_competitions.json: countries[2].table: _albanianLeague is a \
             league, not a qualifying group",
            ]
        );
    }

    #[test]
    fn every_country_is_one_of_the_worlds() {
        let package = package_with(&[
            (
                "cups.json",
                r#"{"country": "CN_ENGLAND""#,
                r#"{"country": "CN_MARS""#,
            ),
            ("tournaments.json", r#""CN_ALBANIA""#, "5"),
            (
                "leagues.json",
                r#""reserved1": 0, "name": []}"#,
                r#""reserved1": 0, "name": [], "new": {"country": 47, "name": "ANDORRA", "byte": 0}}"#,
            ),
            ("qualifying.json", "[0, 8, 255, 99]", "[0, 9, 255]"),
            (
                "country_competitions.json",
                r#"{"number": 8, "name": "ENGLAND""#,
                r#"{"number": 9, "name": "ENGLAND""#,
            ),
            ("seed_buckets.json", r#""number": 0"#, r#""number": 3"#),
        ]);
        assert_eq!(
            problems(&package),
            [
                "competitions/leagues.json: leagues[0] (_albanianLeague).new.country: country 47 is \
             not a country of the world",
                "competitions/cups.json: competitions[1] (_cupWinnersCup).team_seed_list[0].country: \
             CN_MARS is not a country of the world",
                "competitions/tournaments.json: competitions[0] (_euroCup).team_seed_list[0].country: \
             country 5 is not a country of the world",
                "competitions/qualifying.json: groups[0] (_europeTable).countries[1]: country 9 is \
             not a country of the world",
                "competitions/country_competitions.json: countries[1].number: country 9 is not a \
             country of the world",
                "competitions/seed_buckets.json: euro_cup_qual_seed_buckets[0].allocation[1].number: \
             country 3 is not a country of the world",
            ]
        );
    }

    #[test]
    fn a_record_of_a_type_its_file_does_not_hold_is_reported() {
        let package = package_with(&[
            (
                "leagues.json",
                r#""comp_id": 37, "type": 0"#,
                r#""comp_id": 37, "type": 1"#,
            ),
            (
                "cups.json",
                r#""comp_id": 109, "type": 1"#,
                r#""comp_id": 109, "type": 2"#,
            ),
            (
                "tournaments.json",
                r#""comp_id": 0, "type": 2"#,
                r#""comp_id": 0, "type": 0"#,
            ),
            (
                "playoffs.json",
                r#""comp_id": 47, "type": 1"#,
                r#""comp_id": 47, "type": 0"#,
            ),
        ]);
        assert_eq!(
            problems(&package),
            [
                "competitions/leagues.json: leagues[0] (_albanianLeague).comp.type: a Cup record, \
             which this file does not hold",
                "competitions/cups.json: competitions[0] (_albanianCup).comp.type: a Tournament \
             record, which this file does not hold",
                "competitions/tournaments.json: competitions[0] (_euroCup).comp.type: a League \
             record, which this file does not hold",
                "competitions/playoffs.json: playoffs[0] (_div1Playoffs).comp.type: a League \
             record, which this file does not hold",
            ]
        );
    }

    #[test]
    fn a_league_counting_other_divisions_than_it_lists_is_reported() {
        // The first league, Albania's, counts two divisions and lists one.
        let package = package_with(&[(
            "leagues.json",
            r#""divisions_count": 1"#,
            r#""divisions_count": 2"#,
        )]);
        assert_eq!(
            problems(&package),
            [
                "competitions/leagues.json: leagues[0] (_albanianLeague).divisions_count: 2 \
             divisions counted, 1 listed"
            ]
        );
    }

    #[test]
    fn a_table_slot_listed_twice_is_reported() {
        let package = package_with(&[(
            "country_competitions.json",
            r#"{"number": 72, "name": "CUSTOM""#,
            r#"{"number": 80, "name": "CUSTOM""#,
        )]);
        assert_eq!(
            problems(&package),
            [
                "competitions/country_competitions.json: countries[3].number: table 80 is listed \
             again (first at competitions/country_competitions.json: countries[2])"
            ]
        );
    }
}
