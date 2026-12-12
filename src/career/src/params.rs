//! The career's params (docs/PLAN.md M7 #2a, D12): the knobs a world's `rules/career_params.json`
//! sets over upstream's compiled defaults (src/career_params.c), as upstream's loader reads them
//! (src/save_format_json.c `DataJson_LoadCareerParams`): a knob the file leaves keeps its
//! default, the first four of a per-division knob's values its divisions'; then the loader's
//! clamps (the seasons to 1..=40, each capacity to the original's at least and the SDL build's
//! most at most, the modes to their two values, the chances to 256).

use openswos_career_params_json_resource::{
    CareerParamsDocument, Member, PerDivisionKnob, SignedKnob, UnsignedKnob,
};

/// The divisions a per-division knob holds values for.
pub const DIVISIONS: usize = 4;

/// The fewest and the most seasons a career plays (`CAREER_MAX_SEASONS`).
pub const SEASONS: (u16, u16) = (1, 40);

/// The foreign market's pool: the original's players, the most (`CAREER_ORIG_FOREIGN_POOL`,
/// `CAREER_MAX_FOREIGN_POOL`).
const FOREIGN_POOL: (u16, u16) = (432, 50_000);

/// The foreign players listed at once: the original's, the most.
pub(crate) const FOREIGN_LISTING: (u16, u16) = (15, 45);

/// The club's players on the transfer list: the original's, the most.
pub(crate) const TRANSFER_LIST: (u16, u16) = (5, 10);

/// The job offers queued, new and old: the original's, the most.
const JOB_OFFERS: (u16, u16) = (5, 20);

/// The foreign players added to the market, times: the fewest, the most.
const FOREIGN_REFILL: (u16, u16) = (1, 3);

/// A chance's most, in 256.
const CHANCE_MOST: u16 = 256;

/// The most a mode knob may be: its second mode.
const MODE_MOST: u16 = 1;

/// The career's params.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CareerParams {
    /// Each unsigned knob's value, in [`UnsignedKnob::ALL`]'s order.
    unsigned: [u16; UnsignedKnob::ALL.len()],
    /// Each signed knob's value, in [`SignedKnob::ALL`]'s order.
    signed: [i16; SignedKnob::ALL.len()],
    /// Each per-division knob's values, the top division first, in [`PerDivisionKnob::ALL`]'s
    /// order.
    per_division: [[u16; DIVISIONS]; PerDivisionKnob::ALL.len()],
}

impl Default for CareerParams {
    /// Upstream's compiled defaults (src/career_params.c): the original game's.
    fn default() -> Self {
        Self {
            unsigned: std::array::from_fn(|at| unsigned_default(UnsignedKnob::ALL[at])),
            signed: std::array::from_fn(|at| signed_default(SignedKnob::ALL[at])),
            per_division: [[0; DIVISIONS]; PerDivisionKnob::ALL.len()],
        }
    }
}

impl CareerParams {
    /// The params `document` sets over the defaults, clamped as upstream's loader clamps them;
    /// the defaults without one.
    #[must_use]
    pub fn of(document: Option<&CareerParamsDocument>) -> Self {
        let mut params = Self::default();
        let Some(document) = document else {
            return params;
        };
        for (at, &knob) in UnsignedKnob::ALL.iter().enumerate() {
            if let Some(value) = document.unsigned(knob) {
                params.unsigned[at] = value;
            }
        }
        for (at, &knob) in SignedKnob::ALL.iter().enumerate() {
            if let Some(value) = document.signed(knob) {
                params.signed[at] = value;
            }
        }
        for (at, &knob) in PerDivisionKnob::ALL.iter().enumerate() {
            let values = division_values(document, knob);
            for (division, &value) in values.iter().take(DIVISIONS).enumerate() {
                params.per_division[at][division] = value;
            }
        }
        for (at, &knob) in UnsignedKnob::ALL.iter().enumerate() {
            params.unsigned[at] = clamped(knob, params.unsigned[at]);
        }
        params
    }

    /// `knob`'s value.
    #[must_use]
    pub fn unsigned(&self, knob: UnsignedKnob) -> u16 {
        self.unsigned[position(UnsignedKnob::ALL, &knob)]
    }

    /// `knob`'s value.
    #[must_use]
    pub fn signed(&self, knob: SignedKnob) -> i16 {
        self.signed[position(SignedKnob::ALL, &knob)]
    }

    /// Whether a capacity is past the original's (`CareerParams_CapacitiesRaised`): the foreign
    /// pool's, the foreign listing's, the transfer list's, the job offers'.
    #[must_use]
    pub(crate) fn capacities_raised(&self) -> bool {
        [
            (UnsignedKnob::ForeignPoolCapacity, FOREIGN_POOL),
            (UnsignedKnob::ForeignListingCapacity, FOREIGN_LISTING),
            (UnsignedKnob::TransferListCapacity, TRANSFER_LIST),
            (UnsignedKnob::JobOffersCapacity, JOB_OFFERS),
        ]
        .iter()
        .any(|&(knob, (original, _))| self.unsigned(knob) > original)
    }

    /// `knob`'s values, the top division first.
    #[must_use]
    pub fn per_division(&self, knob: PerDivisionKnob) -> [u16; DIVISIONS] {
        self.per_division[position(PerDivisionKnob::ALL, &knob)]
    }
}

/// The values upstream's reader finds for `knob`'s divisions (src/mjson.c `mjson_get_cb`, by
/// `$.knob[division]`): its list's, none when the file leaves it.
///
/// Faithful to the original: for an empty list, the reader, having matched its index 0, takes
/// the next number at that depth: the first value of the next non-empty list in the file (a
/// per-division knob's, the only lists the file holds), for the top division alone.
fn division_values(document: &CareerParamsDocument, knob: PerDivisionKnob) -> &[u16] {
    let mut lists = document
        .members
        .iter()
        .filter_map(|member| match member {
            Member::PerDivision(found, values) => Some((*found, values.as_slice())),
            Member::Note { .. } | Member::Unsigned(..) | Member::Signed(..) => None,
        })
        .skip_while(|&(found, _)| found != knob);
    match lists.next() {
        None => &[],
        Some((_, [])) => lists
            .find_map(|(_, values)| values.first())
            .map(std::slice::from_ref)
            .unwrap_or_default(),
        Some((_, values)) => values,
    }
}

/// `knob`'s place in `all`.
fn position<T: PartialEq>(all: &[T], knob: &T) -> usize {
    all.iter()
        .position(|other| other == knob)
        .expect("every knob is of its kind's")
}

/// `value` of `knob` clamped as upstream's loader clamps it.
fn clamped(knob: UnsignedKnob, value: u16) -> u16 {
    let within = |(fewest, most): (u16, u16)| value.clamp(fewest, most);
    let mode = || if value > MODE_MOST { 0 } else { value };
    match knob {
        UnsignedKnob::NumSeasons => within(SEASONS),
        UnsignedKnob::ForeignPoolCapacity => within(FOREIGN_POOL),
        UnsignedKnob::ForeignListingCapacity => within(FOREIGN_LISTING),
        UnsignedKnob::TransferListCapacity => within(TRANSFER_LIST),
        UnsignedKnob::JobOffersCapacity => within(JOB_OFFERS),
        UnsignedKnob::TrialistCountMode
        | UnsignedKnob::RunningCostMode
        | UnsignedKnob::SponsorshipMode
        | UnsignedKnob::TransferQuotaMode
        | UnsignedKnob::DomesticBuyerMode
        | UnsignedKnob::JobOfferWaves => mode(),
        UnsignedKnob::LeagueGateMult => value.max(1),
        UnsignedKnob::ForeignRefillMult => within(FOREIGN_REFILL),
        UnsignedKnob::ListedBidChance
        | UnsignedKnob::ForeignBidChance
        | UnsignedKnob::JobOfferPass
        | UnsignedKnob::JobOfferSelectorClubs
        | UnsignedKnob::JobOfferNationalChance
        | UnsignedKnob::JobOfferAbroadChance => value.min(CHANCE_MOST),
        UnsignedKnob::StartBalanceValueMult
        | UnsignedKnob::StartBalancePctMin
        | UnsignedKnob::StartBalancePctRange
        | UnsignedKnob::StartBalanceScale
        | UnsignedKnob::GateValueDivisor
        | UnsignedKnob::GateLeagueMultHome
        | UnsignedKnob::GateLeagueMultAway
        | UnsignedKnob::GateCupMult
        | UnsignedKnob::WageTrialistPct
        | UnsignedKnob::WageReservePct
        | UnsignedKnob::WageScale
        | UnsignedKnob::BoardPercentileLow
        | UnsignedKnob::BoardPercentileHigh
        | UnsignedKnob::BoardSecondaryTop2Bonus
        | UnsignedKnob::BoardTertiaryTop2Bonus
        | UnsignedKnob::BoardEuroTop2Bonus
        | UnsignedKnob::WagePct
        | UnsignedKnob::TeamValueWagePct
        | UnsignedKnob::RunningCostPct
        | UnsignedKnob::ProfitLossSponsorship
        | UnsignedKnob::TransferQuota
        | UnsignedKnob::JobOfferExpiry
        | UnsignedKnob::JobOfferFirstWeek
        | UnsignedKnob::JobOfferStopSeason7
        | UnsignedKnob::JobOfferPhaseGate
        | UnsignedKnob::JobOfferOwnNational
        | UnsignedKnob::JobOfferRepHighPct
        | UnsignedKnob::JobOfferRepLowPct => value,
    }
}

/// `knob`'s default: upstream's compiled defaults (src/career_params.c), knob by knob.
fn unsigned_default(knob: UnsignedKnob) -> u16 {
    match knob {
        UnsignedKnob::StartBalanceValueMult => 3,
        UnsignedKnob::StartBalancePctMin => 80,
        UnsignedKnob::StartBalancePctRange => 40,
        UnsignedKnob::StartBalanceScale => 1000,
        UnsignedKnob::GateValueDivisor => 4000,
        UnsignedKnob::GateLeagueMultHome => 10_000,
        UnsignedKnob::GateLeagueMultAway => 2000,
        UnsignedKnob::GateCupMult => 6000,
        UnsignedKnob::WageTrialistPct => 33,
        UnsignedKnob::WageReservePct => 66,
        UnsignedKnob::WageScale => 96,
        UnsignedKnob::BoardPercentileLow => 25,
        UnsignedKnob::BoardPercentileHigh => 75,
        UnsignedKnob::BoardSecondaryTop2Bonus | UnsignedKnob::BoardTertiaryTop2Bonus => 2,
        UnsignedKnob::BoardEuroTop2Bonus => 3,
        UnsignedKnob::WagePct | UnsignedKnob::TeamValueWagePct | UnsignedKnob::RunningCostPct => {
            100
        }
        UnsignedKnob::RunningCostMode
        | UnsignedKnob::SponsorshipMode
        | UnsignedKnob::ProfitLossSponsorship
        | UnsignedKnob::TransferQuotaMode
        | UnsignedKnob::DomesticBuyerMode
        | UnsignedKnob::JobOfferFirstWeek
        | UnsignedKnob::JobOfferWaves
        | UnsignedKnob::JobOfferSelectorClubs
        | UnsignedKnob::JobOfferNationalChance
        | UnsignedKnob::JobOfferAbroadChance
        | UnsignedKnob::TrialistCountMode => 0,
        UnsignedKnob::LeagueGateMult
        | UnsignedKnob::ForeignRefillMult
        | UnsignedKnob::JobOfferExpiry
        | UnsignedKnob::JobOfferStopSeason7
        | UnsignedKnob::JobOfferPhaseGate
        | UnsignedKnob::JobOfferOwnNational => 1,
        UnsignedKnob::TransferQuota => 256,
        UnsignedKnob::ListedBidChance => 11,
        UnsignedKnob::ForeignBidChance => 8,
        UnsignedKnob::JobOfferPass => 42,
        UnsignedKnob::JobOfferRepHighPct => 100,
        UnsignedKnob::JobOfferRepLowPct => 75,
        UnsignedKnob::NumSeasons => 20,
        UnsignedKnob::ForeignPoolCapacity => FOREIGN_POOL.0,
        UnsignedKnob::ForeignListingCapacity => FOREIGN_LISTING.0,
        UnsignedKnob::TransferListCapacity => TRANSFER_LIST.0,
        UnsignedKnob::JobOffersCapacity => JOB_OFFERS.0,
    }
}

/// `knob`'s default (src/career_params.c).
fn signed_default(knob: SignedKnob) -> i16 {
    match knob {
        SignedKnob::BoardRatioOk => 30,
        SignedKnob::BoardRatioGood => 10,
        SignedKnob::BoardRatioPoor => -10,
        SignedKnob::BoardRatioTerrible => -30,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_career_params_json_resource::CareerParamsJsonFormat;
    use openswos_common::Importer;

    fn document(text: &str) -> CareerParamsDocument {
        CareerParamsJsonFormat::import(text.as_bytes()).expect("a career params document")
    }

    #[test]
    fn the_defaults_are_the_original_s() {
        let params = CareerParams::of(None);
        assert_eq!(params.unsigned(UnsignedKnob::WageScale), 96);
        assert_eq!(params.signed(SignedKnob::BoardRatioPoor), -10);
        assert_eq!(params.unsigned(UnsignedKnob::ForeignPoolCapacity), 432);
        assert_eq!(
            params.per_division(PerDivisionKnob::SponsorshipWeeks),
            [0; DIVISIONS]
        );
    }

    #[test]
    fn a_file_sets_its_knobs_clamped() {
        let params = CareerParams::of(Some(&document(
            r#"{"wage_pct": 40, "num_seasons": 99, "running_cost_mode": 7, "board_ratio_ok": -5,
               "sponsorship_weeks": [18, 14, 10, 6, 2], "league_gate_mult": 0,
               "foreign_listing_capacity": 1, "job_offer_pass": 300}"#,
        )));
        assert_eq!(params.unsigned(UnsignedKnob::WagePct), 40);
        assert_eq!(params.unsigned(UnsignedKnob::NumSeasons), 40, "at most 40");
        assert_eq!(
            params.unsigned(UnsignedKnob::RunningCostMode),
            0,
            "past the modes"
        );
        assert_eq!(params.signed(SignedKnob::BoardRatioOk), -5);
        assert_eq!(
            params.per_division(PerDivisionKnob::SponsorshipWeeks),
            [18, 14, 10, 6],
            "the first four"
        );
        assert_eq!(params.unsigned(UnsignedKnob::LeagueGateMult), 1);
        assert_eq!(
            params.unsigned(UnsignedKnob::ForeignListingCapacity),
            15,
            "the original's at least"
        );
        assert_eq!(params.unsigned(UnsignedKnob::JobOfferPass), 256);
        assert_eq!(
            params.unsigned(UnsignedKnob::WageScale),
            96,
            "left: its default"
        );
    }
    #[test]
    fn an_empty_list_takes_the_next_list_s_first_value() {
        let params = CareerParams::of(Some(&document(
            r#"{"sponsorship_weeks": [], "wage_pct": 3, "league_distribution_weeks": [7, 8]}"#,
        )));
        assert_eq!(
            params.per_division(PerDivisionKnob::SponsorshipWeeks),
            [7, 0, 0, 0]
        );
        assert_eq!(
            params.per_division(PerDivisionKnob::LeagueDistributionWeeks),
            [7, 8, 0, 0]
        );
        let params = CareerParams::of(Some(&document(
            r#"{"sponsorship_weeks": [5], "league_distribution_weeks": []}"#,
        )));
        assert_eq!(
            params.per_division(PerDivisionKnob::LeagueDistributionWeeks),
            [0; DIVISIONS],
            "no list after it"
        );
        let params = CareerParams::of(Some(&document(
            r#"{"sponsorship_weeks": [], "league_distribution_weeks": []}"#,
        )));
        assert_eq!(
            params.per_division(PerDivisionKnob::SponsorshipWeeks),
            [0; DIVISIONS],
            "the lists after it empty"
        );
    }
}
