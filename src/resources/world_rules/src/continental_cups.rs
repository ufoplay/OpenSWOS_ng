//! `rules/continental_cups.json`: the club cups of the confederations other than UEFA (the SWOS
//! 96/97 Mod's `CT_SPEC`, Davide Lorigliola's, MIT; upstream src/world_data.c
//! `WorldData2627_ContiSpec` and `WorldData2627_ContiCups`, played by src/world_conti.c and
//! src/conti_season.c). Optional: a world without the file has none.
//!
//! Every edition of every cup is played at the season end from the world's tables: its
//! entrants by the access places, then each round in calendar order, its draw seeded by the
//! confederation's ranking, its matches simulated by the clubs' strengths; its winner the next
//! edition's holder. The career club's own rounds are played in the European cups' slot.

use openswos_competitions_json_resource::SymbolId;
use serde::{Deserialize, Serialize};

use crate::file::RulesFile;
use crate::simulated_cups::Club;

/// `rules/continental_cups.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContinentalCups {
    /// The competition id of the career club's tie's contest (upstream include/comp_identity.h
    /// `COMPID_contiTie`).
    pub tie_comp_id: u8,
    /// The competition id of its cup's main round's contest (`COMPID_contiMain`).
    pub main_comp_id: u8,
    /// The tournament whose record a main round's group stage's is written over (upstream
    /// src/conti_season.c `make_main`'s `_euroCup`).
    pub groups_template: SymbolId,
    /// The cup whose record a main knockout round's is written over (`make_main`'s
    /// `_cupWinnersCup`).
    pub knockout_template: SymbolId,
    /// The associations (countries) of the confederations, by their index.
    pub associations: Vec<Association>,
    /// The cups, by their index.
    pub cups: Vec<ContinentalCup>,
    /// The places of the access, in their order.
    pub access: Vec<AccessPlace>,
    /// The holders' places, in their order.
    pub holders: Vec<HolderPlace>,
    /// The confederations' club ranking (a club's first entry counts).
    pub ranking: Vec<RankedClub>,
    /// The guest clubs (of associations not in the world), by their index.
    pub guests: Vec<GuestClub>,
    /// The world's team files: the UEFA Champions League's holder plays the Intercontinental
    /// only as a club of one of them.
    pub world_files: Vec<u8>,
    /// The places a test build forces (the Mod's `CONTI_FORCE`, `CONTI_FORCE2`,
    /// `CONTI_GPLACE`), none for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forced: Option<ForcedPlaces>,
}

/// An association of the confederations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Association {
    /// Its league's team file.
    pub file: u8,
    /// Its region (a league stage's group: the AFC's West or East), none for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<u8>,
}

/// A cup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContinentalCup {
    /// Its names: long, short.
    pub names: [String; 2],
    /// Its confederation.
    pub confederation: Confederation,
    /// Its rank in its confederation: 0 its first (a Champions Cup's trophy), 1, 2.
    pub rank: u8,
    /// Its main round a contest of the game's (none: ties only).
    pub contest: bool,
    /// Its main round's contest's id in the Mod's game, none for none (the id its knockout
    /// rounds' results come back with).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contest_id: Option<u8>,
    /// Each round's name's index (the cups' round names').
    pub round_names: [u8; 8],
    /// Its holder before the world's first edition, none for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_holder: Option<ContinentalClub>,
    /// Its rounds.
    pub rounds: Vec<ContinentalRound>,
}

/// A confederation (upstream `WORLD_CONF_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confederation {
    /// South America's.
    Conmebol,
    /// North and Central America's.
    Concacaf,
    /// Asia's.
    Afc,
    /// Africa's.
    Caf,
    /// Oceania's.
    Ofc,
    /// FIFA (the Intercontinental Cup).
    Fifa,
}

/// A club with its association and strength (a holder, a guest).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContinentalClub {
    /// The club.
    pub club: Club,
    /// Its association's index (none of the confederations': any other).
    pub association: u8,
    /// Its strength (its squad's sum of skills, as the season end's records give it).
    pub strength: u32,
}

/// A round of a cup (the spec's 24 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContinentalRound {
    /// Knockout or groups.
    pub kind: RoundKind,
    /// A knockout's legs: 1 or 2.
    pub legs: u8,
    /// How a level tie is decided.
    pub level: TieLevel,
    /// A one-legged tie on neutral ground.
    pub neutral: bool,
    /// Its draw.
    pub draw: Draw,
    /// Which clubs of one association may not meet in it.
    pub rule: AssociationRule,
    /// A group stage's groups.
    pub groups: u8,
    /// Its clubs a group.
    pub group_size: u8,
    /// Its round robin's legs: 1 or 2.
    pub grounds: u8,
    /// Its month (1 January to 12 December; a season's August first).
    pub month: u8,
    /// Where a knockout's winners go.
    pub winners: Route,
    /// Where its losers go.
    pub losers: Route,
    /// Where a group stage's first four places go.
    pub places: [Route; 4],
    /// The cup's holder drawn first (pot 1, group A).
    pub holder_first: bool,
    /// The main round: the game's contest plays it with the career club.
    pub main: bool,
    /// A knockout's places (its winners' twice), 0 for any.
    pub field: u8,
    /// A league stage's places a group that go on (0: not a league stage).
    pub league_stage: u8,
    /// Where they go.
    pub league_stage_to: Route,
    /// The place (1 on) only some of whose clubs go on, 0 for none.
    pub limited_place: u8,
    /// How many of them, the best by record.
    pub limited_count: u8,
    /// A group stage not filled up with the best ranked clubs in no cup.
    pub no_fill: bool,
}

/// A round's kind (upstream `K_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundKind {
    /// Ties.
    Knockout,
    /// Groups, each a round robin.
    Groups,
}

/// How a level tie is decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TieLevel {
    /// Penalties.
    Penalties,
    /// Extra time, then penalties.
    ExtraTime,
    /// Away goals, then penalties (the CAF's).
    AwayGoals,
    /// Away goals, then extra time (no away goals in it), then penalties (CONCACAF's).
    AwayGoalsExtraTime,
}

/// A round's draw (upstream `D_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Draw {
    /// As entered.
    Order,
    /// The better ranked half against the other, drawn.
    Pots2,
    /// Clubs of one association against each other.
    SamePairs,
    /// The group winners against the other half, drawn.
    Seed12,
    /// As entered (a bracket's order).
    Bracket,
    /// Groups by pots.
    Groups,
    /// This cup's clubs best to worst against another's worst to best.
    Cross,
    /// Each club in its slot (a stepladder).
    Slot,
    /// By the group places in each region (1 v 8, 2 v 7, ...).
    Place,
}

/// Which clubs of one association may not meet in a draw (upstream `A_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssociationRule {
    /// Any may.
    Any,
    /// None may.
    No,
    /// None may but a club that came through an earlier round.
    NoVia,
}

/// Where a round's clubs go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Route {
    /// Out.
    Out,
    /// The cup won.
    Champion,
    /// A round of a cup (its own or another).
    Round {
        /// The cup's index.
        cup: u8,
        /// The round's index.
        round: u8,
    },
}

/// A place of the access.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccessPlace {
    /// The cup's index.
    pub cup: u8,
    /// The round it enters.
    pub round: u8,
    /// The club that takes it.
    pub entrant: AccessEntrant,
}

/// The club an access place is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessEntrant {
    /// An association's club (one already in: the next one down its table).
    Association {
        /// The association's index.
        association: u8,
        /// Which.
        club: AccessClub,
    },
    /// A guest club, by its index.
    Guest(u8),
}

/// An association's club an access place is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessClub {
    /// Its league's champion.
    Champion,
    /// Its cup's winner.
    CupWinner,
    /// Its league's club at a place (2 on).
    Place(u8),
    /// Its best league club not yet in.
    Next,
    /// A split season's Apertura champion.
    Apertura,
    /// Its Clausura champion.
    Clausura,
}

/// A holder's place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HolderPlace {
    /// Whose holder.
    pub of: HolderOf,
    /// The cup it enters.
    pub cup: u8,
    /// Its round.
    pub round: u8,
    /// Its league place in that cup its own (the CAF's: no extra place for it).
    pub own: bool,
    /// Only in the editions of even years.
    pub even_only: bool,
    /// Only in those of odd years.
    pub odd_only: bool,
    /// Its slot (a stepladder's) or its side's rank key.
    pub slot: u8,
}

/// The cup a holder's place is for the holder of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HolderOf {
    /// A cup of the file's, by its index.
    Cup(u8),
    /// The UEFA Champions League's (the game's).
    Uefa,
}

/// A club's ranking points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RankedClub {
    /// The club.
    pub club: Club,
    /// Its points.
    pub points: u16,
}

/// The places a test build forces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForcedPlaces {
    /// The career club into a cup's round, none for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<ForcedEntry>,
    /// The career club into a second cup's round as well, none for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<ForcedRound>,
    /// The career club's place in its group stage, none for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_place: Option<u8>,
}

/// The career club forced into a cup's round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForcedEntry {
    /// The round.
    pub at: ForcedRound,
    /// In the place of the entrant of its confederation (the one of the most cups shared with
    /// its association).
    pub replacing: bool,
}

/// A cup's round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForcedRound {
    /// The cup's index.
    pub cup: u8,
    /// The round's index.
    pub round: u8,
}

/// A guest club.
pub type GuestClub = ContinentalClub;

impl RulesFile for ContinentalCups {
    const FILE_NAME: &'static str = "continental_cups.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    /// A knockout round of `month`, its winners to `winners`.
    fn knockout(month: u8, winners: Route) -> ContinentalRound {
        ContinentalRound {
            kind: RoundKind::Knockout,
            legs: 2,
            level: TieLevel::AwayGoals,
            neutral: false,
            draw: Draw::Pots2,
            rule: AssociationRule::NoVia,
            groups: 0,
            group_size: 0,
            grounds: 0,
            month,
            winners,
            losers: Route::Out,
            places: [Route::Out; 4],
            holder_first: false,
            main: false,
            field: 16,
            league_stage: 0,
            league_stage_to: Route::Out,
            limited_place: 0,
            limited_count: 0,
            no_fill: false,
        }
    }

    fn cups() -> ContinentalCups {
        let club = |file, ordinal| Club { file, ordinal };
        ContinentalCups {
            tie_comp_id: 242,
            main_comp_id: 243,
            groups_template: SymbolId("_euroCup".to_owned()),
            knockout_template: SymbolId("_cupWinnersCup".to_owned()),
            associations: vec![
                Association {
                    file: 43,
                    region: None,
                },
                Association {
                    file: 70,
                    region: Some(1),
                },
            ],
            cups: vec![ContinentalCup {
                names: ["CAF CHAMPIONS LEAGUE".to_owned(), "CAF CL".to_owned()],
                confederation: Confederation::Caf,
                rank: 0,
                contest: true,
                contest_id: Some(218),
                round_names: [0, 1, 2, 6, 7, 8, 0, 0],
                first_holder: Some(ContinentalClub {
                    club: club(70, 2),
                    association: 1,
                    strength: 1200,
                }),
                rounds: vec![
                    knockout(9, Route::Round { cup: 0, round: 1 }),
                    knockout(10, Route::Champion),
                ],
            }],
            access: vec![
                AccessPlace {
                    cup: 0,
                    round: 0,
                    entrant: AccessEntrant::Association {
                        association: 0,
                        club: AccessClub::Place(3),
                    },
                },
                AccessPlace {
                    cup: 0,
                    round: 0,
                    entrant: AccessEntrant::Guest(0),
                },
            ],
            holders: vec![HolderPlace {
                of: HolderOf::Uefa,
                cup: 0,
                round: 1,
                own: false,
                even_only: true,
                odd_only: false,
                slot: 5,
            }],
            ranking: vec![RankedClub {
                club: club(43, 0),
                points: 1343,
            }],
            guests: vec![ContinentalClub {
                club: club(189, 0),
                association: 36,
                strength: 123,
            }],
            world_files: vec![0, 1, 2],
            forced: None,
        }
    }

    #[test]
    fn it_reads_back_what_it_writes() {
        let text = write(&cups());
        assert_eq!(read::<ContinentalCups>(&text).expect("read"), cups());
        assert_eq!(write(&read::<ContinentalCups>(&text).expect("read")), text);
        let mut forced = cups();
        forced.forced = Some(ForcedPlaces {
            entry: Some(ForcedEntry {
                at: ForcedRound { cup: 0, round: 1 },
                replacing: true,
            }),
            second: None,
            group_place: Some(3),
        });
        let text = write(&forced);
        assert_eq!(read::<ContinentalCups>(&text).expect("read"), forced);
    }

    #[test]
    fn routes_entrants_and_holders_are_named() {
        let text = String::from_utf8(write(&cups())).expect("text");
        for name in [
            "\"champion\"",
            "\"round\": {",
            "\"place\": 3",
            "\"guest\": 0",
            "\"uefa\"",
            "\"away_goals\"",
            "\"no_via\"",
            "\"caf\"",
        ] {
            assert!(text.contains(name), "{name}");
        }
        assert!(!text.contains("\"forced\""), "no forced places left out");
        assert_eq!(
            text.matches("\"region\"").count(),
            1,
            "a region of none left out"
        );
    }

    #[test]
    fn a_key_it_does_not_know_is_an_error() {
        let text = String::from_utf8(write(&cups())).expect("text").replacen(
            "\"legs\"",
            "\"seed\": 2, \"legs\"",
            1,
        );
        assert!(read::<ContinentalCups>(text.as_bytes()).is_err());
    }
}
