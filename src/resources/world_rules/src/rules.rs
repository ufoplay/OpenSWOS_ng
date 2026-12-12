//! A package's `rules/` files, each read into its type (the ones this crate knows so far).

use thiserror::Error;

use crate::benches::Benches;
use crate::calendar::Calendar;
use crate::competition_classes::CompetitionClasses;
use crate::continental_cups::ContinentalCups;
use crate::corrections::Corrections;
use crate::country_details::CountryDetails;
use crate::cup_clubs::CupClubs;
use crate::draws::Draws;
use crate::europe::Europe;
use crate::european_knockouts::EuropeanKnockouts;
use crate::file::{RulesFile, read, write};
use crate::finance::Finance;
use crate::fixtures::Fixtures;
use crate::league_groups::LeagueGroups;
use crate::league_phases::LeaguePhases;
use crate::league_playoffs::LeaguePlayoffs;
use crate::league_splits::LeagueSplits;
use crate::match_rules::MatchRules;
use crate::national_competitions::NationalCompetitions;
use crate::national_cups::NationalCups;
use crate::national_seasons::NationalSeasons;
use crate::season::Season;
use crate::simulated_cups::SimulatedCups;
use crate::state_championships::StateChampionships;
use crate::strings::Strings;
use crate::super_cups::SuperCups;
use crate::team_files::TeamFiles;
use crate::team_pools::TeamPools;
use crate::transfer_market::TransferMarket;
use crate::uefa_seeds::UefaSeeds;

/// A file of `rules/` this crate reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RulesFileKind {
    /// `calendar.json`.
    Calendar,
    /// `country_details.json`.
    CountryDetails,
    /// `team_files.json`.
    TeamFiles,
    /// `season.json`.
    Season,
    /// `fixtures.json`.
    Fixtures,
    /// `strings.json`.
    Strings,
    /// `competition_classes.json`.
    CompetitionClasses,
    /// `draws.json`.
    Draws,
    /// `league_splits.json`.
    LeagueSplits,
    /// `league_playoffs.json`.
    LeaguePlayoffs,
    /// `league_groups.json`.
    LeagueGroups,
    /// `team_pools.json`.
    TeamPools,
    /// `league_phases.json`.
    LeaguePhases,
    /// `national_cups.json`.
    NationalCups,
    /// `uefa_seeds.json`.
    UefaSeeds,
    /// `national_seasons.json`.
    NationalSeasons,
    /// `europe.json`.
    Europe,
    /// `match_rules.json`.
    MatchRules,
    /// `finance.json`.
    Finance,
    /// `benches.json`.
    Benches,
    /// `simulated_cups.json`.
    SimulatedCups,
    /// `super_cups.json`.
    SuperCups,
    /// `state_championships.json`.
    StateChampionships,
    /// `continental_cups.json`.
    ContinentalCups,
    /// `european_knockouts.json`.
    EuropeanKnockouts,
    /// `national_competitions.json`.
    NationalCompetitions,
    /// `cup_clubs.json`.
    CupClubs,
    /// `transfer_market.json`.
    TransferMarket,
    /// `corrections.json`.
    Corrections,
}

impl RulesFileKind {
    /// Every kind, in the order the files are written.
    pub const ALL: [Self; 29] = [
        Self::Calendar,
        Self::CountryDetails,
        Self::TeamFiles,
        Self::Season,
        Self::Fixtures,
        Self::Strings,
        Self::CompetitionClasses,
        Self::Draws,
        Self::LeagueSplits,
        Self::LeaguePlayoffs,
        Self::LeagueGroups,
        Self::TeamPools,
        Self::LeaguePhases,
        Self::NationalCups,
        Self::UefaSeeds,
        Self::NationalSeasons,
        Self::Europe,
        Self::MatchRules,
        Self::Finance,
        Self::Benches,
        Self::SimulatedCups,
        Self::SuperCups,
        Self::StateChampionships,
        Self::ContinentalCups,
        Self::EuropeanKnockouts,
        Self::NationalCompetitions,
        Self::CupClubs,
        Self::TransferMarket,
        Self::Corrections,
    ];

    /// Its file name in `rules/`.
    #[must_use]
    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Calendar => Calendar::FILE_NAME,
            Self::CountryDetails => CountryDetails::FILE_NAME,
            Self::TeamFiles => TeamFiles::FILE_NAME,
            Self::Season => Season::FILE_NAME,
            Self::Fixtures => Fixtures::FILE_NAME,
            Self::Strings => Strings::FILE_NAME,
            Self::CompetitionClasses => CompetitionClasses::FILE_NAME,
            Self::Draws => Draws::FILE_NAME,
            Self::LeagueSplits => LeagueSplits::FILE_NAME,
            Self::LeaguePlayoffs => LeaguePlayoffs::FILE_NAME,
            Self::LeagueGroups => LeagueGroups::FILE_NAME,
            Self::TeamPools => TeamPools::FILE_NAME,
            Self::LeaguePhases => LeaguePhases::FILE_NAME,
            Self::NationalCups => NationalCups::FILE_NAME,
            Self::UefaSeeds => UefaSeeds::FILE_NAME,
            Self::NationalSeasons => NationalSeasons::FILE_NAME,
            Self::Europe => Europe::FILE_NAME,
            Self::MatchRules => MatchRules::FILE_NAME,
            Self::Finance => Finance::FILE_NAME,
            Self::Benches => Benches::FILE_NAME,
            Self::SimulatedCups => SimulatedCups::FILE_NAME,
            Self::SuperCups => SuperCups::FILE_NAME,
            Self::StateChampionships => StateChampionships::FILE_NAME,
            Self::ContinentalCups => ContinentalCups::FILE_NAME,
            Self::EuropeanKnockouts => EuropeanKnockouts::FILE_NAME,
            Self::NationalCompetitions => NationalCompetitions::FILE_NAME,
            Self::CupClubs => CupClubs::FILE_NAME,
            Self::TransferMarket => TransferMarket::FILE_NAME,
            Self::Corrections => Corrections::FILE_NAME,
        }
    }

    /// The kind whose file is called `name`.
    #[must_use]
    pub fn of(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.file_name() == name)
    }
}

/// A `rules/` file that does not read.
#[derive(Debug, Error)]
#[error("{file}: {source}")]
pub struct RulesError {
    /// The file's name.
    pub file: &'static str,
    /// Why.
    pub source: serde_json::Error,
}

/// A package's `rules/` files: each one it has.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    /// `calendar.json`.
    pub calendar: Option<Calendar>,
    /// `country_details.json`.
    pub country_details: Option<CountryDetails>,
    /// `team_files.json`.
    pub team_files: Option<TeamFiles>,
    /// `season.json`.
    pub season: Option<Season>,
    /// `fixtures.json`.
    pub fixtures: Option<Fixtures>,
    /// `strings.json`.
    pub strings: Option<Strings>,
    /// `competition_classes.json`.
    pub competition_classes: Option<CompetitionClasses>,
    /// `draws.json`.
    pub draws: Option<Draws>,
    /// `league_splits.json` (optional: none, no split).
    pub league_splits: Option<LeagueSplits>,
    /// `league_playoffs.json` (optional: none, the original's play-offs).
    pub league_playoffs: Option<LeaguePlayoffs>,
    /// `league_groups.json` (optional: none, no parallel groups).
    pub league_groups: Option<LeagueGroups>,
    /// `team_pools.json` (optional: none, no pool).
    pub team_pools: Option<TeamPools>,
    /// `league_phases.json` (optional: none, no league phase).
    pub league_phases: Option<LeaguePhases>,
    /// `national_cups.json` (optional: none, the cups' records as they are).
    pub national_cups: Option<NationalCups>,
    /// `uefa_seeds.json` (optional: none, no coefficients).
    pub uefa_seeds: Option<UefaSeeds>,
    /// `national_seasons.json` (optional: none, no national coach's seasons).
    pub national_seasons: Option<NationalSeasons>,
    /// `europe.json` (optional: none, no first season's files).
    pub europe: Option<Europe>,
    /// `match_rules.json` (optional: none, the original game's matches).
    pub match_rules: Option<MatchRules>,
    /// `finance.json` (optional: none, the original game's money).
    pub finance: Option<Finance>,
    /// `benches.json` (optional: none, the game's benches).
    pub benches: Option<Benches>,
    /// `simulated_cups.json` (optional: none, no cup of the world's own simulated).
    pub simulated_cups: Option<SimulatedCups>,
    /// `super_cups.json` (optional: none, no Super Cup).
    pub super_cups: Option<SuperCups>,
    /// `state_championships.json` (optional: none, no state championship).
    pub state_championships: Option<StateChampionships>,
    /// `continental_cups.json` (optional: none, no other confederation's club cup).
    pub continental_cups: Option<ContinentalCups>,
    /// `european_knockouts.json` (optional: none, the original's European qualification).
    pub european_knockouts: Option<EuropeanKnockouts>,
    /// `national_competitions.json` (optional: none, the game's own national competitions).
    pub national_competitions: Option<NationalCompetitions>,
    /// `cup_clubs.json` (optional: none, a country without groups plays its cups' lists).
    pub cup_clubs: Option<CupClubs>,
    /// `transfer_market.json` (optional: none, the original's bids).
    pub transfer_market: Option<TransferMarket>,
    /// `corrections.json` (optional: none, the competitions as their files give them).
    pub corrections: Option<Corrections>,
}

impl Rules {
    /// Reads `bytes` as the file of `kind`, in its place.
    ///
    /// # Errors
    ///
    /// When the bytes are not the file's JSON.
    pub fn read(&mut self, kind: RulesFileKind, bytes: &[u8]) -> Result<(), RulesError> {
        let error = |source| RulesError {
            file: kind.file_name(),
            source,
        };
        match kind {
            RulesFileKind::Calendar => self.calendar = Some(read(bytes).map_err(error)?),
            RulesFileKind::CountryDetails => {
                self.country_details = Some(read(bytes).map_err(error)?);
            }
            RulesFileKind::TeamFiles => self.team_files = Some(read(bytes).map_err(error)?),
            RulesFileKind::Season => self.season = Some(read(bytes).map_err(error)?),
            RulesFileKind::Fixtures => self.fixtures = Some(read(bytes).map_err(error)?),
            RulesFileKind::Strings => self.strings = Some(read(bytes).map_err(error)?),
            RulesFileKind::CompetitionClasses => {
                self.competition_classes = Some(read(bytes).map_err(error)?);
            }
            RulesFileKind::Draws => self.draws = Some(read(bytes).map_err(error)?),
            RulesFileKind::LeagueSplits => {
                self.league_splits = Some(read(bytes).map_err(error)?);
            }
            RulesFileKind::LeaguePlayoffs => {
                self.league_playoffs = Some(read(bytes).map_err(error)?);
            }
            RulesFileKind::LeagueGroups => {
                self.league_groups = Some(read(bytes).map_err(error)?);
            }
            RulesFileKind::TeamPools => self.team_pools = Some(read(bytes).map_err(error)?),
            RulesFileKind::LeaguePhases => {
                self.league_phases = Some(read(bytes).map_err(error)?);
            }
            RulesFileKind::NationalCups => {
                self.national_cups = Some(read(bytes).map_err(error)?);
            }
            RulesFileKind::UefaSeeds => self.uefa_seeds = Some(read(bytes).map_err(error)?),
            RulesFileKind::NationalSeasons => {
                self.national_seasons = Some(read(bytes).map_err(error)?);
            }
            RulesFileKind::Europe => self.europe = Some(read(bytes).map_err(error)?),
            RulesFileKind::MatchRules => self.match_rules = Some(read(bytes).map_err(error)?),
            RulesFileKind::Finance => self.finance = Some(read(bytes).map_err(error)?),
            RulesFileKind::Benches => self.benches = Some(read(bytes).map_err(error)?),
            RulesFileKind::SimulatedCups => {
                self.simulated_cups = Some(read(bytes).map_err(error)?);
            }
            RulesFileKind::SuperCups => {
                self.super_cups = Some(read(bytes).map_err(error)?);
            }
            RulesFileKind::StateChampionships => {
                self.state_championships = Some(read(bytes).map_err(error)?);
            }
            RulesFileKind::ContinentalCups => {
                self.continental_cups = Some(read(bytes).map_err(error)?);
            }
            RulesFileKind::EuropeanKnockouts => {
                self.european_knockouts = Some(read(bytes).map_err(error)?);
            }
            RulesFileKind::NationalCompetitions => {
                self.national_competitions = Some(read(bytes).map_err(error)?);
            }
            RulesFileKind::CupClubs => self.cup_clubs = Some(read(bytes).map_err(error)?),
            RulesFileKind::TransferMarket => {
                self.transfer_market = Some(read(bytes).map_err(error)?);
            }
            RulesFileKind::Corrections => self.corrections = Some(read(bytes).map_err(error)?),
        }
        Ok(())
    }

    /// Each file it has, written, by name, in [`RulesFileKind::ALL`]'s order.
    #[must_use]
    pub fn files(&self) -> Vec<(&'static str, Vec<u8>)> {
        RulesFileKind::ALL
            .into_iter()
            .filter_map(|kind| self.written(kind).map(|bytes| (kind.file_name(), bytes)))
            .collect()
    }

    /// The file of `kind`, written, if it has it.
    fn written(&self, kind: RulesFileKind) -> Option<Vec<u8>> {
        match kind {
            RulesFileKind::Calendar => self.calendar.as_ref().map(write),
            RulesFileKind::CountryDetails => self.country_details.as_ref().map(write),
            RulesFileKind::TeamFiles => self.team_files.as_ref().map(write),
            RulesFileKind::Season => self.season.as_ref().map(write),
            RulesFileKind::Fixtures => self.fixtures.as_ref().map(write),
            RulesFileKind::Strings => self.strings.as_ref().map(write),
            RulesFileKind::CompetitionClasses => self.competition_classes.as_ref().map(write),
            RulesFileKind::Draws => self.draws.as_ref().map(write),
            RulesFileKind::LeagueSplits => self.league_splits.as_ref().map(write),
            RulesFileKind::LeaguePlayoffs => self.league_playoffs.as_ref().map(write),
            RulesFileKind::LeagueGroups => self.league_groups.as_ref().map(write),
            RulesFileKind::TeamPools => self.team_pools.as_ref().map(write),
            RulesFileKind::LeaguePhases => self.league_phases.as_ref().map(write),
            RulesFileKind::NationalCups => self.national_cups.as_ref().map(write),
            RulesFileKind::UefaSeeds => self.uefa_seeds.as_ref().map(write),
            RulesFileKind::NationalSeasons => self.national_seasons.as_ref().map(write),
            RulesFileKind::Europe => self.europe.as_ref().map(write),
            RulesFileKind::MatchRules => self.match_rules.as_ref().map(write),
            RulesFileKind::Finance => self.finance.as_ref().map(write),
            RulesFileKind::Benches => self.benches.as_ref().map(write),
            RulesFileKind::SimulatedCups => self.simulated_cups.as_ref().map(write),
            RulesFileKind::SuperCups => self.super_cups.as_ref().map(write),
            RulesFileKind::StateChampionships => self.state_championships.as_ref().map(write),
            RulesFileKind::ContinentalCups => self.continental_cups.as_ref().map(write),
            RulesFileKind::EuropeanKnockouts => self.european_knockouts.as_ref().map(write),
            RulesFileKind::NationalCompetitions => self.national_competitions.as_ref().map(write),
            RulesFileKind::CupClubs => self.cup_clubs.as_ref().map(write),
            RulesFileKind::TransferMarket => self.transfer_market.as_ref().map(write),
            RulesFileKind::Corrections => self.corrections.as_ref().map(write),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_has_its_file_name() {
        for kind in RulesFileKind::ALL {
            assert_eq!(RulesFileKind::of(kind.file_name()), Some(kind));
        }
        assert_eq!(RulesFileKind::of("career_params.json"), None);
        assert_eq!(RulesFileKind::of("limits.json"), None);
    }

    #[test]
    fn the_files_read_into_their_places_and_write_back() {
        let mut rules = Rules::default();
        assert!(rules.files().is_empty());
        let calendar = b"{\n  \"first_year\": 2026\n}\n";
        let fixtures = b"{\n  \"odd_tournament_groups\": true,\n  \"schedules\": [],\n  \
            \"competition_schedules\": []\n}\n";
        rules
            .read(RulesFileKind::Fixtures, fixtures)
            .expect("fixtures");
        rules
            .read(RulesFileKind::Calendar, calendar)
            .expect("a calendar");
        assert_eq!(
            rules.calendar.map(|calendar| calendar.first_year),
            Some(2026)
        );
        assert_eq!(
            rules
                .fixtures
                .as_ref()
                .map(|fixtures| fixtures.odd_tournament_groups),
            Some(true)
        );
        assert_eq!(
            rules.files(),
            [
                ("calendar.json", calendar.to_vec()),
                ("fixtures.json", fixtures.to_vec())
            ]
        );
    }

    #[test]
    fn a_broken_file_is_named() {
        let error = Rules::default()
            .read(RulesFileKind::Season, b"[]")
            .expect_err("not a season");
        assert!(error.to_string().starts_with("season.json: "), "{error}");
    }
}
