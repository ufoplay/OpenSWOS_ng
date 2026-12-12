//! A knockout of a world, resolved from the world's data (docs/PLAN.md M5 #4c): what
//! [`start_cup`](openswos_competition::cup::start_cup) takes, as upstream's `InitDIYCupFromRecord` finds it for a
//! record: the cup's name (the record's first, else the world's default), the country's
//! adjective before it unless the competition is a national teams' one, the reset's name, the
//! suspensions' track. A world's slot's cup (M8 #6e4b: upstream src/world_cupd.c,
//! src/world_supercup.c, src/ic2026.c `make_record`, src/world_cupd.c `make_cup64`) resolved
//! over its world's header play-off.

use openswos_common::TeamFileNumber;

use crate::{CompetitionRef, CupRef, Source, World};
use openswos_competition::cup::{CUP_ROUND_RULES, CupRecord, CupStart, RecordError};
use openswos_competition::slot_cup::{BuiltCup, SlotCup};
use openswos_competition::start::Pitch;
use openswos_competition::world_playoff::ContestRecord;

/// A slot's cup's draw: its clubs paired as listed (`seedReorderFlag` 1).
const SEEDS_KEPT: i8 = 1;

/// A slot's cup's rounds' captions' base (`roundStringBase` 1).
const ROUND_NAMES_FROM: i8 = 1;

/// A world's cup or play-off, with what the world resolves for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldKnockout {
    /// The record.
    record: CupRecord,
    /// Its name.
    name: Vec<u8>,
    /// The country's adjective before it.
    prefix: Option<Vec<u8>>,
    /// The name the reset writes first.
    default_name: Vec<u8>,
    /// Whether its suspensions are the continental track's.
    continental: bool,
}

/// The record of the world's header play-off its slots' cups are written over
/// ([`World::slot_header`]: upstream's `_div1Playoffs`).
///
/// # Errors
///
/// [`RecordError::NoSlotHeader`] for a world naming none; the play-off's record's.
pub fn slot_header(world: &World) -> Result<CupRecord, RecordError> {
    let header = world.slot_header().ok_or(RecordError::NoSlotHeader)?;
    CupRecord::from_playoff(&world.playoff(header).record)
}

impl WorldKnockout {
    /// `competition`, played from `source`, in `world`.
    ///
    /// The name is the record's first when its name table has one, else the world's default
    /// cup name (upstream `comp_name_table`, `_aCup_0`). The country's adjective comes before
    /// it unless the competition is a national teams' one ([`World::name_prefix`]).
    ///
    /// # Errors
    ///
    /// [`RecordError`] when the competition is no knockout (a league, a tournament, a cup
    /// played as a league), or states more round rules than its record holds.
    pub fn resolve(
        world: &World,
        competition: CompetitionRef,
        source: Source,
    ) -> Result<Self, RecordError> {
        let (record, names) = match competition {
            CompetitionRef::Cup(cup) => {
                let cup = world.cup(cup);
                (CupRecord::from_cup(&cup.record)?, &cup.names)
            }
            CompetitionRef::Playoff(playoff) => {
                let playoff = world.playoff(playoff);
                (CupRecord::from_playoff(&playoff.record)?, &playoff.names)
            }
            CompetitionRef::League(_) | CompetitionRef::Tournament(_) => {
                let id = world.competition_id(competition).as_str().to_owned();
                return Err(RecordError::NotAKnockout(id));
            }
        };
        let name = match names.first() {
            Some(Some(name)) => name.clone(),
            Some(None) | None => world.texts().cup_name().to_vec(),
        };
        Ok(Self {
            record,
            name,
            prefix: world.name_prefix(competition, source).map(<[u8]>::to_vec),
            default_name: world.texts().cup_reset_name().to_vec(),
            continental: world.is_continental(competition, source),
        })
    }

    /// A world's slot's cup `cup` (upstream `make_record`, `make_cup64`): its record written
    /// over the header of the world's play-off its slots' cups name ([`World::slot_header`]),
    /// whose substitutes it keeps; its clubs paired as listed, no away goals, no rounds forced,
    /// its rounds' captions from 1. Its first name, its country's adjective before it (none for
    /// a cup of no country, `team_number` -1: upstream's `_countriesTable[255]` holds none), the
    /// reset's name; its suspensions' track the cup's (its record is in no class).
    ///
    /// # Errors
    ///
    /// [`RecordError::NoSlotHeader`] for a world naming no header play-off;
    /// [`RecordError::TooManyRules`] for more round rules than a cup's record holds.
    pub fn slot_cup(world: &World, cup: &SlotCup) -> Result<Self, RecordError> {
        let header = slot_header(world)?;
        Self::of(world, cup, (header.substitutes, false))
    }

    /// The career club's contest's record `contest` for the career's slot 4 (upstream
    /// src/world_playoff.c `make_record`): its first name, its country's adjective before it, the
    /// reset's name; its suspensions' track the domestic one (its competition id none of
    /// upstream's `continental_record`'s).
    #[must_use]
    pub fn contest(world: &World, contest: &ContestRecord) -> Self {
        let [name, _] = &contest.names;
        Self {
            record: contest.record.clone(),
            name: name.as_bytes().to_vec(),
            prefix: world
                .adjective(TeamFileNumber(contest.country))
                .map(<[u8]>::to_vec),
            default_name: world.texts().cup_reset_name().to_vec(),
            continental: false,
        }
    }

    /// A cup `built` a world's component builds from nothing, of its own substitutes (upstream
    /// src/uefa_coef.c `make_tie`'s `subsAndPointsForWin`) and away goals' rule (src/conti_season.c
    /// `make_tie`'s `awayGoalsMode`), as [`Self::slot_cup`] builds it otherwise.
    ///
    /// # Errors
    ///
    /// [`RecordError::TooManyRules`] for more round rules than a cup's record holds.
    pub fn built(world: &World, built: &BuiltCup) -> Result<Self, RecordError> {
        Self::of(world, &built.cup, (built.substitutes, built.away_goals))
    }

    /// A world's component's knockout of record `record` and name `name`, written over the
    /// record of the world's cup `template` (upstream src/conti_season.c `make_main`'s
    /// `s_knockout`, a record in no class): its template's country's adjective before its name
    /// (none for none, `team_number` -1), the reset's name, its suspensions' track the
    /// continental one when `continental` (upstream `continental_record`'s ids).
    #[must_use]
    pub fn written_over(
        world: &World,
        template: CupRef,
        record: CupRecord,
        (name, continental): (&[u8], bool),
    ) -> Self {
        let header = &world.cup(template).record.comp;
        Self {
            record,
            name: name.to_vec(),
            prefix: world
                .adjective(TeamFileNumber(header.team_number.byte()))
                .map(<[u8]>::to_vec),
            default_name: world.texts().cup_reset_name().to_vec(),
            continental,
        }
    }

    /// A cup `cup` of `substitutes`, decided on away goals or not.
    fn of(
        world: &World,
        cup: &SlotCup,
        (substitutes, away_goals): (u8, bool),
    ) -> Result<Self, RecordError> {
        let [name, _] = &cup.names;
        if cup.round_rules.len() > CUP_ROUND_RULES {
            return Err(RecordError::TooManyRules {
                id: name.clone(),
                rules: cup.round_rules.len(),
                room: CUP_ROUND_RULES,
            });
        }
        let mut round_rules = cup.round_rules.clone();
        round_rules.resize(CUP_ROUND_RULES, 0);
        let [begin_month, end_month] = cup.weeks.map(u8::cast_signed);
        let record = CupRecord {
            comp_id: cup.comp_id,
            begin_month,
            end_month,
            seed_reorder: SEEDS_KEPT,
            num_rounds_override: 0,
            teams: i8::try_from(cup.teams.len()).unwrap_or(i8::MAX),
            away_goals_mode: i8::from(away_goals),
            substitutes,
            round_string_base: ROUND_NAMES_FROM,
            round_rules,
        };
        Ok(Self {
            record,
            name: name.as_bytes().to_vec(),
            prefix: world
                .adjective(TeamFileNumber(cup.team_number.cast_unsigned()))
                .map(<[u8]>::to_vec),
            default_name: world.texts().cup_reset_name().to_vec(),
            continental: cup.continental,
        })
    }

    /// What [`start_cup`](openswos_competition::cup::start_cup) takes for it, on the session's `pitch`.
    #[must_use]
    pub fn start(&self, pitch: Pitch) -> CupStart<'_> {
        CupStart {
            record: &self.record,
            name: &self.name,
            prefix: self.prefix.as_deref(),
            default_name: &self.default_name,
            continental: self.continental,
            pitch,
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_competitions_json_resource::SymbolId;
    use openswos_world_rules_resource::SimulatedCups;

    use super::*;
    use crate::fixture::{ENGLAND, package, package_with};

    fn resolved(world: &World, id: &str, source: Source) -> Result<WorldKnockout, RecordError> {
        let competition = world
            .competition(&SymbolId(id.to_owned()))
            .expect("a competition");
        WorldKnockout::resolve(world, competition, source)
    }

    #[test]
    fn a_cup_without_names_takes_the_default_and_its_countrys_adjective() {
        let world = World::from_package(&package()).expect("a valid world");
        let cup = resolved(&world, "_albanianCup", Source::Record).expect("resolved");
        let start = cup.start(Pitch::Seasonal);
        assert_eq!(start.name, b"CUP");
        assert_eq!(start.prefix, Some(&b"ALBANIAN"[..]));
        assert_eq!(start.default_name, b"DIY CUP");
        assert!(!start.continental);
        assert_eq!(start.record.comp_id, 109);
        assert_eq!(start.record.round_rules, [0x54, 0, 0, 0, 0, 0]);
        assert_eq!(start.pitch, Pitch::Seasonal);
    }

    #[test]
    fn a_cup_with_names_takes_its_first() {
        let world = World::from_package(&package()).expect("a valid world");
        let cup = resolved(&world, "_cupWinnersCup", Source::Record).expect("resolved");
        assert_eq!(cup.name, b"EUROPEAN CUP WINNERS' CUP");
        assert_eq!(cup.prefix, None, "a record of no country");
        let mut package = package_with(&[(
            "cups.json",
            r#""name": ["_aEuropeanCupWin", "_aEuroCwCup"]"#,
            r#""name": [null, "_aEuroCwCup"]"#,
        )]);
        let classes = package
            .rules
            .competition_classes
            .as_mut()
            .expect("the classes");
        classes
            .continental
            .push(SymbolId("_cupWinnersCup".to_owned()));
        let world = World::from_package(&package).expect("a valid world");
        let cup = resolved(&world, "_cupWinnersCup", Source::Record).expect("resolved");
        assert_eq!(cup.name, b"CUP", "no first name: the default");
        assert!(cup.continental);
    }

    #[test]
    fn a_playoff_is_a_knockout_of_its_record() {
        let mut package = package();
        let world = World::from_package(&package).expect("a valid world");
        let playoff = resolved(&world, "_div1Playoffs", Source::Record).expect("resolved");
        let start = playoff.start(Pitch::Type(2));
        assert_eq!(start.name, b"DIVISION 1 PLAY-OFFS");
        assert_eq!(start.prefix, Some(&b"ENGLISH"[..]));
        assert_eq!(start.record.teams, 4);
        assert_eq!(
            start.record.substitutes, 0x33,
            "its bench where a cup's points are"
        );
        assert_eq!(start.record.round_rules, [0x94, 0]);
        let classes = package
            .rules
            .competition_classes
            .as_mut()
            .expect("the classes");
        classes
            .national_teams
            .push(SymbolId("_div1Playoffs".to_owned()));
        let world = World::from_package(&package).expect("a valid world");
        let playoff = resolved(&world, "_div1Playoffs", Source::Record).expect("resolved");
        assert_eq!(playoff.prefix, None, "a national teams' competition");
    }

    #[test]
    fn a_slot_s_cup_is_written_over_its_world_s_header_play_off() {
        let mut package = package();
        let cup = SlotCup {
            comp_id: 201,
            team_number: ENGLAND.0.cast_signed(),
            weeks: [60, 64],
            round_rules: vec![0x84],
            names: ["SERIE D CUP".to_owned(), "SD CUP".to_owned()],
            teams: vec![0x0800, 0x0801],
            continental: false,
        };
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(
            WorldKnockout::slot_cup(&world, &cup),
            Err(RecordError::NoSlotHeader)
        );
        package.rules.simulated_cups = Some(SimulatedCups {
            level_cup: None,
            first_season_cup: None,
            slot_header: Some(SymbolId("_div1Playoffs".to_owned())),
        });
        let world = World::from_package(&package).expect("a valid world");
        let resolved = WorldKnockout::slot_cup(&world, &cup).expect("resolved");
        let start = resolved.start(Pitch::Seasonal);
        assert_eq!(
            start.record,
            &CupRecord {
                comp_id: 201,
                begin_month: 60,
                end_month: 64,
                seed_reorder: 1,
                num_rounds_override: 0,
                teams: 2,
                away_goals_mode: 0,
                substitutes: 0x33,
                round_string_base: 1,
                round_rules: vec![0x84, 0, 0, 0, 0, 0],
            },
            "the play-off's substitutes kept"
        );
        assert_eq!(start.name, b"SERIE D CUP");
        assert_eq!(start.prefix, Some(&b"ENGLISH"[..]));
        assert_eq!(start.default_name, b"DIY CUP");
        assert!(!start.continental);
        let no_country = SlotCup {
            team_number: -1,
            ..cup.clone()
        };
        let resolved = WorldKnockout::slot_cup(&world, &no_country).expect("resolved");
        assert_eq!(resolved.prefix, None, "a cup of no country");
        let continental = SlotCup {
            continental: true,
            ..cup.clone()
        };
        let resolved = WorldKnockout::slot_cup(&world, &continental).expect("resolved");
        assert!(resolved.continental, "the continental track");
        let past = SlotCup {
            round_rules: vec![0x04; CUP_ROUND_RULES + 1],
            ..cup
        };
        assert_eq!(
            WorldKnockout::slot_cup(&world, &past),
            Err(RecordError::TooManyRules {
                id: "SERIE D CUP".to_owned(),
                rules: CUP_ROUND_RULES + 1,
                room: CUP_ROUND_RULES,
            })
        );
    }

    #[test]
    fn the_header_is_its_world_s_play_off_s_record_and_a_contest_is_domestic() {
        let mut package = package();
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(slot_header(&world), Err(RecordError::NoSlotHeader));
        package.rules.simulated_cups = Some(SimulatedCups {
            level_cup: None,
            first_season_cup: None,
            slot_header: Some(SymbolId("_div1Playoffs".to_owned())),
        });
        let world = World::from_package(&package).expect("a valid world");
        let header = slot_header(&world).expect("the header");
        assert_eq!(header.substitutes, 0x33);
        let record = CupRecord {
            num_rounds_override: 2,
            teams: 64,
            ..header
        };
        let contest = ContestRecord {
            record: record.clone(),
            names: ["PLAY-OFF SERIE C".to_owned(), "PLAY-OFF".to_owned()],
            country: ENGLAND.0,
            teams: vec![0x0800, 0x0801],
        };
        let resolved = WorldKnockout::contest(&world, &contest);
        let start = resolved.start(Pitch::Seasonal);
        assert_eq!(start.record, &record);
        assert_eq!(start.name, b"PLAY-OFF SERIE C");
        assert_eq!(start.prefix, Some(&b"ENGLISH"[..]));
        assert_eq!(start.default_name, b"DIY CUP");
        assert!(!start.continental);
    }

    #[test]
    fn a_built_cup_takes_its_own_substitutes_and_needs_no_header() {
        let world = World::from_package(&package()).expect("a valid world");
        let cup = SlotCup {
            comp_id: 239,
            team_number: -1,
            weeks: [0x31, 0x33],
            round_rules: vec![0x94],
            names: ["QUAL. CL".to_owned(), "Q CL".to_owned()],
            teams: vec![0x0800, 0x0F01],
            continental: true,
        };
        let built = BuiltCup {
            cup,
            substitutes: 0x35,
            away_goals: true,
        };
        let resolved = WorldKnockout::built(&world, &built).expect("built");
        let start = resolved.start(Pitch::Seasonal);
        assert_eq!(start.record.substitutes, 0x35);
        assert_eq!(start.record.teams, 2);
        assert_eq!(start.record.seed_reorder, 1);
        assert_eq!(start.record.away_goals_mode, 1);
        assert_eq!(start.name, b"QUAL. CL");
        assert_eq!(start.prefix, None);
        assert!(start.continental);
    }

    #[test]
    fn only_a_knockout_is_resolved() {
        let world = World::from_package(&package()).expect("a valid world");
        for id in ["_albanianLeague", "_friendly", "_euroCup"] {
            assert_eq!(
                resolved(&world, id, Source::Record),
                Err(RecordError::NotAKnockout(id.to_owned())),
                "{id}"
            );
        }
    }
}
