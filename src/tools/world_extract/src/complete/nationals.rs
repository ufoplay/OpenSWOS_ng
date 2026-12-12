//! A classic world's national competitions' formats (upstream src/world_nationals.c
//! `WorldNationals_Install`, Europe 1984-85's): the World Cup's and the European
//! Championship's records as the install leaves them, their stages, round rules and a win's
//! points; the rest of each record as it is.

use std::collections::BTreeMap;

use openswos_competitions_json_resource::{CompetitionsDocument, CompetitionsFile, Round};
use openswos_oracle::tables::{NationalInstall, TournamentRecord};

use super::records::{round_rules, signed};
use crate::error::ExtractError;

/// The tournaments' file.
const TOURNAMENTS: &str = "tournaments.json";

/// The World Cup's record the install writes (`_worldCup2`).
const WORLD_CUP: &str = "_worldCup2";

/// The European Championship's (`_europeanChampionships2`).
const CHAMPIONSHIP: &str = "_europeanChampionships2";

/// Lays `install`'s formats over the World Cup's and the European Championship's records of
/// `competitions`: each its round captions' base, stages, reserved byte, round rules and a
/// win's points (byte 12, `awayGoalsMode`), as `WorldNationals_Install` writes them.
pub(super) fn install_formats(
    competitions: &mut BTreeMap<String, CompetitionsDocument>,
    install: &NationalInstall,
) -> Result<(), ExtractError> {
    let Some(CompetitionsFile::Tournaments(file)) = competitions
        .get_mut(TOURNAMENTS)
        .map(|document| &mut document.file)
    else {
        return Err(ExtractError::NoCompetitionFile(TOURNAMENTS));
    };
    for (id, record) in [
        (WORLD_CUP, &install.world_cup),
        (CHAMPIONSHIP, &install.championship),
    ] {
        let tournament = file
            .competitions
            .iter_mut()
            .find(|tournament| tournament.id.as_str() == id)
            .ok_or(ExtractError::NoRecord(id))?;
        let TournamentRecord {
            round_string_base,
            rounds,
            reserved,
            round_rule_flags,
            away_goals_mode,
            ..
        } = record;
        tournament.round_string_base = signed(*round_string_base);
        tournament.rounds = rounds
            .iter()
            .map(|&[teams, groups, a_group]| Round {
                team_count: signed(teams),
                group_count: signed(groups),
                team_group_count: signed(a_group),
            })
            .collect();
        tournament.header_reserved = signed(*reserved);
        tournament.round_rule_flags = round_rules(round_rule_flags);
        tournament.away_goals_mode = signed(*away_goals_mode);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_oracle::tables::CompiledNational;
    use openswos_test_utils::world_1996_97_path;

    use super::*;
    use crate::assemble::committed;
    use crate::complete::records::tests::base;

    /// A tournament record of `rounds` stages, `rules` round rules and `points` a win.
    fn record(rounds: Vec<[i8; 3]>, rules: Vec<i8>, points: i8) -> TournamentRecord {
        TournamentRecord {
            comp: base(),
            seeding_type: 0,
            menu_state: 0,
            play_each_team: 1,
            away_goals_mode: points,
            subs_and_points_for_win: 53,
            round_string_base: 3,
            rounds,
            reserved: 0,
            round_rule_flags: rules,
            names: vec![None, None],
            team_seed_list: Vec::new(),
        }
    }

    fn install() -> NationalInstall {
        NationalInstall {
            national: CompiledNational {
                records: Vec::new(),
                counted: 0,
                job_offer_pick: 0,
                drawn: 0,
                nationalities: Vec::new(),
                hiring: (0, 0),
                picks: Vec::new(),
                world_groups: [0; 8],
                championship_groups: [0; 8],
                kinds: Vec::new(),
                cycles: Vec::new(),
                tours: Default::default(),
            },
            world_cup: record(vec![[24, 6, 4]], vec![0, 20], 2),
            championship: record(vec![[8, 2, 4], [4, 0, 4]], vec![0, 0, 20, 20, 0, 0], 2),
        }
    }

    #[test]
    fn the_formats_are_the_install_s_the_rest_as_it_is() {
        let mut competitions = committed(&world_1996_97_path())
            .expect("the committed package")
            .competitions;
        let before = competitions.clone();
        install_formats(&mut competitions, &install()).expect("installed");
        let tournament = |competitions: &BTreeMap<String, CompetitionsDocument>, id: &str| {
            let Some(CompetitionsFile::Tournaments(file)) =
                competitions.get(TOURNAMENTS).map(|document| &document.file)
            else {
                panic!("the tournaments");
            };
            file.competitions
                .iter()
                .find(|tournament| tournament.id.as_str() == id)
                .cloned()
                .expect("the record")
        };
        let championship = tournament(&competitions, CHAMPIONSHIP);
        assert_eq!(championship.rounds.len(), 2);
        assert_eq!(championship.away_goals_mode, signed(2), "a win's points");
        assert_eq!(championship.round_string_base, signed(3));
        let was = tournament(&before, CHAMPIONSHIP);
        assert_eq!(championship.comp, was.comp, "the rest as it was");
        assert_eq!(championship.team_seed_list, was.team_seed_list);
        assert_eq!(tournament(&competitions, WORLD_CUP).rounds.len(), 1);
        assert_eq!(
            tournament(&competitions, "_worldCup"),
            tournament(&before, "_worldCup"),
            "the template as it is"
        );
    }

    #[test]
    fn a_world_without_the_records_is_refused() {
        let mut competitions = BTreeMap::new();
        assert!(matches!(
            install_formats(&mut competitions, &install()),
            Err(ExtractError::NoCompetitionFile(TOURNAMENTS))
        ));
    }
}
