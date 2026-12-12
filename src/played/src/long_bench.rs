//! A world's long benches (docs/PLAN.md M8 #6d4a; upstream src/long_bench.c, ported from the
//! SWOS 96/97 Mod's tools/benchx.py (4.0.5 / 4.1), Copyright (c) 2026 Davide Lorigliola, MIT
//! licence: "Permission is hereby granted, free of charge, to any person obtaining a copy of
//! this software and associated documentation files (the "Software"), to deal in the Software
//! without restriction, including without limitation the rights to use, copy, modify, merge,
//! publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to
//! whom the Software is furnished to do so, subject to the following conditions: The above
//! copyright notice and this permission notice shall be included in all copies or substantial
//! portions of the Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND.").
//!
//! A world with long benches (`rules/benches.json`) names more substitutes than the game's 5 in
//! its clubs' matches, by the competition's name, the club's division or its country
//! ([`LongBenches::match_bench`]: upstream `match_bench`): a career's match by the career club's
//! country's contests, else its league's division in a league's match, else its country's own
//! bench; a friendly's or a DIY competition's by the longer of its two clubs' benches (a national
//! team, the game's custom teams or a team made from a club keep the game's). A bench of more
//! than 5 is a long one: 15 at most, 5 changes ([`BenchStart`]: `LongBench_MatchStart`); one of
//! 5 or fewer names that many. A training game and a national team's career keep the game's.
//!
//! A long bench's places past the 16 (M8 #6d4b: upstream `LongBench_InitPlace`) seat the career
//! club's players by its order up to its players ([`career_seats`]), another club's by its own
//! order or its 16 then its players past them ([`club_seats`], the club's team a
//! [`squad`] holding them); a friendly club keeps its own order of its places
//! ([`FriendlyOrders`]: the pre-match screen's, the view's). The names' sprites, the front row
//! and the replays' places are the view's.

mod own_order;

use std::ops::RangeInclusive;

use openswos_common::TeamFileNumber;
use openswos_world_rules_resource::{Benches, DivisionBench, TitleBench};

pub use own_order::{
    FriendlyOrders, LINE_UP, OrderCandidate, OrderClub, OrderGame, keeps_own_order,
};

use openswos_match_engine::rules::BenchPlaces;
use openswos_match_engine::team_set_up::LONG_BENCH_PLACES;
use openswos_sim::{CAREER_RECORD_LEN, MatchTeam, PLAYER_LEN, RECORD_LEN};
use openswos_world::{TeamNumbering, World};

/// The game's custom teams' file (`CN_CUSTOM`, TEAM.072): they keep the game's bench.
const CUSTOM_FILE: u8 = 72;

/// The national teams' files (`CN_EUROPE` to `CN_OCEANIA`): they keep the game's bench.
const NATIONAL_FILES: RangeInclusive<u8> = 80..=85;

/// A team record's division byte that upstream's own benches hold (`LongBenchDiv`'s `division`
/// 0xFF): a club of it takes its country's first own bench as its division's.
const OWN_DIVISION: u8 = 0xFF;

/// The game's bench: a bench of more names is a long one (upstream's `> 5`).
const GAME_BENCH: u8 = 5;

/// The most substitutes a long bench names (`LB_MAX_SUBS`).
const MOST_NAMED: u8 = 15;

/// The changes a long bench allows (`LB_USED`).
const LONG_BENCH_CHANGES: u16 = 5;

/// A team's starters: a long bench's places are they and its substitutes.
const STARTERS: u16 = 11;

/// The game's places of a team: a long bench's seats are past them (`LB_GAME_PLACES`).
const GAME_PLACES: usize = 16;

/// A world club's players' indices past its 16 (`16 + SQX_MAX`'s).
const EXTRA_INDICES: std::ops::Range<u16> = 16..30;

/// The offset of a team record's first player (`sizeof(TeamFile)`).
const FIRST_PLAYER: usize = 76;

/// A club as a bench reads it: its team file number (`countryNumber`) and its division
/// (`league`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BenchClub {
    /// Its team file number.
    pub file: TeamFileNumber,
    /// Its division.
    pub division: u8,
}

/// A friendly's or a DIY competition's team.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FriendlyTeam {
    /// Its club.
    pub club: BenchClub,
    /// A team made from a club, its names or faces changed (src/custom_team.c
    /// `CustomTeam_IsEdited`: MY CUSTOM TEAM): it keeps the game's bench.
    pub edited: bool,
}

/// The game a match is played in, as its bench reads it (`_gameType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BenchGame<'a> {
    /// A career's (`GAME_TYPE_CAREER`): the career club's (`_careerTeam`, whichever side it
    /// plays), the competition's name (`_diyCompetitionStart`'s, up to its end), whether it is a
    /// league's match (`LongBench_LeagueMatch`: the league's path sets it, the cups' clears it).
    Career {
        /// The career club.
        club: BenchClub,
        /// The competition's name, its end not included.
        title: &'a [u8],
        /// A league's match.
        league: bool,
    },
    /// A friendly's or a DIY competition's (`GAME_TYPE_NO_GAME`, `GAME_TYPE_DIY`): its two
    /// teams, the game's first's first.
    Friendly([FriendlyTeam; 2]),
    /// Any other game's (a preset competition's, a season's): the game's bench.
    Other,
}

/// What a match's bench is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BenchAsk<'a> {
    /// The game.
    pub game: BenchGame<'a>,
    /// A training game (`_trainingGame`): the game's bench.
    pub training: bool,
    /// A national team's career (`_isNationalSelector`): the game's bench.
    pub national_selector: bool,
}

/// A match's bench as the world names it (`match_bench`'s answer and `et`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WorldBench {
    /// The substitutes named, 0 the game's bench.
    pub named: u8,
    /// One change more in extra time.
    pub extra_time_sub: bool,
}

impl WorldBench {
    /// A long bench's (more than the game's 5), its substitutes at most 15; none for the
    /// game's or a short one.
    fn long(self) -> Option<u8> {
        (self.named > GAME_BENCH).then(|| self.named.min(MOST_NAMED))
    }

    /// The substitutes the pre-match screen shows (`LongBench_PreMatch`): a long bench's, else
    /// none.
    #[must_use]
    pub fn shown(self) -> u16 {
        self.long().map_or(0, u16::from)
    }

    /// The match's bench at its kick-off (`LongBench_MatchStart`, its caller's
    /// `_lbGameBench`) over the competition's `changes` and `named` (`minSubs`, `maxSubs`): a
    /// long bench's 5 changes and its substitutes, its places, its change more in extra time;
    /// a short one's substitutes and as many changes, 5 at most; else the competition's. The
    /// teams' strengths count a long bench's game's bench (the competition's, 5 at most), else
    /// the substitutes named.
    #[must_use]
    pub fn start(self, (changes, named): (u16, u16)) -> BenchStart {
        if let Some(long) = self.long() {
            return BenchStart {
                changes: LONG_BENCH_CHANGES,
                named: u16::from(long),
                places: BenchPlaces(STARTERS + u16::from(long)),
                extra_time_sub: self.extra_time_sub,
                counted: named.min(u16::from(GAME_BENCH)),
            };
        }
        let (changes, named) = if self.named > 0 {
            let short = u16::from(self.named);
            (short.min(LONG_BENCH_CHANGES), short)
        } else {
            (changes, named)
        };
        BenchStart {
            changes,
            named,
            places: BenchPlaces::default(),
            extra_time_sub: false,
            counted: named,
        }
    }
}

/// A match's bench at its kick-off (`LongBench_MatchStart`'s `minSubs`, `maxSubs`, `s_places`,
/// `s_et`; `_lbGameBench`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BenchStart {
    /// The changes a team may make (`_maxSubsPerTeam`).
    pub changes: u16,
    /// The substitutes named (`_gameMaxSubstitutes`).
    pub named: u16,
    /// A team's places, its starters' and its substitutes' (`s_places`).
    pub places: BenchPlaces,
    /// One change more in extra time (`s_et`).
    pub extra_time_sub: bool,
    /// The bench the teams' strengths count (`_lbGameBench`).
    pub counted: u16,
}

/// A world's long benches, by contest, division and country (`g_worldBenchDivs`,
/// `g_worldBenchTitles`), and its team files' countries.
#[derive(Debug, Clone, Copy)]
pub struct LongBenches<'a> {
    /// Its benches, none for a world without them.
    pub benches: Option<&'a Benches>,
    /// Its team files' numbering (`World_FileCountry`).
    pub numbering: &'a TeamNumbering,
}

impl<'a> LongBenches<'a> {
    /// `world`'s.
    #[must_use]
    pub fn of(world: &'a World) -> Self {
        Self {
            benches: world.benches(),
            numbering: world.team_numbering(),
        }
    }

    /// The bench the world names for the match `ask` (`match_bench`): none in a world without
    /// benches, a training game or a national team's career. A career's: the career club's
    /// country's contest of the competition's name, else its league's division in a league's
    /// match, else its country's own bench. A friendly's or a DIY competition's: the longer of
    /// its clubs' (the game's first's when alike), a national team's, a custom team's or an
    /// edited one's none.
    #[must_use]
    pub fn match_bench(&self, ask: &BenchAsk<'_>) -> WorldBench {
        let Some(benches) = self.benches else {
            return WorldBench::default();
        };
        if ask.training || ask.national_selector {
            return WorldBench::default();
        }
        match ask.game {
            BenchGame::Career {
                club,
                title,
                league,
            } => {
                let country = self.numbering.file_country(club.file).0;
                let contest = title_bench(benches, country, title).unwrap_or_default();
                if contest.named != 0 {
                    return contest;
                }
                // (a contest's bench of none falls back as no contest)
                if league {
                    self.club_bench(benches, club)
                } else {
                    country_bench(benches, country)
                }
                .unwrap_or_default()
            }
            BenchGame::Friendly([first, second]) => {
                let [first, second] =
                    [first, second].map(|team| self.division_bench(benches, team));
                if first.named >= second.named {
                    first
                } else {
                    second
                }
            }
            BenchGame::Other => WorldBench::default(),
        }
    }

    /// A friendly's team's bench (`division_bench`): its club's, none for a custom team's file,
    /// a national team's or a team made from a club.
    fn division_bench(&self, benches: &Benches, team: FriendlyTeam) -> WorldBench {
        let TeamFileNumber(file) = team.club.file;
        if file == CUSTOM_FILE || NATIONAL_FILES.contains(&file) || team.edited {
            return WorldBench::default();
        }
        self.club_bench(benches, team.club).unwrap_or_default()
    }

    /// A club's bench (`club_bench`): its country's first of its division, else its country's
    /// own (the last listed), none without.
    fn club_bench(&self, benches: &Benches, club: BenchClub) -> Option<WorldBench> {
        let country = self.numbering.file_country(club.file).0;
        let mut own = None;
        for bench in benches
            .divisions
            .iter()
            .filter(|bench| bench.country == country)
        {
            // Faithful to the original: a club of the own benches' division byte takes its
            // country's first own bench as its division's.
            if bench.division.unwrap_or(OWN_DIVISION) == club.division {
                return Some(of_division(bench));
            }
            if bench.division.is_none() {
                own = Some(bench);
            }
        }
        own.map(of_division)
    }
}

/// The career club's long bench's seats past the 16 (upstream `LongBench_InitPlace`'s managed
/// club's: `GetPlayerAtIndex`): each place's player by its `order` up to its `players`, none
/// past them.
#[must_use]
pub fn career_seats(order: &[u8], players: u16) -> [Option<u8>; LONG_BENCH_PLACES] {
    std::array::from_fn(|seat| {
        let place = GAME_PLACES + seat;
        (place < usize::from(players))
            .then(|| order.get(place).copied())
            .flatten()
    })
}

/// Another club's long bench's seats past the 16 (upstream `LongBench_InitPlace`'s other
/// club's): each place's player by `order` (its own order, `LongBench_FrOrder`; else its 16
/// then its players past them, `SquadExtras_BenchPlayer`'s), none past them or for a player
/// past its 16 its `team` does not hold (`SquadExtras_BenchRecord`).
#[must_use]
pub fn club_seats(team: &MatchTeam, order: &[u8]) -> [Option<u8>; LONG_BENCH_PLACES] {
    std::array::from_fn(|seat| {
        order
            .get(GAME_PLACES + seat)
            .copied()
            .filter(|&index| usize::from(index) < GAME_PLACES || team.holds_extra(index.into()))
    })
}

/// A world club's team for a match with a long bench: its `record`, then its players past its
/// 16 at their indices (`extras`: each one's index and record, `SquadExtras_BenchPlayer`'s; one
/// of an index outside them left out).
#[must_use]
pub fn squad(record: &[u8; RECORD_LEN], extras: &[(u16, [u8; PLAYER_LEN])]) -> MatchTeam {
    let mut image = [0; CAREER_RECORD_LEN];
    image[..RECORD_LEN].copy_from_slice(record);
    for (index, player) in extras {
        if EXTRA_INDICES.contains(index) {
            let at = FIRST_PLAYER + usize::from(*index) * PLAYER_LEN;
            image[at..at + PLAYER_LEN].copy_from_slice(player);
        }
    }
    MatchTeam::squad(&image)
}

/// A club's places as a long bench seats them without an own order: its record's line-up, then
/// its players past its 16 in order (`extras`' indices).
#[must_use]
pub fn record_order(line_up: &[u8; LINE_UP], extras: &[(u16, [u8; PLAYER_LEN])]) -> Vec<u8> {
    line_up
        .iter()
        .copied()
        .chain(extras.iter().map(|(index, _)| index.to_le_bytes()[0]))
        .collect()
}

/// A country's own bench (`country_bench`): its first listed, none without.
fn country_bench(benches: &Benches, country: u8) -> Option<WorldBench> {
    benches
        .divisions
        .iter()
        .find(|bench| bench.country == country && bench.division.is_none())
        .map(of_division)
}

/// The bench of the contest named `title` of country `country`, or a continental one
/// (`title_bench`): the first listed, none for no name.
fn title_bench(benches: &Benches, country: u8, title: &[u8]) -> Option<WorldBench> {
    if title.is_empty() {
        return None;
    }
    benches
        .titles
        .iter()
        .find(|bench| {
            bench.country.is_none_or(|own| own == country) && bench.name.as_bytes() == title
        })
        .map(of_title)
}

/// A division's bench as a match's.
fn of_division(bench: &DivisionBench) -> WorldBench {
    WorldBench {
        named: bench.named,
        extra_time_sub: bench.extra_time_sub,
    }
}

/// A contest's bench as a match's.
fn of_title(bench: &TitleBench) -> WorldBench {
    WorldBench {
        named: bench.named,
        extra_time_sub: bench.extra_time_sub,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_world_rules_resource::SecondFile;

    /// A country of a second team file.
    const ARGENTINA: u8 = 43;

    /// Its second file.
    const ARGENTINA_TWO: u8 = 200;

    /// England's file.
    const ENGLAND: u8 = 8;

    /// A country without a bench.
    const NONE: u8 = 3;

    /// The world's benches: Argentina's own of 12, its first and second divisions' of 9 and 7,
    /// a later own of 10; England's own of 9; its FA Cup's of 9 with a change more, a
    /// continental contest's of 7, Argentina's short contest of 3.
    fn benches() -> Benches {
        let division = |country, division, named| DivisionBench {
            country,
            division,
            named,
            extra_time_sub: false,
        };
        let title = |country, name: &str, named, extra_time_sub| TitleBench {
            country,
            name: name.to_owned(),
            named,
            extra_time_sub,
        };
        Benches {
            divisions: vec![
                division(ARGENTINA, None, 12),
                division(ARGENTINA, Some(1), 9),
                division(ARGENTINA, Some(2), 7),
                division(ARGENTINA, None, 10),
                division(ENGLAND, None, 9),
            ],
            titles: vec![
                title(Some(ENGLAND), "FA CUP", 9, true),
                title(None, "OFC CHAMPIONS LEAGUE", 7, false),
                title(Some(ARGENTINA), "COPA CORTA", 3, false),
                title(None, "FA CUP", 11, false),
            ],
        }
    }

    /// Argentina's second file its own.
    fn numbering() -> TeamNumbering {
        TeamNumbering::of_second_files(vec![SecondFile {
            country: TeamFileNumber(ARGENTINA),
            file: TeamFileNumber(ARGENTINA_TWO),
        }])
    }

    fn club(file: u8, division: u8) -> BenchClub {
        BenchClub {
            file: TeamFileNumber(file),
            division,
        }
    }

    fn career(club: BenchClub, title: &[u8], league: bool) -> BenchAsk<'_> {
        BenchAsk {
            game: BenchGame::Career {
                club,
                title,
                league,
            },
            training: false,
            national_selector: false,
        }
    }

    fn friendly(teams: [(BenchClub, bool); 2]) -> BenchAsk<'static> {
        BenchAsk {
            game: BenchGame::Friendly(teams.map(|(club, edited)| FriendlyTeam { club, edited })),
            training: false,
            national_selector: false,
        }
    }

    fn bench(named: u8, extra_time_sub: bool) -> WorldBench {
        WorldBench {
            named,
            extra_time_sub,
        }
    }

    #[test]
    fn a_career_s_match_takes_its_contest_s_else_its_division_s_else_its_country_s() {
        let benches = benches();
        let numbering = numbering();
        let world = LongBenches {
            benches: Some(&benches),
            numbering: &numbering,
        };
        let england = club(ENGLAND, 1);
        assert_eq!(
            world.match_bench(&career(england, b"FA CUP", false)),
            bench(9, true)
        );
        assert_eq!(
            world.match_bench(&career(england, b"OFC CHAMPIONS LEAGUE", true)),
            bench(7, false),
            "a continental contest's, any country's"
        );
        assert_eq!(
            world.match_bench(&career(club(NONE, 1), b"FA CUP", false)),
            bench(11, false),
            "the first contest of the name the country may play"
        );
        let argentina = club(ARGENTINA_TWO, 2);
        assert_eq!(
            world.match_bench(&career(argentina, b"", true)),
            bench(7, false),
            "a second file's club's division"
        );
        assert_eq!(
            world.match_bench(&career(club(ARGENTINA, 3), b"", true)),
            bench(10, false),
            "a division of none: the country's last own"
        );
        assert_eq!(
            world.match_bench(&career(argentina, b"COPA", false)),
            bench(12, false),
            "a cup's: the country's first own"
        );
        assert_eq!(
            world.match_bench(&career(club(ARGENTINA, OWN_DIVISION), b"", true)),
            bench(12, false),
            "the own benches' division byte: the first own"
        );
        assert_eq!(
            world.match_bench(&career(club(NONE, 1), b"", true)),
            WorldBench::default()
        );
        let mut none_named = benches.clone();
        none_named.titles.insert(
            0,
            TitleBench {
                country: Some(ARGENTINA),
                name: "COPA".to_owned(),
                named: 0,
                extra_time_sub: true,
            },
        );
        let world_none = LongBenches {
            benches: Some(&none_named),
            numbering: &numbering,
        };
        assert_eq!(
            world_none.match_bench(&career(argentina, b"COPA", true)),
            bench(7, false),
            "a contest's bench of none: the division's"
        );
    }

    #[test]
    fn a_friendly_takes_the_longer_of_its_clubs_benches() {
        let benches = benches();
        let numbering = numbering();
        let world = LongBenches {
            benches: Some(&benches),
            numbering: &numbering,
        };
        let england = (club(ENGLAND, 1), false);
        let argentina = (club(ARGENTINA, 1), false);
        assert_eq!(
            world.match_bench(&friendly([england, argentina])),
            bench(9, false)
        );
        let tied = DivisionBench {
            country: NONE,
            division: None,
            named: 9,
            extra_time_sub: true,
        };
        let mut both = benches.clone();
        both.divisions.push(tied);
        let world_tied = LongBenches {
            benches: Some(&both),
            numbering: &numbering,
        };
        assert_eq!(
            world_tied.match_bench(&friendly([(club(NONE, 0), false), england])),
            bench(9, true),
            "alike: the game's first's"
        );
        assert_eq!(
            world_tied.match_bench(&friendly([england, (club(NONE, 0), false)])),
            bench(9, false)
        );
        let argentina_none = (club(ARGENTINA, 0), false);
        assert_eq!(
            world.match_bench(&friendly([england, argentina_none])),
            bench(10, false),
            "the longer: a division of none's, its country's last own"
        );
        // Benches of their own for the files the game keeps: never taken.
        let mut kept_files = benches.clone();
        for file in [CUSTOM_FILE, *NATIONAL_FILES.start(), *NATIONAL_FILES.end()] {
            kept_files.divisions.push(DivisionBench {
                country: file,
                division: None,
                named: 14,
                extra_time_sub: false,
            });
        }
        let world_kept = LongBenches {
            benches: Some(&kept_files),
            numbering: &numbering,
        };
        for kept in [
            (club(CUSTOM_FILE, 0), false),
            (club(*NATIONAL_FILES.start(), 0), false),
            (club(*NATIONAL_FILES.end(), 0), false),
            (club(ARGENTINA, 0), true),
        ] {
            assert_eq!(
                world_kept.match_bench(&friendly([kept, england])),
                bench(9, false),
                "{kept:?} keeps the game's"
            );
        }
    }

    #[test]
    fn a_world_without_benches_a_training_game_and_a_national_team_keep_the_game_s() {
        let benches = benches();
        let numbering = numbering();
        let england = club(ENGLAND, 1);
        let without = LongBenches {
            benches: None,
            numbering: &numbering,
        };
        assert_eq!(
            without.match_bench(&career(england, b"FA CUP", false)),
            WorldBench::default()
        );
        let world = LongBenches {
            benches: Some(&benches),
            numbering: &numbering,
        };
        let mut training = career(england, b"FA CUP", false);
        training.training = true;
        assert_eq!(world.match_bench(&training), WorldBench::default());
        let mut national = career(england, b"FA CUP", false);
        national.national_selector = true;
        assert_eq!(world.match_bench(&national), WorldBench::default());
        let other = BenchAsk {
            game: BenchGame::Other,
            training: false,
            national_selector: false,
        };
        assert_eq!(world.match_bench(&other), WorldBench::default());
    }

    #[test]
    fn a_long_bench_names_up_to_15_and_allows_5_changes() {
        let long = bench(9, true).start((3, 3));
        assert_eq!(
            long,
            BenchStart {
                changes: 5,
                named: 9,
                places: BenchPlaces(20),
                extra_time_sub: true,
                counted: 3,
            }
        );
        assert_eq!(bench(9, true).shown(), 9);
        let longest = bench(20, false).start((3, 7));
        assert_eq!(
            (longest.named, longest.places, longest.counted),
            (15, BenchPlaces(26), 5)
        );
        assert_eq!(bench(20, false).shown(), 15);
    }

    #[test]
    fn a_short_bench_names_as_many_and_the_game_s_keeps_the_competition_s() {
        assert_eq!(
            bench(3, true).start((2, 5)),
            BenchStart {
                changes: 3,
                named: 3,
                places: BenchPlaces::default(),
                extra_time_sub: false,
                counted: 3,
            }
        );
        let five = bench(5, true).start((2, 3));
        assert_eq!(
            (five.changes, five.named, five.places, five.extra_time_sub),
            (5, 5, BenchPlaces::default(), false),
            "5 is the game's bench: a short one"
        );
        assert_eq!(bench(5, true).shown(), 0);
        assert_eq!(bench(3, true).shown(), 0);
        assert_eq!(
            WorldBench::default().start((2, 5)),
            BenchStart {
                changes: 2,
                named: 5,
                places: BenchPlaces::default(),
                extra_time_sub: false,
                counted: 5,
            }
        );
    }

    /// A player record named `name`.
    fn named(name: &[u8]) -> [u8; PLAYER_LEN] {
        let mut record = [0; PLAYER_LEN];
        record[3..3 + name.len()].copy_from_slice(name);
        record
    }

    #[test]
    fn the_career_club_seats_its_order_up_to_its_players() {
        let order: Vec<u8> = (0..32).rev().collect();
        let seats = career_seats(&order, 19);
        assert_eq!(&seats[..4], &[Some(15), Some(14), Some(13), None]);
        assert_eq!(career_seats(&order, 0), [None; LONG_BENCH_PLACES]);
        assert_eq!(career_seats(&order[..17], 30)[1], None, "past its order");
    }

    #[test]
    fn another_club_seats_its_order_s_players_its_squad_holds() {
        let record = [0; RECORD_LEN];
        let extras = [(16, named(b"A")), (18, named(b"B")), (40, named(b"C"))];
        let team = squad(&record, &extras);
        assert!(team.holds_extra(16) && team.holds_extra(18));
        assert!(!team.holds_extra(17), "none of his index");
        let line_up: [u8; LINE_UP] = std::array::from_fn(|at| u8::try_from(at).expect("16"));
        let order = record_order(&line_up, &extras[..2]);
        assert_eq!(&order[15..], &[15, 16, 18]);
        let seats = club_seats(&team, &order);
        assert_eq!(&seats[..3], &[Some(16), Some(18), None]);
        // An own order: one of the 16 past them seated, one the squad does not hold not.
        let mut own = order.clone();
        own[16] = 3;
        own[17] = 17;
        assert_eq!(&club_seats(&team, &own)[..2], &[Some(3), None]);
    }
}
