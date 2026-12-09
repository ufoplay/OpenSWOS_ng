//! `rules/finance.json`: the SWOS 96/97 Mod 4.1's club money a world pays (upstream
//! src/world_finance.c: every world but 96/97, in a career): the TV and commercial income by the
//! club's level, the UEFA prize money of the league-phase cups, financial fair play's limit, and
//! the two switches' defaults. Optional: a world without the file pays the original game's money
//! (96/97's).

use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/finance.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finance {
    /// A season's TV and commercial money by the club's level, the top's first, the last's for
    /// every level below (upstream `kTvBase`).
    pub tv_base: Vec<i32>,
    /// The UEFA prizes of each league-phase cup, by its competition id (upstream `kEuros`,
    /// `kValueEuros`).
    pub prizes: Vec<CupPrizes>,
    /// The game's money is the euros divided by this (upstream `SCALE_DIV`).
    pub euros_per_unit: u32,
    /// The media markets' associations, biggest first (upstream `kMarket`: country numbers).
    pub media_markets: Vec<u8>,
    /// Financial fair play's limit: the wage bill's most per cent of last season's income
    /// (upstream `FFP_LIMIT`).
    pub fair_play_limit: i32,
    /// Each switch's setting where the player's settings hold none (upstream
    /// `ModApi_SettingInt`'s fallbacks).
    pub defaults: FinanceSettings,
}

/// A league-phase cup's UEFA prizes, in euros (UEFA's distribution: upstream `kEuros`' row,
/// `kValueEuros`' row).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CupPrizes {
    /// The league phase's participation.
    pub participation: u32,
    /// Each league-phase win.
    pub win: u32,
    /// Each league-phase draw.
    pub draw: u32,
    /// The knockout play-offs reached.
    pub play_offs: u32,
    /// The round of 16 reached.
    pub round_of_16: u32,
    /// The quarter-finals reached.
    pub quarter_finals: u32,
    /// The semi-finals reached.
    pub semi_finals: u32,
    /// The final reached.
    pub final_reached: u32,
    /// The cup won.
    pub winner: u32,
    /// The ranking pillar's share, paid for each place below the top of the 36.
    pub ranking_share: u32,
    /// Places 1 to 8 of the league phase.
    pub top_8: u32,
    /// Places 9 to 16.
    pub top_16: u32,
    /// The value pillar's share: of its European part, of its other part.
    pub value_shares: [u32; 2],
}

/// The money's switches, each named by its key in the world's settings: on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinanceSettings {
    /// The UEFA prize money (upstream's setting `uefa_prizes`).
    pub uefa_prizes: bool,
    /// Financial fair play (upstream's setting `financial_fair_play`).
    pub financial_fair_play: bool,
}

impl FinanceSettings {
    /// The settings' keys.
    pub const KEYS: [&'static str; 2] = ["uefa_prizes", "financial_fair_play"];

    /// The setting of key `key` turned `on`: false for a key of no switch.
    pub fn set(&mut self, key: &str, on: bool) -> bool {
        let setting = match key {
            "uefa_prizes" => &mut self.uefa_prizes,
            "financial_fair_play" => &mut self.financial_fair_play,
            _ => return false,
        };
        *setting = on;
        true
    }
}

impl RulesFile for Finance {
    const FILE_NAME: &'static str = "finance.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    /// A cup's prizes, each its own number.
    const PRIZES: CupPrizes = CupPrizes {
        participation: 1,
        win: 2,
        draw: 3,
        play_offs: 4,
        round_of_16: 5,
        quarter_finals: 6,
        semi_finals: 7,
        final_reached: 8,
        winner: 9,
        ranking_share: 10,
        top_8: 11,
        top_16: 12,
        value_shares: [13, 14],
    };

    fn finance() -> Finance {
        Finance {
            tv_base: vec![3, 2, 1],
            prizes: vec![PRIZES],
            euros_per_unit: 20,
            media_markets: vec![8, 35],
            fair_play_limit: 40,
            defaults: FinanceSettings {
                uefa_prizes: true,
                financial_fair_play: false,
            },
        }
    }

    #[test]
    fn it_reads_back_what_it_writes() {
        assert_eq!(
            read::<Finance>(&write(&finance())).expect("read"),
            finance()
        );
    }

    #[test]
    fn a_setting_is_set_by_its_key() {
        let mut settings = finance().defaults;
        assert!(settings.set("financial_fair_play", true));
        assert!(settings.financial_fair_play);
        assert!(settings.set("uefa_prizes", false));
        assert!(!settings.uefa_prizes);
        assert!(!settings.set("stoppage_time", true), "no switch of it");
        assert_eq!(FinanceSettings::KEYS.len(), 2);
    }

    #[test]
    fn an_unknown_field_is_refused() {
        let text = String::from_utf8(write(&finance()))
            .expect("text")
            .replacen("\"tv_base\"", "\"extra\": 1, \"tv_base\"", 1);
        assert!(read::<Finance>(text.as_bytes()).is_err());
    }
}
