//! `rules/transfer_market.json`: which clubs of a world bid for the career club's players
//! (upstream src/transfer_market.c `offerRuleA`, `OFFER_RULE_N`, `OFFER_RULE_MARGIN`: every
//! world but 96/97; the SWOS 96/97 Mod 4.0.6's tools/sella.py, MIT, Davide Lorigliola).
//! Optional: in a world without the file a club bids whoever else it has, the original's
//! market (96/97's).

use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/transfer_market.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferMarket {
    /// What a player must be for a club to bid for him.
    pub bids: BidRule,
}

/// A club bids only for a player who would be among its best: one fewer than `best` of whose
/// first sixteen are priced above his price plus `margin`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BidRule {
    /// The club's best players he would be among (upstream `OFFER_RULE_N`).
    pub best: u8,
    /// How far above his price, in price steps, another's must be to count as better
    /// (upstream `OFFER_RULE_MARGIN`).
    pub margin: u8,
}

impl RulesFile for TransferMarket {
    const FILE_NAME: &'static str = "transfer_market.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    #[test]
    fn it_reads_back_what_it_writes() {
        let market = TransferMarket {
            bids: BidRule {
                best: 12,
                margin: 2,
            },
        };
        assert_eq!(
            read::<TransferMarket>(&write(&market)).expect("read"),
            market
        );
    }

    #[test]
    fn an_unknown_rule_is_refused() {
        let text = r#"{"bids": {"best": 12, "margin": 2, "worst": 1}}"#;
        assert!(read::<TransferMarket>(text.as_bytes()).is_err());
    }
}
