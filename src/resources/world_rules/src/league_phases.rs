//! `rules/league_phases.json`: the contests a world plays as 36-club league phases (upstream
//! src/league_phase.c: the world's European cups, `LeaguePhase_InstallCups`, `ours_id`;
//! World 2026-27's Champions League and Europa League of 4 pots, its Conference League of 6).
//! Each contest by its competition id (the career index's contest, the running competition's
//! `field_2E`), with its pots. A contest's first stage of 2 groups of 18 is played as one
//! table of 36 by its own draw. Optional: a world without the file has none.

use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/league_phases.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeaguePhases {
    /// The contests played as league phases.
    pub contests: Vec<PhaseContest>,
}

/// A contest played as a league phase: its competition id and its pots (4 of 9, or 6 of 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhaseContest {
    /// Its competition id.
    pub competition: u8,
    /// Its pots: 4 or 6.
    pub pots: u8,
}

impl RulesFile for LeaguePhases {
    const FILE_NAME: &'static str = "league_phases.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    fn phases() -> LeaguePhases {
        LeaguePhases {
            contests: vec![
                PhaseContest {
                    competition: 0,
                    pots: 4,
                },
                PhaseContest {
                    competition: 2,
                    pots: 6,
                },
            ],
        }
    }

    #[test]
    fn it_reads_back_what_it_writes() {
        assert_eq!(
            read::<LeaguePhases>(&write(&phases())).expect("read"),
            phases()
        );
    }

    #[test]
    fn an_unknown_field_does_not_read() {
        let text = String::from_utf8(write(&phases()))
            .expect("text")
            .replace("\"pots\"", "\"groups\"");
        assert!(read::<LeaguePhases>(text.as_bytes()).is_err());
    }
}
