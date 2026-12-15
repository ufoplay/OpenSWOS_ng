//! What validation reports: each problem, where it is (the file and the field), and why.
//! The world and the game data are checked whole, and every problem found is reported.

use std::fmt;

use openswos_common::{TeamFileNumber, TeamId};
use openswos_competitions_json_resource::{CompetitionType, SymbolId};
use openswos_team_json_resource::EntryError;

use openswos_competition::league::split::SplitError;
use thiserror::Error;
use uuid::Uuid;

/// Where a problem is: a file of the package (`competitions/leagues.json`) and a field in it
/// (`leagues[3] (_englishLeague).playoff_links[1]`; empty for the file as a whole).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Location {
    /// The file.
    pub file: String,
    /// The field.
    pub field: String,
}

impl Location {
    /// The file as a whole.
    pub(crate) fn file(file: &str) -> Self {
        Self {
            file: file.to_owned(),
            field: String::new(),
        }
    }

    /// A field of `file`.
    pub(crate) fn field(file: &str, field: &Field) -> Self {
        Self {
            file: file.to_owned(),
            field: field.0.clone(),
        }
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.field.is_empty() {
            write!(f, "{}", self.file)
        } else {
            write!(f, "{}: {}", self.file, self.field)
        }
    }
}

/// A field's path in its file, built a step at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Field(String);

impl Field {
    /// A top-level key.
    pub(crate) fn key(name: &str) -> Self {
        Self(name.to_owned())
    }

    /// The element at `index` of this array.
    pub(crate) fn index(&self, index: usize) -> Self {
        Self(format!("{}[{index}]", self.0))
    }

    /// The record at `index` of this array, named by its id.
    pub(crate) fn record(&self, index: usize, id: &SymbolId) -> Self {
        Self(format!("{}[{index}] ({})", self.0, id.as_str()))
    }

    /// The key `name` of this object.
    pub(crate) fn then(&self, name: &str) -> Self {
        Self(format!("{}.{name}", self.0))
    }
}

/// What a world's id names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// A league (`leagues.json`).
    League,
    /// A cup (`cups.json`).
    Cup,
    /// A tournament (`tournaments.json`).
    Tournament,
    /// A play-off (`playoffs.json`).
    Playoff,
    /// A qualifying group (`qualifying.json`).
    QualifyingGroup,
    /// A league block (`league_blocks.json`).
    LeagueBlock,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::League => "league",
            Self::Cup => "cup",
            Self::Tournament => "tournament",
            Self::Playoff => "play-off",
            Self::QualifyingGroup => "qualifying group",
            Self::LeagueBlock => "league block",
        })
    }
}

/// The kinds a reference may name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Expected(pub &'static [Kind]);

impl Expected {
    /// A league.
    pub(crate) const LEAGUE: Self = Self(&[Kind::League]);
    /// A cup.
    pub(crate) const CUP: Self = Self(&[Kind::Cup]);
    /// A tournament.
    pub(crate) const TOURNAMENT: Self = Self(&[Kind::Tournament]);
    /// A play-off.
    pub(crate) const PLAYOFF: Self = Self(&[Kind::Playoff]);
    /// A league block.
    pub(crate) const LEAGUE_BLOCK: Self = Self(&[Kind::LeagueBlock]);
    /// A qualifying group.
    pub(crate) const QUALIFYING_GROUP: Self = Self(&[Kind::QualifyingGroup]);
    /// A play-off or a league block: what a league's links name.
    pub(crate) const LEAGUE_LINK: Self = Self(&[Kind::Playoff, Kind::LeagueBlock]);
    /// Any competition.
    pub(crate) const COMPETITION: Self =
        Self(&[Kind::League, Kind::Cup, Kind::Tournament, Kind::Playoff]);

    /// Whether `kind` is one of them.
    pub(crate) fn allows(self, kind: Kind) -> bool {
        self.0.contains(&kind)
    }
}

impl fmt::Display for Expected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, kind) in self.0.iter().enumerate() {
            match index {
                0 => {}
                last if last + 1 == self.0.len() => f.write_str(" or ")?,
                _ => f.write_str(", ")?,
            }
            write!(f, "{kind}")?;
        }
        Ok(())
    }
}

/// Why a world or its game data is not valid.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Problem {
    /// A file the world or its game data needs is missing.
    #[error("the file is missing")]
    MissingFile,
    /// A competition file holds another file's records.
    #[error("a `{found}` file, where the world reads `{expected}`")]
    WrongFileType {
        /// The `type` the file's name calls for.
        expected: &'static str,
        /// Its `type`.
        found: &'static str,
    },
    /// A competition file the world does not read.
    #[error("not one of the world's competition files")]
    UnknownFile,
    /// A record of a type its file does not hold.
    #[error("a {found:?} record, which this file does not hold")]
    WrongCompetitionType {
        /// The record's type.
        found: CompetitionType,
    },
    /// An id defined twice.
    #[error("{} is defined again (first at {first})", id.as_str())]
    DuplicateId {
        /// The id.
        id: SymbolId,
        /// Where it is defined first.
        first: Location,
    },
    /// A reference to an id nothing defines.
    #[error("no {expected} is called {}", id.as_str())]
    UnknownId {
        /// The id.
        id: SymbolId,
        /// What it should name.
        expected: Expected,
    },
    /// A reference to an id of the wrong kind.
    #[error("{} is a {found}, not a {expected}", id.as_str())]
    WrongKind {
        /// The id.
        id: SymbolId,
        /// What it names.
        found: Kind,
        /// What it should name.
        expected: Expected,
    },
    /// A correction of a division its league does not have.
    #[error("no division {division}: the league has {count}")]
    NoDivision {
        /// The division, 0 the top one.
        division: u8,
        /// The league's divisions.
        count: usize,
    },
    /// A league whose division count is not its divisions' (the career reads the count, the
    /// world's leagues their divisions).
    #[error("{count} divisions counted, {listed} listed")]
    DivisionsCount {
        /// The league's `divisions_count`.
        count: u8,
        /// Its divisions.
        listed: usize,
    },
    /// A country number the world does not have.
    #[error("country {} is not a country of the world", .0.0)]
    UnknownCountry(TeamFileNumber),
    /// A competition the career plays that no career contest is of.
    #[error("{} is no career contest's competition", .0.as_str())]
    NotCareerContest(SymbolId),
    /// A count of a copy's teams none of the career's (the save's `comp_copy_dynamic`, 2).
    #[error("count {0} is none of the career's two")]
    CareerCount(u8),
    /// A country's `CN_*` name the world does not have.
    #[error("{0} is not a country of the world")]
    UnknownCountryDefine(String),
    /// A country listed twice, differently.
    #[error("country {} is listed again, differently (first at {first})", number.0)]
    ConflictingCountry {
        /// Its number.
        number: TeamFileNumber,
        /// Where it is listed first.
        first: Location,
    },
    /// A country's `CN_*` name given to two countries.
    #[error("{define} is country {}'s too", first.0)]
    DuplicateDefine {
        /// The `CN_*` name.
        define: String,
        /// The country it names first.
        first: TeamFileNumber,
    },
    /// A roster path outside `teams/`.
    #[error("{0} is not a roster of the package (teams/<NAME>.json)")]
    NotARosterPath(String),
    /// A competition table numbered like another.
    #[error("table {} is listed again (first at {first})", number.0)]
    DuplicateTable {
        /// Its number.
        number: TeamFileNumber,
        /// Where it is listed first.
        first: Location,
    },
    /// A country's roster that the package does not hold.
    #[error("the package has no roster {0}")]
    MissingRoster(String),
    /// A team entry that does not convert.
    #[error(transparent)]
    Team(EntryError),
    /// A split division its play cannot read.
    #[error(transparent)]
    Split(SplitError),
    /// A league with groups of no level or more than the rules library's 8.
    #[error("{0} levels: 1 to 8")]
    GroupLevels(usize),
    /// A level of no group or more than the rules library's 9.
    #[error("{0} groups at a level: 1 to 9")]
    LevelGroups(usize),
    /// A world's money without a level's TV money.
    #[error("no level's TV money")]
    NoTvBase,
    /// A world's money whose euros are divided by 0.
    #[error("the euros are divided by 0")]
    NoEuroUnit,
    /// A pool whose roster is not one of the package's.
    #[error("no roster teams/{0}")]
    PoolRoster(String),
    /// A league phase of pots other than 4 or 6.
    #[error("{0} pots: 4 or 6")]
    PhasePots(u8),
    /// Qualifying ties' contests other than one a cup's.
    #[error("{0} contests: one a cup's, 3")]
    QualifyingTies(usize),
    /// A national cup's slot other than 1 (the national cup) or 2 (the league cup).
    #[error("slot {0}: 1 or 2")]
    CupSlot(u8),
    /// More UEFA associations than the coefficients' ranking holds (64).
    #[error("{0} associations: at most 64")]
    UefaAssociations(usize),
    /// A league's play-off count that is not its divisions' or its play-offs'.
    #[error("{found} entries, where the league has {expected}")]
    PlayoffCount {
        /// The count it should be.
        expected: usize,
        /// The count it is.
        found: usize,
    },
    /// A team identity held twice.
    #[error("team ({}, {}) is in the rosters again (first at {first})", team.file.0, team.ordinal.0)]
    DuplicateTeam {
        /// The identity.
        team: TeamId,
        /// Where it is first.
        first: Location,
    },
    /// A team's or a player's id used twice.
    #[error("{uuid} is used again (first at {first})")]
    DuplicateUuid {
        /// The id.
        uuid: Uuid,
        /// Where it is first.
        first: Location,
    },
    /// A team in another country's roster.
    #[error("the team is country {}'s, the roster country {}'s", found.0, roster.0)]
    ForeignTeam {
        /// The roster's country.
        roster: TeamFileNumber,
        /// The team's.
        found: TeamFileNumber,
    },
    /// A reference to a team the rosters do not hold.
    #[error("the rosters have no team ({}, {})", .0.file.0, .0.ordinal.0)]
    UnknownTeam(TeamId),
    /// A reference to a squad place a team does not have.
    #[error("a team has no player {0}")]
    UnknownPlayer(u8),
    /// A country of the world its rules say nothing of.
    #[error("country {} has no entry", .0.0)]
    NoCountryDetails(TeamFileNumber),
    /// A country listed twice where it is listed once.
    #[error("country {} is listed again (first at {first})", number.0)]
    RepeatedCountry {
        /// Its number.
        number: TeamFileNumber,
        /// Where it is listed first.
        first: Location,
    },
    /// A list of another length than its own.
    #[error("{found} entries, not {expected}")]
    WrongCount {
        /// The entries it must have.
        expected: usize,
        /// The entries it has.
        found: usize,
    },
    /// A number below the one before it, in a list that never goes down.
    #[error("{value} is below the one before ({previous})")]
    Descending {
        /// The number.
        value: u16,
        /// The one before.
        previous: u16,
    },
    /// A second team file numbered as a country's own.
    #[error("file {} is a country's own", .0.0)]
    FileTaken(TeamFileNumber),
    /// A round robin of fewer than two clubs, or more than a league's 64 standings' rows.
    #[error("a round robin of {0} clubs: it takes 2 to 64")]
    ScheduleClubs(u8),
    /// A round robin of a size given again.
    #[error("a round robin of {teams} clubs again (first at {first})")]
    RepeatedSchedule {
        /// Its clubs.
        teams: u8,
        /// Where the size is given first.
        first: Location,
    },
    /// A pair that is not two of the round robin's clubs.
    #[error("[{home}, {away}] is no pair of {teams} clubs")]
    NoPair {
        /// The club at home.
        home: u8,
        /// The club away.
        away: u8,
        /// The round robin's clubs.
        teams: u8,
    },
    /// A pair a round robin plays again, either way round.
    #[error("[{home}, {away}] is played again (first at {first})")]
    RepeatedPair {
        /// The club at home.
        home: u8,
        /// The club away.
        away: u8,
        /// Where the pair is first.
        first: Location,
    },
    /// A round robin without some of its pairs.
    #[error("{missing} pairs of {teams} clubs are not played")]
    MissingPairs {
        /// Its clubs.
        teams: u8,
        /// The pairs it lacks.
        missing: usize,
    },
    /// A round robin said to play real rounds where a match day has a club twice.
    #[error("match day {day} has club {club} twice: no real rounds")]
    NotRounds {
        /// The match day, from 1.
        day: usize,
        /// The club.
        club: u8,
    },
    /// A competition given a round robin of its own again.
    #[error("the competition has a round robin of its own already (at {first})")]
    RepeatedCompetition {
        /// Where it is named first.
        first: Location,
    },
    /// A competition given a round robin of another size than its groups'.
    #[error("a round robin of {teams} clubs, where the competition plays {size}")]
    ScheduleSize {
        /// The round robin's clubs.
        teams: u8,
        /// A size the competition plays.
        size: u8,
    },
    /// A knockout given a round robin.
    #[error("the competition is a knockout: it plays no round robin")]
    NoRoundRobin,
    /// A text with a character the game's texts cannot hold: they are a byte a character
    /// (Latin-1), NUL ending them.
    #[error("{character:?} is no character of the game's texts (one byte each, not NUL)")]
    Unrepresentable {
        /// The character.
        character: char,
    },
    /// An id that names neither a competition nor the copy a career plays one in.
    #[error("no competition or career copy is called {}", .0.as_str())]
    UnknownContest(SymbolId),
    /// A tournament given an own draw again.
    #[error("the tournament has an own draw already (at {first})")]
    RepeatedDraw {
        /// Where it is named first.
        first: Location,
    },
    /// A stage's own draw keeping no place, or more than the order holds.
    #[error("an own draw keeping {0} places: 1 to 64")]
    DrawPlaces(u8),
    /// An own draw of no stage.
    #[error("an own draw of no stage")]
    NoStageDraws,
    /// A stage's own draw of no place, or more than the order holds.
    #[error("a draw of {0} places: 1 to 64")]
    DrawLength(usize),
    /// A place past the order's.
    #[error("place {0} is past the order's 64")]
    DrawIndex(u8),
    /// Best placed teams past the order.
    #[error("{best} best placed from place {first}: past the order's 64")]
    BestPlacedPast {
        /// The first's place.
        first: u8,
        /// The best placed.
        best: usize,
    },
    /// A pattern's group past the bits it holds.
    #[error("group {0} is past a pattern's 8")]
    PatternGroup(u8),
    /// A pattern ordering other than the draw's best placed.
    #[error("a pattern ordering {order} of {best} best placed")]
    PatternOrder {
        /// The places it orders.
        order: usize,
        /// The draw's best placed.
        best: usize,
    },
    /// A pattern's rank past the best placed.
    #[error("rank {rank} is past the {best} best placed")]
    BestPlacedRank {
        /// The rank.
        rank: u8,
        /// The draw's best placed.
        best: usize,
    },
    /// A level cup of fewer rounds than its two drawn ones, or more than a season's 8.
    #[error("a level cup of {0} rounds: 2 to 8")]
    LevelCupRounds(usize),
    /// A level cup's level past the league's 16 divisions.
    #[error("a level of {groups} groups from division {first}: past the league's 16")]
    LevelCupLevel {
        /// Its first division.
        first: u8,
        /// Its groups.
        groups: u8,
    },
    /// A level cup of more ties than a season's 168.
    #[error("a level cup of {0} ties: 168 at most")]
    LevelCupTies(usize),
    /// A level cup's divisions or strengths not a country's 512 slots'.
    #[error("{0} slots: a country's 512")]
    LevelCupSlots(usize),
    /// A level cup's round whose ties do not follow the round before's (the last index: the
    /// ties past every round's).
    #[error("round {0}'s ties do not follow the round before's")]
    LevelCupRoundTies(usize),
    /// A round of drawn pairs other than one of a level cup's last two, not its first, of 2
    /// ties at most.
    #[error("round {0} draws pairs: only one of the last two, not the first, of 2 ties")]
    LevelCupDrawnRound(usize),
    /// A tie's side drawn outside a round of drawn pairs, or the winner of a tie not before it.
    #[error("tie {0}'s side is drawn outside a drawn round, or won in a tie not before it")]
    LevelCupSide(usize),
    /// A first season's cup of no rounds, or more than its state's 3 winners.
    #[error("a first season's cup of {0} rounds: 1 to 3")]
    FirstSeasonCupRounds(usize),
    /// More Super Cups than a career keeps the season end's clubs of (16).
    #[error("{0} Super Cups: 16 at most")]
    SuperCups(usize),
    /// A Super Cup of a league an earlier one is of (the career finds the first).
    #[error("Super Cup {0} is of an earlier one's league")]
    SuperCupLeagueTwice(usize),
    /// A Super Cup of other than one match's 2 entrants or a final four's 4.
    #[error("a Super Cup of {0} entrants: 2 or 4")]
    SuperCupEntrants(usize),
    /// A world of slots' cups (a level cup, a first season's cup, Super Cups) naming no play-off
    /// their records are written over.
    #[error("the slots' cups name no play-off whose header their records are written over")]
    NoSlotHeader,
    /// The slots' cups' header play-off not of a knockout's type.
    #[error("the slots' cups' header play-off is no knockout")]
    SlotHeaderNoKnockout,
    /// A country's state championships past the tables upstream's season end and the career
    /// club's contest read.
    #[error("{0}")]
    StateChampionship(StateLimit),
    /// The other confederations' cups past the tables upstream's engine keeps.
    #[error("{0}")]
    ContinentalCups(ContinentalLimit),
}

/// What of the other confederations' cups is past upstream's engine's tables
/// (src/world_conti.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ContinentalLimit {
    /// More cups than it keeps (16).
    #[error("{0} continental cups: 16 at most")]
    Cups(usize),
    /// More associations than it keeps (128).
    #[error("{0} associations: 128 at most")]
    Associations(usize),
    /// A cup of more rounds than it keeps (8).
    #[error("continental cup {0} of {1} rounds: 8 at most")]
    Rounds(usize, usize),
    /// A cup's round of more groups or clubs a group than its tables hold (16 each, 64 in
    /// all).
    #[error("continental cup {0}'s round {1}: more groups or clubs than 16 each, 64 in all")]
    Groups(usize, usize),
    /// A cup's round routing its clubs to a cup past the table (16) or a round past a cup's (8).
    #[error(
        "continental cup {0}'s round {1}: a route to a cup past the 16th or a round past the 8th"
    )]
    Route(usize, usize),
    /// An access place of an association past the table or of no cup.
    #[error("access place {0}: of an association past the 128th, or of no cup")]
    Access(usize),
    /// A holder's place of no cup's holder, or into no cup's round.
    #[error("holder's place {0}: of no cup's holder, or into no cup's round")]
    Holder(usize),
    /// A forced place of no cup.
    #[error("a forced place of no cup")]
    Forced,
}

/// What of a country's state championships is past upstream's tables (src/states.c,
/// src/state_sim.c, src/state_pool.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum StateLimit {
    /// More states than its season end keeps (13).
    #[error("{0} states: 13 at most")]
    States(usize),
    /// Its simulation table longer than upstream copies (4,096 bytes).
    #[error("a simulation table of {0} bytes: 4,096 at most")]
    Table(usize),
    /// A simulated state of no clubs or more than a simulation's 16.
    #[error("a simulated state of {0} clubs: 1 to 16")]
    Clubs(usize),
    /// A simulated state of no group, or whose clubs fall past its groups.
    #[error("its clubs fall past its groups")]
    Groups,
    /// A match of a club past its list.
    #[error("a match of a club past its list")]
    Match,
    /// A relegation phase's place past the clubs, a group of more than 16, or a play-off's
    /// first place without a second.
    #[error("a relegation phase's places past its clubs")]
    Places,
    /// A later stage of more than 16 clubs, its clubs past its groups or its byes past its
    /// list.
    #[error("a later stage past its list")]
    Stage,
    /// A contest of no stages or more than 5.
    #[error("a contest of {0} stages: 1 to 5")]
    Stages(usize),
    /// A contest of no clubs or more than a record's 32.
    #[error("a contest of {0} clubs: 1 to 32")]
    ContestClubs(usize),
    /// A contest's calendar of more matches than a league phase's rows keep (144).
    #[error("a calendar of {0} matches: 144 at most")]
    Calendar(usize),
    /// A fixed draw of more than 32 clubs, a code past what its draw reads, or labels of 0 or
    /// 255 groups (the bytes of its other kinds).
    #[error("a fixed draw past what it reads")]
    Draw,
    /// A country of states and no pool file.
    #[error("no pool file")]
    NoPoolFile,
    /// A running pool file whose slots' identities fall past the pools' 640.
    #[error("a pool file's slots past the pools' 640 identities")]
    PoolMap,
}

/// One problem and where it is.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{location}: {problem}")]
pub struct ValidationError {
    /// Where.
    pub location: Location,
    /// Why.
    pub problem: Problem,
}

/// Every problem a world or its game data has: at least one.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub struct Invalid(pub Vec<ValidationError>);

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, error) in self.0.iter().enumerate() {
            if index > 0 {
                writeln!(f)?;
            }
            write!(f, "{error}")?;
        }
        Ok(())
    }
}

/// The problems found so far.
#[derive(Debug, Default)]
pub(crate) struct Problems(Vec<ValidationError>);

impl Problems {
    /// Records `problem` at `location`.
    pub(crate) fn push(&mut self, location: Location, problem: Problem) {
        self.0.push(ValidationError { location, problem });
    }

    /// `value` when no problem was found, the problems otherwise.
    pub(crate) fn finish<T>(self, value: Option<T>) -> Result<T, Invalid> {
        match value {
            Some(value) if self.0.is_empty() => Ok(value),
            Some(_) | None => Err(Invalid(self.0)),
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_competitions_json_resource::SymbolId;

    use super::*;

    fn id(text: &str) -> SymbolId {
        SymbolId(text.to_owned())
    }

    #[test]
    fn a_field_path_names_indices_records_and_keys() {
        let field = Field::key("leagues")
            .record(3, &id("_englishLeague"))
            .then("playoff_links")
            .index(1);
        assert_eq!(field.0, "leagues[3] (_englishLeague).playoff_links[1]");
    }

    #[test]
    fn a_location_names_its_file_and_its_field() {
        let file = Location::file("competitions/cups.json");
        assert_eq!(file.to_string(), "competitions/cups.json");
        let field = Location::field("competitions/cups.json", &Field::key("count"));
        assert_eq!(field.to_string(), "competitions/cups.json: count");
    }

    #[test]
    fn the_expected_kinds_read_as_a_list() {
        assert_eq!(Expected::LEAGUE.to_string(), "league");
        assert_eq!(
            Expected::LEAGUE_LINK.to_string(),
            "play-off or league block"
        );
        assert_eq!(
            Expected::COMPETITION.to_string(),
            "league, cup, tournament or play-off"
        );
        assert!(Expected::LEAGUE_LINK.allows(Kind::LeagueBlock));
        assert!(!Expected::LEAGUE_LINK.allows(Kind::League));
    }

    #[test]
    fn every_kind_has_a_name() {
        let names = [
            Kind::League,
            Kind::Cup,
            Kind::Tournament,
            Kind::Playoff,
            Kind::QualifyingGroup,
            Kind::LeagueBlock,
        ]
        .map(|kind| kind.to_string());
        assert_eq!(
            names,
            [
                "league",
                "cup",
                "tournament",
                "play-off",
                "qualifying group",
                "league block"
            ]
        );
    }

    #[test]
    fn problems_read_with_their_ids() {
        let unknown = Problem::UnknownId {
            id: id("_nowhere"),
            expected: Expected::LEAGUE,
        };
        assert_eq!(unknown.to_string(), "no league is called _nowhere");
        let wrong = Problem::WrongKind {
            id: id("_euroCup"),
            found: Kind::Tournament,
            expected: Expected::CUP,
        };
        assert_eq!(wrong.to_string(), "_euroCup is a tournament, not a cup");
        let duplicate = Problem::DuplicateId {
            id: id("_euroCup"),
            first: Location::file("competitions/cups.json"),
        };
        assert_eq!(
            duplicate.to_string(),
            "_euroCup is defined again (first at competitions/cups.json)"
        );
    }

    #[test]
    fn every_problem_is_listed_a_line_each() {
        let mut problems = Problems::default();
        problems.push(Location::file("a.json"), Problem::MissingFile);
        problems.push(
            Location::field("b.json", &Field::key("x")),
            Problem::UnknownFile,
        );
        let invalid = problems.finish(Some(())).expect_err("two problems");
        assert_eq!(invalid.0.len(), 2);
        assert_eq!(
            invalid.to_string(),
            "a.json: the file is missing\nb.json: x: not one of the world's competition files"
        );
    }

    #[test]
    fn no_problem_gives_the_value() {
        assert_eq!(Problems::default().finish(Some(7)), Ok(7));
    }
}
