//! The world's rules (`rules/`, docs/WORLD_INVENTORY.md §4) that core reads so far: its
//! calendar, its countries' continents and adjectives, how its clubs are numbered, its season
//! end's countries, its fixture behaviours, its texts and its classes of competition. Each is
//! checked against the world's countries.

use std::collections::BTreeMap;

use openswos_common::{TeamFileNumber, TeamId};
use openswos_competitions_json_resource::{Continent, SymbolId};
use openswos_world_package_resource::RULES_FOLDER;
use openswos_world_rules_resource::{
    Calendar, CompetitionClasses, CountryDetails, Draws, Finance, Fixtures, GuestFile,
    LeagueGroups, LeaguePhases, LeaguePlayoffs, LeagueSplits, NationalCups, Rules, RulesFile,
    Season, SeasonEnd, SecondFile, Strings, TeamFiles, TeamPools, UefaSeeds,
};

use super::competitions::competition_ref;
use super::countries::Countries;
use super::ids::Ids;
use super::tables::CareerContest;
use super::texts::bytes;
use crate::validation::{Field, Location, Problem, Problems};

/// The team files a world numbers its clubs over: one a file number.
pub const TEAM_FILES: usize = 256;

/// How the world numbers its clubs across its team files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamNumbering {
    /// Each team file's first global team number, by file number, never going down.
    bases: [u16; TEAM_FILES],
    /// The countries over two team files.
    pub second_files: Vec<SecondFile>,
    /// Whether players keep their own squad numbers.
    pub squad_numbers: bool,
    /// Whether a career's save names the national teams' files' sizes.
    pub national_files: bool,
    /// The team files of numbers no country has, each its roster.
    pub guest_files: Vec<GuestFile>,
}

impl TeamNumbering {
    /// The first global team number of team file `file`.
    #[must_use]
    pub fn base(&self, file: TeamFileNumber) -> u16 {
        self.bases[usize::from(file.0)]
    }

    /// The global team number of `team`: its file's base plus its place in the file
    /// (upstream `SetTeamGlobalNumbers`). Faithful to the original: it wraps as a 16-bit
    /// word.
    #[must_use]
    pub fn global_number(&self, team: TeamId) -> u16 {
        self.base(team.file).wrapping_add(u16::from(team.ordinal.0))
    }

    /// The second team file of `country`, none for a country of one (upstream
    /// `World_SecondFile`: the first listed).
    #[must_use]
    pub fn second_file(&self, country: TeamFileNumber) -> Option<TeamFileNumber> {
        self.second_files
            .iter()
            .find(|second| second.country == country)
            .map(|second| second.file)
    }

    /// The roster of team file `file` of no country (a guest file's, upstream
    /// `World_CountryTeamFile`), none for another.
    #[must_use]
    pub fn guest_roster(&self, file: TeamFileNumber) -> Option<&str> {
        self.guest_files
            .iter()
            .find(|guest| guest.number == file)
            .map(|guest| guest.roster.as_str())
    }

    /// The country of team file `file`: a second file's its country's, else its own (upstream
    /// `World_FileCountry`).
    #[must_use]
    pub fn file_country(&self, file: TeamFileNumber) -> TeamFileNumber {
        self.second_files
            .iter()
            .find(|second| second.file == file)
            .map_or(file, |second| second.country)
    }

    /// The slot of `team` in its country (upstream `World_Slot`): its ordinal, 256 past it in a
    /// second file.
    #[must_use]
    pub fn slot(&self, team: TeamId) -> u16 {
        let ordinal = u16::from(team.ordinal.0);
        if self.file_country(team.file) == team.file {
            ordinal
        } else {
            SECOND_FILE_SLOTS + ordinal
        }
    }

    /// The team word of `country`'s slot `slot` (upstream `World_SlotTeam`): past 256 its second
    /// file's, else its own file's (a slot past 256 of a country of one file its low byte).
    #[must_use]
    pub fn slot_team(&self, country: TeamFileNumber, slot: u16) -> u16 {
        let second = (slot >= SECOND_FILE_SLOTS)
            .then(|| self.second_file(country))
            .flatten();
        match second {
            Some(file) => u16::from(file.0) << u8::BITS | slot.wrapping_sub(SECOND_FILE_SLOTS),
            None => u16::from(country.0) << u8::BITS | (slot & LOW_BYTE),
        }
    }

    /// A numbering of every file from 0 with `second_files`, for tests.
    #[cfg(test)]
    pub(crate) fn of_second_files(second_files: Vec<SecondFile>) -> Self {
        Self {
            bases: [0; TEAM_FILES],
            second_files,
            squad_numbers: false,
            national_files: false,
            guest_files: Vec::new(),
        }
    }

    /// Team file `file`'s first global team number set to `base`, for tests.
    #[cfg(test)]
    pub(crate) fn set_base(&mut self, file: TeamFileNumber, base: u16) {
        self.bases[usize::from(file.0)] = base;
    }
}

/// The slots of a country's own file, before its second file's (upstream `World_Slot`,
/// src/team_pool.c's 256: an ordinal is a byte).
pub const SECOND_FILE_SLOTS: u16 = 256;

/// A word's low byte.
const LOW_BYTE: u16 = 0xFF;

/// The rules files core reads, or `None` when a required one is missing (each reported).
pub(crate) struct RulesFiles<'a> {
    /// `calendar.json`.
    pub(crate) calendar: &'a Calendar,
    /// `country_details.json`.
    pub(crate) country_details: &'a CountryDetails,
    /// `team_files.json`.
    pub(crate) team_files: &'a TeamFiles,
    /// `season.json`.
    pub(crate) season: &'a Season,
    /// `fixtures.json`.
    pub(crate) fixtures: &'a Fixtures,
    /// `strings.json`.
    pub(crate) strings: &'a Strings,
    /// `competition_classes.json`.
    pub(crate) competition_classes: &'a CompetitionClasses,
    /// `draws.json`.
    pub(crate) draws: &'a Draws,
    /// `league_splits.json` (optional).
    pub(crate) league_splits: Option<&'a LeagueSplits>,
    /// `league_playoffs.json` (optional).
    pub(crate) league_playoffs: Option<&'a LeaguePlayoffs>,
    /// `league_groups.json` (optional).
    pub(crate) league_groups: Option<&'a LeagueGroups>,
    /// `team_pools.json` (optional).
    pub(crate) team_pools: Option<&'a TeamPools>,
    /// `league_phases.json` (optional).
    pub(crate) league_phases: Option<&'a LeaguePhases>,
    /// `national_cups.json` (optional).
    pub(crate) national_cups: Option<&'a NationalCups>,
    /// `uefa_seeds.json` (optional).
    pub(crate) uefa_seeds: Option<&'a UefaSeeds>,
}

/// The path of a rules file.
pub(super) fn path<T: RulesFile>() -> String {
    format!("{RULES_FOLDER}/{}", T::FILE_NAME)
}

/// Where a field of a rules file is.
pub(super) fn at<T: RulesFile>(field: &Field) -> Location {
    Location::field(&path::<T>(), field)
}

/// `file`, reporting it missing when it is `None`.
fn required<'a, T: RulesFile>(file: Option<&'a T>, problems: &mut Problems) -> Option<&'a T> {
    if file.is_none() {
        problems.push(Location::file(&path::<T>()), Problem::MissingFile);
    }
    file
}

/// The rules files of `rules`, or `None` when a required one is missing.
pub(crate) fn pick<'a>(rules: &'a Rules, problems: &mut Problems) -> Option<RulesFiles<'a>> {
    let calendar = required(rules.calendar.as_ref(), problems);
    let country_details = required(rules.country_details.as_ref(), problems);
    let team_files = required(rules.team_files.as_ref(), problems);
    let season = required(rules.season.as_ref(), problems);
    let fixtures = required(rules.fixtures.as_ref(), problems);
    let strings = required(rules.strings.as_ref(), problems);
    let competition_classes = required(rules.competition_classes.as_ref(), problems);
    let draws = required(rules.draws.as_ref(), problems);
    Some(RulesFiles {
        calendar: calendar?,
        country_details: country_details?,
        team_files: team_files?,
        season: season?,
        fixtures: fixtures?,
        strings: strings?,
        competition_classes: competition_classes?,
        draws: draws?,
        league_splits: rules.league_splits.as_ref(),
        league_playoffs: rules.league_playoffs.as_ref(),
        league_groups: rules.league_groups.as_ref(),
        team_pools: rules.team_pools.as_ref(),
        league_phases: rules.league_phases.as_ref(),
        national_cups: rules.national_cups.as_ref(),
        uefa_seeds: rules.uefa_seeds.as_ref(),
    })
}

/// What the world knows of a country beyond its competitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Details {
    /// Its continent.
    pub(crate) continent: Continent,
    /// Its adjective, a byte a character.
    pub(crate) adjective: Vec<u8>,
}

/// Each country's details: one entry for each country of the world, and none for another
/// number; each adjective a byte a character.
pub(crate) fn country_details(
    details: &CountryDetails,
    countries: &Countries,
    problems: &mut Problems,
) -> Option<BTreeMap<TeamFileNumber, Details>> {
    let field = Field::key("countries");
    let mut checked = BTreeMap::new();
    let mut listed_at = BTreeMap::new();
    let mut valid = true;
    for (index, detail) in details.countries.iter().enumerate() {
        let entry = field.index(index);
        let location = at::<CountryDetails>(&entry.then("number"));
        let adjective = bytes(&detail.adjective).map_err(|problem| {
            problems.push(at::<CountryDetails>(&entry.then("adjective")), problem);
        });
        if countries.get(detail.number).is_none() {
            problems.push(location, Problem::UnknownCountry(detail.number));
            valid = false;
        } else if let Some(first) = listed_at.insert(detail.number, location.clone()) {
            problems.push(
                location,
                Problem::RepeatedCountry {
                    number: detail.number,
                    first,
                },
            );
            valid = false;
        } else if let Ok(adjective) = adjective {
            let continent = detail.continent;
            checked.insert(
                detail.number,
                Details {
                    continent,
                    adjective,
                },
            );
        } else {
            valid = false;
        }
    }
    for country in countries.iter() {
        if !listed_at.contains_key(&country.number) {
            problems.push(
                at::<CountryDetails>(&field),
                Problem::NoCountryDetails(country.number),
            );
            valid = false;
        }
    }
    valid.then_some(checked)
}

/// How the world numbers its clubs: 256 bases never going down, second files of countries
/// numbered as no country is.
pub(crate) fn team_numbering(
    files: &TeamFiles,
    countries: &Countries,
    problems: &mut Problems,
) -> Option<TeamNumbering> {
    let mut valid = true;
    let bases_field = Field::key("bases");
    let bases: Option<[u16; TEAM_FILES]> = files.bases.as_slice().try_into().ok();
    if bases.is_none() {
        problems.push(
            at::<TeamFiles>(&bases_field),
            Problem::WrongCount {
                expected: TEAM_FILES,
                found: files.bases.len(),
            },
        );
        valid = false;
    }
    for (index, pair) in files.bases.windows(2).enumerate() {
        if let &[previous, value] = pair
            && value < previous
        {
            problems.push(
                at::<TeamFiles>(&bases_field.index(index + 1)),
                Problem::Descending { value, previous },
            );
            valid = false;
        }
    }
    let second_field = Field::key("second_files");
    for (index, second) in files.second_files.iter().enumerate() {
        let entry = second_field.index(index);
        if countries.get(second.country).is_none() {
            problems.push(
                at::<TeamFiles>(&entry.then("country")),
                Problem::UnknownCountry(second.country),
            );
            valid = false;
        }
        if countries.get(second.file).is_some() {
            problems.push(
                at::<TeamFiles>(&entry.then("file")),
                Problem::FileTaken(second.file),
            );
            valid = false;
        }
    }
    let guest_field = Field::key("guest_files");
    for (index, guest) in files.guest_files.iter().enumerate() {
        if countries.get(guest.number).is_some() {
            problems.push(
                at::<TeamFiles>(&guest_field.index(index).then("number")),
                Problem::FileTaken(guest.number),
            );
            valid = false;
        }
    }
    let bases = bases.filter(|_| valid)?;
    Some(TeamNumbering {
        bases,
        second_files: files.second_files.clone(),
        squad_numbers: files.squad_numbers,
        national_files: files.national_files,
        guest_files: files.guest_files.clone(),
    })
}

/// A world's club money (none for none): a level's TV money at least, the euros divided by a
/// number not 0; `None` (each fault reported) when it is not valid.
pub(crate) fn finance(file: Option<&Finance>, problems: &mut Problems) -> Option<Option<Finance>> {
    let Some(file) = file else {
        return Some(None);
    };
    let mut valid = true;
    if file.tv_base.is_empty() {
        problems.push(at::<Finance>(&Field::key("tv_base")), Problem::NoTvBase);
        valid = false;
    }
    if file.euros_per_unit == 0 {
        problems.push(
            at::<Finance>(&Field::key("euros_per_unit")),
            Problem::NoEuroUnit,
        );
        valid = false;
    }
    valid.then(|| Some(file.clone()))
}

/// The season end's countries: each a country of the world, each once.
pub(crate) fn season_end(
    season: &Season,
    countries: &Countries,
    problems: &mut Problems,
) -> Option<SeasonEnd> {
    let field = Field::key("end").then("countries");
    let mut listed_at = BTreeMap::new();
    let mut valid = true;
    for (index, &number) in season.end.countries.iter().enumerate() {
        let location = at::<Season>(&field.index(index));
        if countries.get(number).is_none() {
            problems.push(location, Problem::UnknownCountry(number));
            valid = false;
        } else if let Some(first) = listed_at.insert(number, location.clone()) {
            problems.push(location, Problem::RepeatedCountry { number, first });
            valid = false;
        }
    }
    valid.then(|| season.end.clone())
}

/// The career's counts of copies' teams (the save's `comp_copy_dynamic`).
const CAREER_COUNTS: u8 = 2;

/// Competition `id` checked a career contest's of `career`, at `field`.
fn career_contest(
    id: &SymbolId,
    (ids, career): (&Ids, &[CareerContest]),
    field: &Field,
    problems: &mut Problems,
) {
    let played = competition_ref(ids, id).is_some_and(|competition| {
        career
            .iter()
            .any(|contest| contest.competition == Some(competition))
    });
    if !played {
        problems.push(at::<Season>(field), Problem::NotCareerContest(id.clone()));
    }
}

/// The season end's competitions checked against the career index `career` (each the Copa's,
/// a European cup's, a finals' and their qualifiers' a career contest's competition), its seed
/// groups' countries against `countries`, a qualifier's count against the career's.
pub(crate) fn season_contests(
    end: &SeasonEnd,
    (ids, career, countries): (&Ids, &[CareerContest], &Countries),
    problems: &mut Problems,
) {
    let end_field = Field::key("end");
    let index = (ids, career);
    if let Some(copa) = &end.copa {
        let field = end_field.then("copa").then("competition");
        career_contest(&copa.competition, index, &field, problems);
    }
    if let Some(european) = &end.european {
        let field = end_field.then("european");
        for (place, cup) in european.cups.iter().enumerate() {
            career_contest(cup, index, &field.then("cups").index(place), problems);
        }
        for (cup, groups) in european.seeds.iter().enumerate() {
            for (group, seeds) in groups.iter().enumerate() {
                let field = field
                    .then("seeds")
                    .index(cup)
                    .index(group)
                    .then("countries");
                for (place, &country) in seeds.countries.iter().enumerate() {
                    if countries.get(country).is_none() {
                        problems.push(
                            at::<Season>(&field.index(place)),
                            Problem::UnknownCountry(country),
                        );
                    }
                }
            }
        }
    }
    for (key, finals) in [
        ("championship", &end.championship),
        ("world_cup", &end.world_cup),
    ] {
        let Some(finals) = finals else {
            continue;
        };
        let field = end_field.then(key);
        career_contest(&finals.finals, index, &field.then("finals"), problems);
        for (place, qualifier) in finals.qualifiers.iter().enumerate() {
            let field = field.then("qualifiers").index(place);
            career_contest(
                &qualifier.competition,
                index,
                &field.then("competition"),
                problems,
            );
            if let Some(counted) = qualifier.counted
                && counted >= CAREER_COUNTS
            {
                problems.push(
                    at::<Season>(&field.then("counted")),
                    Problem::CareerCount(counted),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_common::{Importer, TeamOrdinal};
    use openswos_competitions_json_resource::{CompetitionsFile, CompetitionsJsonFormat};
    use openswos_world_rules_resource::{CountryDetail, REGION_WEIGHTS, RegionWeights};

    use super::*;
    use openswos_world_rules_resource::TrophyClasses;

    /// Albania (0), England (8), listed in a `countries.json`.
    fn countries() -> Countries {
        let document = CompetitionsJsonFormat::import(
            br#"{"type": "countries", "count": 2, "countries": [
                {"number": 0, "name": "ALBANIA", "define": "CN_ALBANIA", "team_file": "teams/ALBANIA.json"},
                {"number": 8, "name": "ENGLAND", "define": "CN_ENGLAND", "team_file": "teams/ENGLAND.json"}
            ]}"#,
        )
        .expect("a countries file");
        let CompetitionsFile::Countries(file) = document.file else {
            panic!("a countries file");
        };
        let mut problems = Problems::default();
        let countries = Countries::build(&file, &mut problems);
        problems.finish(Some(countries)).expect("valid countries")
    }

    fn detail(number: u8, continent: Continent) -> CountryDetail {
        CountryDetail {
            number: TeamFileNumber(number),
            continent,
            adjective: format!("ADJECTIVE {number}"),
        }
    }

    fn checked<T>(check: impl FnOnce(&mut Problems) -> Option<T>) -> Result<T, String> {
        let mut problems = Problems::default();
        let value = check(&mut problems);
        problems
            .finish(value)
            .map_err(|invalid| invalid.to_string())
    }

    fn numbering(bases: Vec<u16>, second_files: Vec<SecondFile>) -> TeamFiles {
        TeamFiles {
            bases,
            second_files,
            squad_numbers: false,
            national_files: false,
            todays_names: None,
            guest_files: Vec::new(),
        }
    }

    #[test]
    fn every_country_has_its_continent_and_adjective() {
        let details = CountryDetails {
            countries: vec![detail(8, Continent::Europe), detail(0, Continent::Asia)],
        };
        let details =
            checked(|problems| country_details(&details, &countries(), problems)).expect("valid");
        assert_eq!(
            details.get(&TeamFileNumber(0)),
            Some(&Details {
                continent: Continent::Asia,
                adjective: b"ADJECTIVE 0".to_vec()
            })
        );
    }

    #[test]
    fn an_adjective_beyond_a_byte_a_character_is_reported() {
        let mut england = detail(8, Continent::Europe);
        england.adjective = "ENGLISH ✓".to_owned();
        let details = CountryDetails {
            countries: vec![detail(0, Continent::Europe), england],
        };
        let error = checked(|problems| country_details(&details, &countries(), problems))
            .expect_err("not a byte");
        assert_eq!(
            error,
            "rules/country_details.json: countries[1].adjective: '✓' is no character of the \
             game's texts (one byte each, not NUL)"
        );
    }

    #[test]
    fn a_country_missing_repeated_or_unknown_is_reported() {
        let details = CountryDetails {
            countries: vec![
                detail(0, Continent::Europe),
                detail(0, Continent::Asia),
                detail(9, Continent::Europe),
            ],
        };
        let error = checked(|problems| country_details(&details, &countries(), problems))
            .expect_err("three problems");
        assert_eq!(
            error,
            "rules/country_details.json: countries[1].number: country 0 is listed again (first \
             at rules/country_details.json: countries[0].number)\n\
             rules/country_details.json: countries[2].number: country 9 is not a country of the \
             world\n\
             rules/country_details.json: countries: country 8 has no entry"
        );
    }

    #[test]
    fn a_club_is_numbered_from_its_files_base() {
        let mut bases = vec![0; TEAM_FILES];
        for (base, index) in bases.iter_mut().zip(0..) {
            *base = index * 10;
        }
        let files = numbering(bases, Vec::new());
        let numbering =
            checked(|problems| team_numbering(&files, &countries(), problems)).expect("valid");
        assert_eq!(numbering.base(TeamFileNumber(8)), 80);
        let team = TeamId {
            file: TeamFileNumber(8),
            ordinal: TeamOrdinal(3),
        };
        assert_eq!(numbering.global_number(team), 83);
    }

    #[test]
    fn bases_must_be_256_never_going_down() {
        let error = checked(|problems| {
            team_numbering(
                &numbering(vec![0, 16, 10], Vec::new()),
                &countries(),
                problems,
            )
        })
        .expect_err("short and going down");
        assert_eq!(
            error,
            "rules/team_files.json: bases: 3 entries, not 256\n\
             rules/team_files.json: bases[2]: 10 is below the one before (16)"
        );
    }

    #[test]
    fn a_second_file_is_a_countrys_on_a_free_number() {
        let files = numbering(
            vec![0; TEAM_FILES],
            vec![
                SecondFile {
                    country: TeamFileNumber(8),
                    file: TeamFileNumber(197),
                },
                SecondFile {
                    country: TeamFileNumber(9),
                    file: TeamFileNumber(0),
                },
            ],
        );
        let error = checked(|problems| team_numbering(&files, &countries(), problems))
            .expect_err("one wrong");
        assert_eq!(
            error,
            "rules/team_files.json: second_files[1].country: country 9 is not a country of the \
             world\n\
             rules/team_files.json: second_files[1].file: file 0 is a country's own"
        );
    }

    #[test]
    fn a_guest_file_is_on_a_number_no_country_has() {
        let guest = |number| GuestFile {
            number: TeamFileNumber(number),
            roster: "GUESTS.json".to_owned(),
        };
        let mut files = numbering(vec![0; TEAM_FILES], Vec::new());
        files.guest_files = vec![guest(187), guest(0)];
        let error = checked(|problems| team_numbering(&files, &countries(), problems))
            .expect_err("one wrong");
        assert_eq!(
            error,
            "rules/team_files.json: guest_files[1].number: file 0 is a country's own"
        );
        files.guest_files.pop();
        let numbering =
            checked(|problems| team_numbering(&files, &countries(), problems)).expect("valid");
        assert_eq!(
            numbering.guest_roster(TeamFileNumber(187)),
            Some("GUESTS.json")
        );
        assert_eq!(numbering.guest_roster(TeamFileNumber(188)), None);
    }

    #[test]
    fn a_second_file_s_clubs_are_its_country_s_slots_past_256() {
        let (england, second) = (TeamFileNumber(8), TeamFileNumber(198));
        let numbering = TeamNumbering::of_second_files(vec![SecondFile {
            country: england,
            file: second,
        }]);
        let team = |file, ordinal| TeamId {
            file,
            ordinal: TeamOrdinal(ordinal),
        };
        assert_eq!(numbering.second_file(england), Some(second));
        assert_eq!(numbering.second_file(TeamFileNumber(0)), None);
        assert_eq!(numbering.file_country(second), england);
        assert_eq!(numbering.file_country(england), england);
        assert_eq!(numbering.slot(team(england, 7)), 7);
        assert_eq!(numbering.slot(team(second, 7)), 263);
        assert_eq!(numbering.slot_team(england, 7), 0x0807);
        assert_eq!(numbering.slot_team(england, 263), 0xC607);
        // A country of one file: a slot past 256 its low byte.
        assert_eq!(numbering.slot_team(TeamFileNumber(0), 263), 0x0007);
    }

    #[test]
    fn the_season_ends_through_countries_of_the_world_once_each() {
        let season = |numbers: &[u8]| Season {
            end: SeasonEnd {
                countries: numbers.iter().copied().map(TeamFileNumber).collect(),
                own_country_first: true,
                copa: None,
                european: None,
                championship: None,
                world_cup: None,
            },
        };
        let end = checked(|problems| season_end(&season(&[8, 0]), &countries(), problems))
            .expect("valid");
        assert_eq!(end.countries, [TeamFileNumber(8), TeamFileNumber(0)]);
        let error = checked(|problems| season_end(&season(&[8, 8, 5]), &countries(), problems))
            .expect_err("repeated and unknown");
        assert_eq!(
            error,
            "rules/season.json: end.countries[1]: country 8 is listed again (first at \
             rules/season.json: end.countries[0])\n\
             rules/season.json: end.countries[2]: country 5 is not a country of the world"
        );
    }

    #[test]
    fn the_rules_files_are_required() {
        let error =
            checked(|problems| pick(&Rules::default(), problems).map(|_| ())).expect_err("nothing");
        assert_eq!(
            error,
            "rules/calendar.json: the file is missing\n\
             rules/country_details.json: the file is missing\n\
             rules/team_files.json: the file is missing\n\
             rules/season.json: the file is missing\n\
             rules/fixtures.json: the file is missing\n\
             rules/strings.json: the file is missing\n\
             rules/competition_classes.json: the file is missing\n\
             rules/draws.json: the file is missing"
        );
        let rules = Rules {
            calendar: Some(Calendar { first_year: 1996 }),
            country_details: Some(CountryDetails {
                countries: Vec::new(),
            }),
            team_files: Some(numbering(Vec::new(), Vec::new())),
            season: Some(Season {
                end: SeasonEnd {
                    countries: Vec::new(),
                    own_country_first: true,
                    copa: None,
                    european: None,
                    championship: None,
                    world_cup: None,
                },
            }),
            fixtures: Some(Fixtures {
                odd_tournament_groups: true,
                schedules: Vec::new(),
                competition_schedules: Vec::new(),
            }),
            strings: Some(Strings {
                symbols: BTreeMap::new(),
                league_reset_name: String::new(),
                cup_reset_name: String::new(),
                tournament_reset_name: String::new(),
                division_names: Vec::new(),
                cup_name: String::new(),
                tournament_name: String::new(),
                cup_round_names: Vec::new(),
            }),
            competition_classes: Some(CompetitionClasses {
                national_teams: Vec::new(),
                continental: Vec::new(),
                promotion_play_offs: Vec::new(),
                advanced_from: Vec::new(),
                appended_contests: Vec::new(),
                trophies: TrophyClasses::default(),
            }),
            draws: Some(Draws {
                own_draws: Vec::new(),
                region_weights: RegionWeights {
                    cup: [0; REGION_WEIGHTS],
                    tournament: [0; REGION_WEIGHTS],
                },
            }),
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
        };
        let picked = checked(|problems| pick(&rules, problems)).expect("picked");
        assert!(picked.fixtures.odd_tournament_groups);
    }
}
