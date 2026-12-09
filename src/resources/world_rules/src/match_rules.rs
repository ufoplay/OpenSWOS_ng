//! `rules/match_rules.json`: the SWOS 96/97 Mod 4.1's match rules a world plays (upstream
//! src/world_rules.c `WorldRules_World`: every world but 96/97; src/stoppage.c's eras): its
//! stoppage time, the computer's red cards and injuries, its keepers' injuries, each by its
//! setting, else by its default. Each era of stoppage time: the most minutes a half adds, the
//! minutes every half adds, the dead-ball ticks a unit of events is worth. Optional: a world
//! without the file plays the original game's matches (96/97's).

use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/match_rules.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchRules {
    /// A career's stoppage time's era (upstream `Stoppage_Reset`: `kEraToday` in a career of a
    /// world from 2000 on, else `kEra1996`).
    pub career_stoppage: StoppageEra,
    /// Every other game's era.
    pub stoppage: StoppageEra,
    /// Each rule's setting where the player's settings hold none (upstream
    /// `ModApi_SettingInt`'s fallback in `WorldRules_On`).
    pub defaults: RuleSettings,
}

/// An era of stoppage time (the SWOS 96/97 Mod's `era(y)`; upstream's `kEra*` rows).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoppageEra {
    /// The most minutes added: the first half, the second, each half of extra time.
    pub caps: [u8; 3],
    /// The minutes every half adds.
    pub base: u8,
    /// The dead-ball ticks a 10-second unit of events is worth, 0 none counted.
    pub dead_ball_ticks: u8,
}

/// The rules' settings, each named by its key in the world's settings (SWOS.ini
/// `[mod.world<tag>]`, upstream `kKeys`): on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleSettings {
    /// STOPPAGE TIME: minutes added at the end of each half.
    pub stoppage_time: bool,
    /// CPU RED CARDS: the computer's players booked, sent off and suspended.
    pub cpu_red_cards: bool,
    /// CPU INJURIES: the computer's injured players out of the following matches.
    pub cpu_injuries: bool,
    /// GOALKEEPER INJURIES: a keeper injured one time in 25 after a match.
    pub goalkeeper_injuries: bool,
}

impl RuleSettings {
    /// The settings' keys, in the rules' order (upstream `kKeys`' first four).
    pub const KEYS: [&'static str; 4] = [
        "stoppage_time",
        "cpu_red_cards",
        "cpu_injuries",
        "goalkeeper_injuries",
    ];

    /// The setting of key `key` turned `on`: false for a key of no rule.
    pub fn set(&mut self, key: &str, on: bool) -> bool {
        let setting = match key {
            "stoppage_time" => &mut self.stoppage_time,
            "cpu_red_cards" => &mut self.cpu_red_cards,
            "cpu_injuries" => &mut self.cpu_injuries,
            "goalkeeper_injuries" => &mut self.goalkeeper_injuries,
            _ => return false,
        };
        *setting = on;
        true
    }
}

impl RulesFile for MatchRules {
    const FILE_NAME: &'static str = "match_rules.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    fn rules() -> MatchRules {
        MatchRules {
            career_stoppage: StoppageEra {
                caps: [3, 5, 1],
                base: 1,
                dead_ball_ticks: 233,
            },
            stoppage: StoppageEra {
                caps: [2, 3, 1],
                base: 1,
                dead_ball_ticks: 0,
            },
            defaults: RuleSettings {
                stoppage_time: true,
                cpu_red_cards: true,
                cpu_injuries: false,
                goalkeeper_injuries: true,
            },
        }
    }

    #[test]
    fn it_reads_back_what_it_writes() {
        assert_eq!(read::<MatchRules>(&write(&rules())).expect("read"), rules());
    }

    #[test]
    fn an_era_s_caps_are_three() {
        let text = String::from_utf8(write(&rules())).expect("text").replacen(
            "\"caps\": [",
            "\"caps\": [9, ",
            1,
        );
        assert!(read::<MatchRules>(text.as_bytes()).is_err());
    }

    #[test]
    fn a_setting_is_set_by_its_key_alone() {
        let mut settings = rules().defaults;
        for key in RuleSettings::KEYS {
            assert!(settings.set(key, false), "{key}");
        }
        assert_eq!(
            settings,
            RuleSettings {
                stoppage_time: false,
                cpu_red_cards: false,
                cpu_injuries: false,
                goalkeeper_injuries: false,
            }
        );
        assert!(!settings.set("bench_info", true));
        assert!(!settings.stoppage_time);
        let text = String::from_utf8(write(&rules())).expect("text");
        for key in RuleSettings::KEYS {
            assert!(
                text.contains(&format!("\"{key}\"")),
                "{key} is its field's name"
            );
        }
    }
}
