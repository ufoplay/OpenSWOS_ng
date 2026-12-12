//! Upstream's 96/97 data tables, as compiled, for `world_extract`: it writes them into World
//! 1996-97's package, so no table is transcribed by hand (docs/PLAN.md §5.2). Unlike the rest
//! of the crate this module is always built: without the checkout every table is
//! [`Unavailable`], so the tool builds everywhere and says why it cannot extract.

use thiserror::Error;

/// The oracle is not built: no upstream checkout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the oracle is not built: no upstream checkout (just upstream_fetch)")]
pub struct Unavailable;

/// Why a world's baked install gives nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum InstallError {
    /// The oracle is not built.
    #[error(transparent)]
    Unavailable(#[from] Unavailable),
    /// Upstream halted, with this reason code (0x8F02: the world's clubs past the global
    /// team numbers).
    #[error("upstream halted installing the world: reason {0:#06X}")]
    Halted(u16),
    /// The world has a table of this accessor's the reading does not read (upstream's
    /// `World_…`).
    #[error("the world's {0} is not read")]
    Unread(&'static str),
}

/// What World 2026-27's baked install (upstream src/world_data.c) leaves in upstream's tables,
/// and its accessors' answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedWorld {
    /// Each team file's first global team number, its countries resized to its clubs
    /// (`resize_country`).
    pub bases: Vec<u16>,
    /// Every number with an entry in `_countriesTable`, its new countries' and renames in.
    pub countries: Vec<(u8, CountryEntry)>,
    /// The season end's countries, in its order (`WorldData2627_SeasonCountries`).
    pub season_countries: Vec<u8>,
    /// Each country over two team files, and its second file (`WorldData2627_SecondFile`).
    pub second_files: Vec<(u8, u8)>,
    /// Each number with a team file of the world's own, and its path in the package
    /// (`WorldData2627_CountryTeamFile`: `teams/GUESTS_AFC.json`).
    pub country_team_files: Vec<(u8, String)>,
    /// Whether players keep their own squad numbers (`WorldData2627_SquadNumbers`).
    pub squad_numbers: bool,
    /// The round robins of 2 to 24 clubs after it (`_fixtureSchedulePtrTable`: its odd ones
    /// rewritten as real rounds, `FixtureRounds_Install`).
    pub schedules: Vec<FixtureSchedule>,
    /// Whether it plays the European cups as league phases (`LeaguePhase_InstallCups`).
    pub league_phases: bool,
    /// Its European cups' league-phase records (`WorldData2627_LeaguePhaseCups`): the
    /// Champions', Cup Winners' and UEFA Cup's places, in that order.
    pub league_phase_cups: Vec<TournamentRecord>,
    /// Its national and league cups (`WorldData2627_Cups`), in the order `WorldCups_Install`
    /// installs them.
    pub cups: Vec<WorldCupEntry>,
    /// Its split divisions (`WorldData2627_LeagueSplits`), in their order.
    pub league_splits: Vec<BakedSplit>,
    /// Its leagues' play-off rules (`WorldData2627_LeaguePlayoffs`), in their order.
    pub league_playoffs: Vec<BakedPlayoffs>,
    /// Each league's promedio history at a new career (`WorldData2627_Promedio`), by country:
    /// the leagues of [`Self::league_playoffs`] that have one.
    pub promedio: Vec<(u8, Vec<BakedPromedio>)>,
    /// Its leagues with parallel groups (`WorldData2627_LeagueGroups`), in their order.
    pub league_groups: Vec<BakedGroups>,
    /// Its off-file pools (`WorldData2627_TeamPools`), in their order.
    pub team_pools: Vec<BakedPool>,
    /// Its UEFA coefficients' seeds (`WorldData2627_UefaSeeds`), none for none.
    pub uefa_seeds: Option<BakedUefaSeeds>,
    /// Its long benches (src/world_benches.c).
    pub benches: BakedBenches,
    /// Its level cup (`WorldData2627_CupD`: the Coppa Italia Serie D), none for none.
    pub level_cup: Option<BakedLevelCup>,
    /// Its Super Cups (`WorldData2627_SuperCups`), in their order.
    pub super_cups: Vec<BakedSuperCup>,
    /// Its countries' state championships (`WorldData2627_States`), by country.
    pub states: Vec<BakedStates>,
    /// The other confederations' club cups, none for none.
    pub conti: Option<BakedConti>,
    /// Its countries' cup clubs (`World_CupClubs`: a classic world's countries without groups),
    /// by country.
    pub cup_clubs: Vec<BakedGroups>,
    /// Its European cups as knockouts (`World_EuropeKnockouts`: a classic world's), none for
    /// none.
    pub europe_knockouts: Option<BakedKnockouts>,
    /// Its national competitions (`World_Nationals`: a classic world's), and what their
    /// install leaves (`WorldNationals_Install`); none for none.
    pub nationals: Option<(BakedNationals, NationalInstall)>,
}

/// A classic world's European cups as knockouts as upstream lists them (include/world_europe.h
/// `WorldEuropeKO`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedKnockouts {
    /// `cup`: the Champions', Cup Winners' and UEFA Cup's records, each with its `teams` clubs
    /// (a list past 32 carried after the record).
    pub cups: Vec<CupRecord>,
    /// `places`, `count` of them: each country's number and its places in the three cups.
    pub places: Vec<(u8, [u8; 3])>,
}

/// A classic world's national competitions as upstream lists them
/// (include/world_nationals.h `WorldNationals`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedNationals {
    /// `holder`: the World Cup's at the career's start.
    pub holder: u16,
    /// `points`: a win's.
    pub points: u8,
    /// `wcTeams`: the World Cup's.
    pub world_cup_teams: u8,
    /// `cycle`, `cycles` of them.
    pub cycles: Vec<BakedNationalCycle>,
}

/// A cycle of a classic world's national competitions (include/world_nationals.h
/// `WorldNatCycle`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedNationalCycle {
    /// `wcHost`.
    pub world_cup_host: u16,
    /// `ecHost`.
    pub championship_host: u16,
    /// `wcq[8]`.
    pub world_cup_groups: Vec<BakedNationalGroup>,
    /// `ecq[8]`.
    pub championship_groups: Vec<BakedNationalGroup>,
    /// `directTeam`, `direct` of them.
    pub direct: Vec<u16>,
}

/// A qualifying group of a cycle (include/world_nationals.h `WorldNatGroup`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedNationalGroup {
    /// `places`: how many go through.
    pub places: u8,
    /// `team`, `teams` of them.
    pub teams: Vec<u16>,
}

/// What a classic world's national competitions' install leaves (src/world_nationals.c
/// `WorldNationals_Install`, over the compiled tables a world without national teams of its
/// own keeps): the national teams' tables, and the World Cup's and the European
/// Championship's formats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NationalInstall {
    /// The national coach's seasons' tables after it.
    pub national: CompiledNational,
    /// The World Cup's record (`_worldCup2`) after it.
    pub world_cup: TournamentRecord,
    /// The European Championship's record (`_europeanChampionships2`) after it.
    pub championship: TournamentRecord,
}

/// The other confederations' club cups as upstream compiles them (src/world_data.c
/// `kWorld2627ContiSpec`, `kWorld2627ContiCups`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedConti {
    /// The spec's bytes (`WorldData2627_ContiSpec`: the SWOS 96/97 Mod's `CT_SPEC`).
    pub spec: Vec<u8>,
    /// The cups (`WorldData2627_ContiCups`), in their order.
    pub cups: Vec<BakedContiCup>,
}

/// A cup of another confederation as upstream compiles it (include/world.h `WorldContiCup`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedContiCup {
    /// `name`, `shortName`.
    pub names: [String; 2],
    /// `round`: each round's name's index.
    pub round_names: [u8; 8],
    /// `rank`.
    pub rank: u8,
    /// `contest`.
    pub contest: u8,
    /// `conf`.
    pub confederation: u8,
}

/// A country's state championships as upstream compiles them (include/world.h `WorldStates`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedStates {
    /// `country`.
    pub country: u8,
    /// `statesFile`.
    pub states_file: u8,
    /// `world`.
    pub world: u8,
    /// `firstState`.
    pub first_state: u8,
    /// `sim`, `simBytes` of them.
    pub sim: Vec<u8>,
    /// `pools`, as many bytes as its walk reads.
    pub pools: Vec<u8>,
    /// `wordsAt`, `states` of them.
    pub words_at: Vec<u16>,
    /// `contest`, `states` of them.
    pub contests: Vec<BakedStateContest>,
}

/// A state's contest as upstream compiles it (include/world.h `WorldStateContest`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedStateContest {
    /// `name`, `shortName`.
    pub names: [String; 2],
    /// `clubs`.
    pub clubs: u8,
    /// `beginMonth`.
    pub begin_month: u8,
    /// `endMonth`.
    pub end_month: u8,
    /// `winPoints`.
    pub win_points: u8,
    /// `meetings`.
    pub meetings: u8,
    /// `stages`.
    pub stages: u8,
    /// `stage`.
    pub stage: [[u8; 3]; 5],
    /// `stageByte`.
    pub stage_bytes: [u8; 5],
    /// `teams`, `clubs` of them.
    pub teams: Vec<u16>,
    /// `calGroups`.
    pub cal_groups: u8,
    /// `calSize`.
    pub cal_size: u8,
    /// `calDays`.
    pub cal_days: u8,
    /// `cal`, `calMatches` of them, none for null.
    pub cal: Option<Vec<[u8; 2]>>,
    /// `draws`.
    pub draws: u8,
    /// `draw`, its `draws` entries' bytes.
    pub draw: Vec<u8>,
    /// `key`.
    pub key: u16,
}

/// A world's Super Cup as upstream compiles it (include/world_supercup.h `WorldSuperCup`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedSuperCup {
    /// `country`.
    pub country: u8,
    /// `seed`.
    pub seed: u8,
    /// `fromSeason`.
    pub from_season: u8,
    /// `early`.
    pub early: u8,
    /// `week`.
    pub week: u8,
    /// `finalWeek`.
    pub final_week: u8,
    /// `level`.
    pub level: u8,
    /// `n`.
    pub n: u8,
    /// `rule`.
    pub rules: [u8; 4],
    /// `first`: each club's file and ordinal.
    pub first: [[u8; 2]; 4],
    /// `title`.
    pub titles: [u8; 2],
    /// `name`: long, short.
    pub names: [String; 2],
    /// `record`.
    pub record: String,
}

/// A world's level cup as upstream compiles it (include/world_cupd.h `WorldCupD`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedLevelCup {
    /// `country`.
    pub country: u8,
    /// `round`, `rounds` of them: week 1, week 2, legs, host, ties, flags, first tie (low,
    /// high).
    pub rounds: Vec<[u8; 8]>,
    /// `tie`, `ties` of them: side a (low, high), side b (low, high), the real winner, a
    /// spare byte.
    pub ties: Vec<[u8; 6]>,
    /// `first`.
    pub first: u8,
    /// `groups`.
    pub groups: u8,
    /// `base`, a country's 512 slots'.
    pub base: Vec<u8>,
    /// `strength`, the 512 slots'.
    pub strength: Vec<u16>,
    /// `poolStrength`, `pool` of them.
    pub pool_strength: Vec<u16>,
    /// `name`: long, short.
    pub names: [String; 2],
}

/// A world's long benches as upstream compiles them (src/world_benches.c, include/long_bench.h).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedBenches {
    /// `g_worldBenchDivs`, `g_worldBenchDivCount` of them: each one's `country`, `division`,
    /// `named` and `et`.
    pub divisions: Vec<[u8; 4]>,
    /// `g_worldBenchTitles`, `g_worldBenchTitleCount` of them: each one's `country`, `named`,
    /// `et` and `name`.
    pub titles: Vec<(u8, u8, u8, String)>,
}

/// A world's UEFA coefficients' seeds as upstream lists them (include/uefa_coef.h
/// `WorldUefaSeeds`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedUefaSeeds {
    /// `countries`, `nCountries` of them: each one's `country` and `seasons`.
    pub countries: Vec<(u8, [u32; 5])>,
    /// `clubs`, `nClubs` of them: each one's `country`, `ordinal` and `units`.
    pub clubs: Vec<(u8, u8, u16)>,
    /// `cupOnly`.
    pub cup_only: u8,
}

/// A league with parallel groups as upstream lists it (include/league_groups.h
/// `LeagueGroups`): its country, its `levels` levels, its `clubs` clubs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedGroups {
    /// `country`.
    pub country: u8,
    /// `level`: each level's first division, groups, nine sizes, name (none for null).
    pub levels: Vec<(u8, u8, [u8; 9], Option<String>)>,
    /// `club`: each club's slot, division base, two area bytes.
    pub clubs: Vec<(u16, u8, [u8; 2])>,
}

/// A pool as upstream lists it (include/team_pool.h `TeamPool`): the team file it serves, its
/// own file, its roster's name, its `count` clubs' area bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedPool {
    /// `country`.
    pub country: u8,
    /// `file`.
    pub file: u8,
    /// `json`.
    pub roster: String,
    /// `area`, `count` of them.
    pub areas: Vec<[u8; 2]>,
}

/// A league's play-off rules as upstream lists them (include/league_playoffs.h
/// `LeaguePlayoffs`): each array as many entries as its count, a spec as many bytes as its walk
/// gives (its closing 0 included).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedPlayoffs {
    /// `country`.
    pub country: u8,
    /// `divisions`.
    pub divisions: u8,
    /// `promoted`, a division each.
    pub promoted: Vec<u8>,
    /// `relegated`, a division each.
    pub relegated: Vec<u8>,
    /// `italy`.
    pub italy: u8,
    /// `serieB`.
    pub serie_b: u8,
    /// `groupFirst`.
    pub group_first: u8,
    /// `groups`.
    pub groups: u8,
    /// `spec`'s bytes (its closing 0 included), none for null.
    pub spec: Option<Vec<u8>>,
    /// `second`, `seconds` of them: each one's ordinal and its first team's.
    pub seconds: Vec<[u8; 2]>,
    /// `secondTop`.
    pub second_top: u8,
    /// `secondFlags`.
    pub second_flags: u8,
    /// `names`, `nnames` of them: each play-off's long and short names.
    pub names: Vec<(String, String)>,
    /// `then`, a play-off each.
    pub then: Vec<u8>,
    /// `rounds`, a play-off each.
    pub rounds: Vec<[u8; 12]>,
    /// `records`, a play-off each (none for null).
    pub records: Vec<Option<String>>,
    /// `combined`'s 32 lines (none for null), none for a null array.
    pub combined: Option<Vec<Option<String>>>,
    /// `winners`, `nwinners` of them: each title's division, title (none for null) and source.
    pub winners: Vec<(u8, Option<String>, String)>,
}

/// A club's promedio history as upstream lists it (include/world.h `WorldPromedio`): its
/// ordinal, its matches and points two seasons ago and last season.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BakedPromedio {
    /// `ordinal`.
    pub ordinal: u8,
    /// `matches2`.
    pub matches_two: u8,
    /// `matches1`.
    pub matches_one: u8,
    /// `points2`.
    pub points_two: u16,
    /// `points1`.
    pub points_one: u16,
}

/// A world's split division as upstream lists it (include/league_split.h `LeagueSplit`): its
/// country, its league record's division, its table (the Mod's `SP_TAB` entry: as many bytes as
/// its word at 14 states).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BakedSplit {
    /// `country`.
    pub country: u8,
    /// `division`.
    pub division: u8,
    /// `table`'s bytes.
    pub table: Vec<u8>,
}

/// A round robin as upstream's table points at it (`_fixtureSchedulePtrTable[teams - 2]`): its
/// clubs, whether it plays real rounds (`FixtureRounds_Real`), its pairs in playing order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureSchedule {
    /// Its clubs.
    pub teams: u8,
    /// Whether it plays real rounds: every club at most once a match day.
    pub rounds: bool,
    /// One cycle's pairs, `(home, away)` as places among its clubs.
    pub pairs: Vec<(u8, u8)>,
}

/// The base every competition record starts with (include/game_types.h `Competition`, 9
/// bytes): its fields by their C names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompetitionBase {
    /// `compId`.
    pub comp_id: u8,
    /// `type`.
    pub kind: i8,
    /// `teamNumber`.
    pub team_number: i8,
    /// `beginMonth`.
    pub begin_month: i8,
    /// `endMonth`.
    pub end_month: i8,
    /// `reserved1` (the JSON's `name_table_offset`).
    pub reserved1: i8,
    /// `isPlayoff` (the JSON's `reserved`).
    pub is_playoff: i8,
    /// `reserved2` (the JSON's `team_list_offset`).
    pub reserved2: i8,
    /// `seedReorderFlag`.
    pub seed_reorder_flag: i8,
}

/// A tournament record as upstream compiles it (include/game_types.h `CompetitionLeaguePhase`,
/// `CompetitionTournament`'s layout): its fields by their C names, its names as their text,
/// its seed list as `(country, ordinal)` pairs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TournamentRecord {
    /// `header.comp`.
    pub comp: CompetitionBase,
    /// `header.seedingType`.
    pub seeding_type: i8,
    /// `header.menuState`.
    pub menu_state: i8,
    /// `header.playEachTeam`.
    pub play_each_team: i8,
    /// `header.awayGoalsMode`.
    pub away_goals_mode: i8,
    /// `header.subsAndPointsForWin`: substitutes high nibble, a win's points low.
    pub subs_and_points_for_win: i8,
    /// `header.roundStringBase`.
    pub round_string_base: i8,
    /// `header.rounds`: each stage's teams, groups and teams a group.
    pub rounds: Vec<[i8; 3]>,
    /// `header.reserved`.
    pub reserved: i8,
    /// `roundRuleFlags`.
    pub round_rule_flags: Vec<i8>,
    /// `name`: each name's text, `None` for a null pointer.
    pub names: Vec<Option<Vec<u8>>>,
    /// `teamSeedList`: `(country, ordinal)`.
    pub team_seed_list: Vec<(u8, u8)>,
}

/// A cup record as upstream compiles it (include/game_types.h `CompetitionCup`): its fields by
/// their C names, its names as their text, its seed list as `(country, ordinal)` pairs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CupRecord {
    /// `header.comp`.
    pub comp: CompetitionBase,
    /// `header.numRoundsOverride`.
    pub num_rounds_override: i8,
    /// `header.teams`.
    pub teams: i8,
    /// `header.awayGoalsMode`.
    pub away_goals_mode: i8,
    /// `header.subsAndPointsForWin`: substitutes high nibble, a win's points low.
    pub subs_and_points_for_win: i8,
    /// `header.roundStringBase`.
    pub round_string_base: i8,
    /// `roundRuleFlags`.
    pub round_rule_flags: Vec<i8>,
    /// `name`: each name's text, `None` for a null pointer.
    pub names: Vec<Option<Vec<u8>>>,
    /// `teamSeedList`: `(country, ordinal)`, as many as the record lists.
    pub team_seed_list: Vec<(u8, u8)>,
}

/// A world's national or league cup (include/world_cups.h `WorldCup`): its country, its slot
/// and its record. Its draw's other fields join with the M5 unit that reads them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldCupEntry {
    /// `country`: its country's number.
    pub country: u8,
    /// `slot`: 1 the national cup, 2 the league cup.
    pub slot: u8,
    /// `record`, its seed list the cup's `n` clubs: a list past the record's 32 continues
    /// after it.
    pub record: CupRecord,
    /// `ties`: round 1's real ties (the byes after them).
    pub ties: u8,
    /// `europe`: its winner takes the country's league-cup European place.
    pub europe: u8,
    /// `rounds`: the rounds of the first season's real draw.
    pub rounds: u8,
    /// `flips`: each later round's ties played the other way round (bit `k`), `rounds - 1` of
    /// them (none for a null array).
    pub flips: Vec<u16>,
    /// `quota`: each of its `groups` divisions' (its division, its clubs, their byes).
    pub quotas: Vec<[u8; 3]>,
    /// `order1`: round 1's ties' places in the bracket, `n - ties` of them, none for a null
    /// array.
    pub order1: Option<Vec<u8>>,
    /// `numbered`, `firstRound`: its rounds named by number, from that round.
    pub numbered: (u8, u8),
}

/// A country's entry in upstream's `_countriesTable` (src/strings_data.c): its continent's
/// code, its name and its adjective, as their bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountryEntry {
    /// Its continent's code (upstream `_countriesTable[n][0]`: 0 Europe, 1 North America, 2
    /// South America, 3 Asia, 4 Oceania, 5 Africa).
    pub continent: u8,
    /// Its name (`ALBANIA`).
    pub name: Vec<u8>,
    /// Its adjective (`ALBANIAN`).
    pub adjective: Vec<u8>,
}

/// A compiled string: its symbol's name, when upstream's `_stringSymbols` lists it
/// (src/string_symbols.c), and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledString {
    /// Its symbol's name (`_aDiyLeague`), `None` when it is not listed.
    pub symbol: Option<String>,
    /// Its bytes, up to its NUL.
    pub text: Vec<u8>,
}

/// The names a league, a cup and a tournament fall back on (src/diy_competition.c): the one
/// each one's reset writes first, each division's when a league's record names none, and a
/// cup's and a tournament's when its record names none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultNames {
    /// A league's reset's (`DIY_InitCompetitionDefaults`: `_aDiyLeague`).
    pub league_reset: CompiledString,
    /// A cup's reset's (`InitDIYCup`: `_aDiyCup`).
    pub cup_reset: CompiledString,
    /// A tournament's reset's (`InitDIYTournament`: `_aDiyTournament`).
    pub tournament_reset: CompiledString,
    /// Each division's, by index (`_divisionStringTable`).
    pub divisions: Vec<CompiledString>,
    /// A cup's (`InitDIYCupFromRecord`: `_aCup_0`).
    pub cup: CompiledString,
    /// A tournament's (`InitDIYLeagueFromRecord`: `_aLeague_1`).
    pub tournament: CompiledString,
    /// A cup's rounds', by index (`_cupRoundStringTable`).
    pub cup_rounds: Vec<CompiledString>,
}

/// A record one of upstream's lists names: its compId, and whether the list names a career's
/// copy of it (`_careerContests`) rather than the record itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListedRecord {
    /// Its `compId`.
    pub comp_id: u8,
    /// Whether it is the career's copy.
    pub copy: bool,
}

/// Upstream's lists of records that set a competition's class (src/swos_amiga_ptr_imports.c).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompetitionLists {
    /// The national teams' competitions, whose names take no country
    /// (`_nationalTeamCompetitionsAndQualifications1`).
    pub national_teams: Vec<ListedRecord>,
    /// The contests whose suspensions are the continental track's
    /// (`_europeanCupsandNationalTeamCompetitionsAndQualifications`).
    pub continental: Vec<ListedRecord>,
}

/// A national team's record as upstream compiles it (`_nationalTeams`' six bytes): its team
/// number, its nationality, its clubs' team file, its skill.
pub type CompiledNationalTeam = (u16, u8, u8, u16);

/// A national coach's seasons as upstream compiles them (src/swos_data_bulk_imports.c,
/// src/swos_amiga_data_imports.c, src/competition_data.c, src/swos_amiga_ptr_imports.c).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledNational {
    /// The national teams' records (`_nationalTeams`: the original's 144).
    pub records: Vec<CompiledNationalTeam>,
    /// Those the job offers count (`_numNationalTeams`).
    pub counted: u16,
    /// Those a national job is drawn among (`_nat_teams_rand_limit1`).
    pub job_offer_pick: u16,
    /// Those the friendlies' teams are drawn among (`_natTeamsRandLimit2`).
    pub drawn: u16,
    /// The career manager's nationalities (`_nationalityOrdinalsArray`, up to its OTHER, 255).
    pub nationalities: Vec<u8>,
    /// The seasons national teams hire in: file 0x50's, the others'
    /// (`_nationalSelectorSeasonMaskA`, `…B`).
    pub hiring: (u32, u32),
    /// The regions' competitions' lists, as the save's ids of the career contests (Europe's
    /// eight in `setCupPickList_Europe`'s order, then South America's, Africa's, Asia's, North
    /// America's and Oceania's six each in `setCupPickListCommon`'s).
    pub picks: Vec<[i32; 5]>,
    /// The World Cup's qualifying groups, as the save's ids.
    pub world_groups: [i32; 8],
    /// The European Championship's qualifying groups, as the save's ids.
    pub championship_groups: [i32; 8],
    /// Each region's season kinds by the season, by the regions' files from 0x50
    /// (`_careerTeamFlagsByRegionTable`).
    pub kinds: Vec<Vec<u8>>,
    /// Each cycle's World Cup's qualifying team and championship's
    /// (`_seasonCycleNationalFlagsA`, `…B`).
    pub cycles: Vec<(i16, u16)>,
    /// The tours' names, by the regions' files from 0x50 (`_tourStringTable`).
    pub tours: [String; 6],
}

/// A national coach's seasons as upstream compiles them.
///
/// # Errors
///
/// [`Unavailable`] without the checkout.
pub fn national() -> Result<CompiledNational, Unavailable> {
    #[cfg(not(oracle_unavailable))]
    {
        let _held = crate::Oracle::lock();
        Ok(crate::ffi::tables::national())
    }
    #[cfg(oracle_unavailable)]
    {
        Err(Unavailable)
    }
}

/// The entry of country `number` in `_countriesTable`, if it has one.
///
/// # Errors
///
/// [`Unavailable`] without the checkout.
pub fn country(number: u8) -> Result<Option<CountryEntry>, Unavailable> {
    #[cfg(not(oracle_unavailable))]
    {
        let _held = crate::Oracle::lock();
        Ok(crate::ffi::tables::country(usize::from(number)))
    }
    #[cfg(oracle_unavailable)]
    {
        let _ = number;
        Err(Unavailable)
    }
}

/// Each team file's first global team number (`_teamsCountryNumbers`,
/// src/swos_amiga_data_imports.c): 256 numbers, by file number.
///
/// # Errors
///
/// [`Unavailable`] without the checkout.
pub fn team_file_bases() -> Result<Vec<u16>, Unavailable> {
    #[cfg(not(oracle_unavailable))]
    {
        let _held = crate::Oracle::lock();
        Ok(crate::ffi::tables::team_file_bases().to_vec())
    }
    #[cfg(oracle_unavailable)]
    {
        Err(Unavailable)
    }
}

/// The countries of the season end, in its order (`_careerCompetitionIdRemapTable`,
/// src/competition_data.c), without its end byte.
///
/// # Errors
///
/// [`Unavailable`] without the checkout.
pub fn season_countries() -> Result<Vec<u8>, Unavailable> {
    #[cfg(not(oracle_unavailable))]
    {
        let _held = crate::Oracle::lock();
        Ok(crate::ffi::tables::season_countries())
    }
    #[cfg(oracle_unavailable)]
    {
        Err(Unavailable)
    }
}

/// A cup's seed groups: each group's countries in their order, how many are taken.
pub type SeedGroups = Vec<(Vec<u8>, u16)>;

/// The European cups' seed groups as upstream compiles them (src/swos_amiga_ptr_imports.c
/// `_euroCupQualGroupSeedLists_4_6_11`, `_euroCupQualGroupSeedListsReduced_4_6_11`,
/// `_euroCupQualGroupSeedBuckets_15_18_22`): each cup's groups, each its countries in their
/// order and how many are taken.
///
/// # Errors
///
/// [`Unavailable`] without the checkout.
pub fn european_seeds() -> Result<[SeedGroups; 3], Unavailable> {
    #[cfg(not(oracle_unavailable))]
    {
        let _held = crate::Oracle::lock();
        Ok(crate::ffi::career::european_seeds())
    }
    #[cfg(oracle_unavailable)]
    {
        Err(Unavailable)
    }
}

/// The original's round robins of 2 to 24 clubs (src/fixture_data.c, through
/// `_fixtureSchedulePtrTable`), each with whether it plays real rounds.
///
/// # Errors
///
/// [`Unavailable`] without the checkout.
pub fn fixture_schedules() -> Result<Vec<FixtureSchedule>, Unavailable> {
    #[cfg(not(oracle_unavailable))]
    {
        let _held = crate::Oracle::lock();
        Ok(crate::ffi::tables::original_schedules())
    }
    #[cfg(oracle_unavailable)]
    {
        Err(Unavailable)
    }
}

/// The bytes of `_euroChampFixtureData` (src/swos_data_bulk_imports.c): the European
/// Championships' group pairs first (diy_competition.c `getCurrentFixtureTeamPtrs`), then data
/// that is no pair.
///
/// # Errors
///
/// [`Unavailable`] without the checkout.
pub fn euro_championship_fixtures() -> Result<Vec<u8>, Unavailable> {
    #[cfg(not(oracle_unavailable))]
    {
        let _held = crate::Oracle::lock();
        Ok(crate::ffi::tables::euro_championship_fixtures())
    }
    #[cfg(oracle_unavailable)]
    {
        Err(Unavailable)
    }
}

/// The draws' tables, as compiled: the own draws' (src/swos_data_bulk_imports.c), by which
/// diy_competition.c's `buildCompSpecificTeamList` (the World Cup's) and
/// `buildCompSpecificTeamShuffle` (the European Championships') draw a later stage, and the
/// divisions' weights (src/competition_data.c) by which career_teams.c draws a career's cup's and
/// tournament's clubs from a team file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawTables {
    /// `_diyShuffleOrder8Teams`: the European Championships' eight.
    pub order_8: Vec<u8>,
    /// `_diyShuffleOrder4Teams`: the European Championships' four.
    pub order_4: Vec<u8>,
    /// `_diyTournamentShuffleOrder8`: the World Cup's eight.
    pub tournament_order_8: Vec<u8>,
    /// `_diyGroupPatternLookup`: each pattern's groups' bits and its four's order, five bytes
    /// a pattern, ended by a byte below 0.
    pub group_patterns: Vec<u8>,
    /// `_diyLeagueTeamShuffleMap`: the World Cup's sixteen, each a place before or (below 0)
    /// the next of a pattern's order.
    pub best_placed_map: Vec<i8>,
    /// `_careerRegionPickWeightsTable`: a cup's divisions' weights.
    pub cup_weights: [u8; REGION_WEIGHTS],
    /// `_careerRegionPickWeightsTable2`: a tournament's.
    pub tournament_weights: [u8; REGION_WEIGHTS],
}

/// The entries of a divisions' weights' table (`_careerRegionPickWeightsTable[32]`).
pub const REGION_WEIGHTS: usize = 32;

/// The draws' tables.
///
/// # Errors
///
/// [`Unavailable`] without the checkout.
pub fn draw_tables() -> Result<DrawTables, Unavailable> {
    #[cfg(not(oracle_unavailable))]
    {
        let _held = crate::Oracle::lock();
        Ok(crate::ffi::tables::draw_tables())
    }
    #[cfg(oracle_unavailable)]
    {
        Err(Unavailable)
    }
}

/// Every compiled string upstream lists by name (`_stringSymbols`, src/string_symbols.c), in
/// its order: its symbol's name and its text.
///
/// # Errors
///
/// [`Unavailable`] without the checkout.
pub fn string_symbols() -> Result<Vec<(String, Vec<u8>)>, Unavailable> {
    #[cfg(not(oracle_unavailable))]
    {
        let _held = crate::Oracle::lock();
        Ok(crate::ffi::tables::string_symbols())
    }
    #[cfg(oracle_unavailable)]
    {
        Err(Unavailable)
    }
}

/// The names a league, a cup and a tournament fall back on: the resets', each division's, a
/// cup's and a tournament's.
///
/// # Errors
///
/// [`Unavailable`] without the checkout.
pub fn default_names() -> Result<DefaultNames, Unavailable> {
    #[cfg(not(oracle_unavailable))]
    {
        let _held = crate::Oracle::lock();
        Ok(crate::ffi::tables::default_names())
    }
    #[cfg(oracle_unavailable)]
    {
        Err(Unavailable)
    }
}

/// Upstream's lists of the national teams' competitions and of the continental suspensions'
/// contests.
///
/// # Errors
///
/// [`Unavailable`] without the checkout.
pub fn competition_lists() -> Result<CompetitionLists, Unavailable> {
    #[cfg(not(oracle_unavailable))]
    {
        let _held = crate::Oracle::lock();
        Ok(crate::ffi::tables::competition_lists())
    }
    #[cfg(oracle_unavailable)]
    {
        Err(Unavailable)
    }
}

/// World 2026-27's baked install, run once a process and remembered: it writes 96/97's tables
/// for good, so afterwards the oracle serves nothing else in this process ([`crate::Oracle`]
/// panics), and a process that needs both runs them apart (a test file of its own).
///
/// # Errors
///
/// [`InstallError`] without the checkout, or when upstream halts.
pub fn world_2627() -> Result<BakedWorld, InstallError> {
    #[cfg(not(oracle_unavailable))]
    {
        static BAKED: Installed = std::sync::OnceLock::new();
        installed(&BAKED, crate::ffi::tables::install_world_2627)
    }
    #[cfg(oracle_unavailable)]
    {
        Err(InstallError::Unavailable(Unavailable))
    }
}

/// Europe 1984-85's baked install (upstream src/world_data_8485.c), then its cups' and its
/// national competitions' (src/world_cups.c `WorldCups_Install`, src/world_nationals.c
/// `WorldNationals_Install`), run once a process and remembered, as [`world_2627`]: a process
/// runs one world's ([`crate::Oracle::lock_installed`] plays it).
///
/// # Errors
///
/// [`InstallError`] without the checkout, when upstream halts, or when the world has tables
/// the reading does not read.
pub fn world_8485() -> Result<BakedWorld, InstallError> {
    #[cfg(not(oracle_unavailable))]
    {
        static BAKED: Installed = std::sync::OnceLock::new();
        installed(&BAKED, crate::ffi::classic_world::install_world_8485)
    }
    #[cfg(oracle_unavailable)]
    {
        Err(InstallError::Unavailable(Unavailable))
    }
}

/// A world's install, remembered.
#[cfg(not(oracle_unavailable))]
type Installed = std::sync::OnceLock<Result<BakedWorld, InstallError>>;

/// The world `install` installs, run once a process and remembered in `baked` (a second
/// world's panics: [`crate::Oracle::lock`]).
#[cfg(not(oracle_unavailable))]
fn installed(
    baked: &Installed,
    install: fn() -> Result<BakedWorld, InstallError>,
) -> Result<BakedWorld, InstallError> {
    baked
        .get_or_init(|| {
            let _held = crate::Oracle::lock();
            let baked = install();
            crate::oracle::mark_world_installed();
            baked
        })
        .clone()
}
