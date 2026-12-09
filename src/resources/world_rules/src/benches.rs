//! `rules/benches.json`: the long benches a world's matches name (the SWOS 96/97 Mod 4.1's
//! `bench2627.json`, Davide Lorigliola's, MIT; upstream src/world_benches.c `g_worldBenchDivs`,
//! `g_worldBenchTitles`, read by src/long_bench.c): the substitutes a match names by its contest,
//! by a club's division or by its country, and whether the contest allows one substitution more
//! in extra time. Optional: a world without the file plays the game's benches (96/97's).

use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/benches.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Benches {
    /// The divisions' and the countries' own benches, in upstream's order (a division's is
    /// found first; a country's own is its last listed).
    pub divisions: Vec<DivisionBench>,
    /// The contests' benches by name, in upstream's order (the first that matches).
    pub titles: Vec<TitleBench>,
}

/// A division's bench, or a country's own (upstream `LongBenchDiv`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DivisionBench {
    /// The country's team file number.
    pub country: u8,
    /// Its league's division (a team record's `league`); none: the country's own bench (its
    /// top league's, else its confederation's: upstream's 0xFF).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub division: Option<u8>,
    /// The substitutes named.
    pub named: u8,
    /// One substitution more in extra time.
    pub extra_time_sub: bool,
}

/// A contest's bench, by the contest's name (upstream `LongBenchTitle`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TitleBench {
    /// The contest's country (its team file number); none: a continental contest, any
    /// country's (upstream's 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<u8>,
    /// The contest's name as the game names it (upper case).
    pub name: String,
    /// The substitutes named.
    pub named: u8,
    /// One substitution more in extra time.
    pub extra_time_sub: bool,
}

impl RulesFile for Benches {
    const FILE_NAME: &'static str = "benches.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    fn benches() -> Benches {
        Benches {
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
        }
    }

    #[test]
    fn it_reads_back_what_it_writes() {
        assert_eq!(
            read::<Benches>(&write(&benches())).expect("read"),
            benches()
        );
    }

    #[test]
    fn a_country_s_own_bench_and_a_continental_contest_leave_their_key_out() {
        let text = String::from_utf8(write(&benches())).expect("text");
        assert_eq!(text.matches("\"division\"").count(), 1);
        assert_eq!(text.matches("\"country\"").count(), 3);
    }

    #[test]
    fn a_key_it_does_not_know_is_an_error() {
        let text = String::from_utf8(write(&benches()))
            .expect("text")
            .replacen("\"named\"", "\"seats\": 3, \"named\"", 1);
        assert!(read::<Benches>(text.as_bytes()).is_err());
    }
}
