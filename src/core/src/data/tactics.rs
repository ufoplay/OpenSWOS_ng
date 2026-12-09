//! The built-in tactics: the twelve presets, and the other releases of those that have one
//! (upstream `bin/data_json/tactics/`).

use std::collections::BTreeMap;

use openswos_game_style::Release as StyleRelease;
use openswos_tac_resource::TeamTactics;
use openswos_tactics_json_resource::{Preset, PresetFile, Release};

use crate::career::career_start::{USER_TACTICS, user_tactics};
use crate::validation::{Invalid, Location, Problem, Problems};

/// The folder of the tactics files (upstream `bin/data_json/tactics/`).
pub const TACTICS_FOLDER: &str = "tactics";

/// The built-in tactics: every preset as OpenSWOS plays it, and the other releases given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetTactics(BTreeMap<PresetFile, TeamTactics>);

impl PresetTactics {
    /// The built-in tactics `files`, which must hold every preset's shipped release.
    ///
    /// # Errors
    ///
    /// [`Invalid`], each preset whose shipped release is missing.
    pub fn new(files: BTreeMap<PresetFile, TeamTactics>) -> Result<Self, Invalid> {
        let mut problems = Problems::default();
        let tactics = Self::build(files, &mut problems);
        problems.finish(tactics)
    }

    /// `preset` as OpenSWOS plays it (`<id>.json`).
    #[must_use]
    pub fn shipped(&self, preset: Preset) -> &TeamTactics {
        self.0
            .get(&PresetFile {
                preset,
                release: Release::Shipped,
            })
            .expect("validation requires every preset's shipped release")
    }

    /// The tactics of `file`, if given.
    #[must_use]
    pub fn get(&self, file: PresetFile) -> Option<&TeamTactics> {
        self.0.get(&file)
    }

    /// The session's tactics as the game starts them (upstream `_teamTacticsTable`'s slots
    /// after its start's `InitUserTactics`): the twelve presets in upstream's order, the four
    /// formations a release re-tuned (4-4-2, 4-3-3, 3-4-3, Sweep) the given release's
    /// (`TacticsData_SelectRelease`: the Amiga's the data OpenSWOS ships, the PC's the DOS
    /// release's), then the user slots as [`user_tactics`] begins them (the 4-4-2 and the
    /// sweeper given the 5-3-2's spots, each user slot the 4-4-2's, named `USER A` to `F`).
    /// The tactics being edited (upstream's nineteenth slot) are the menus', not the session's.
    #[must_use]
    pub fn session_table(&self, formations: StyleRelease) -> Vec<TeamTactics> {
        let release = match formations {
            StyleRelease::Amiga => Release::Shipped,
            StyleRelease::Dos => Release::Dos,
        };
        let mut table: Vec<TeamTactics> = Preset::ALL
            .iter()
            .map(|&preset| {
                self.get(PresetFile { preset, release })
                    .unwrap_or_else(|| self.shipped(preset))
                    .clone()
            })
            .collect();
        let four = table
            .first()
            .cloned()
            .expect("the presets' first, the 4-4-2");
        table.extend(std::iter::repeat_n(four, USER_TACTICS));
        user_tactics(&mut table).expect("the presets and the user slots");
        table
    }

    /// The tactics given, which must hold every preset's shipped release (each missing one
    /// reported).
    pub(crate) fn build(
        files: BTreeMap<PresetFile, TeamTactics>,
        problems: &mut Problems,
    ) -> Option<Self> {
        let mut complete = true;
        for preset in Preset::ALL {
            let file = PresetFile {
                preset,
                release: Release::Shipped,
            };
            if !files.contains_key(&file) {
                problems.push(
                    Location::file(&format!("{TACTICS_FOLDER}/{}", file.file_name())),
                    Problem::MissingFile,
                );
                complete = false;
            }
        }
        complete.then_some(Self(files))
    }
}

#[cfg(test)]
mod tests {
    use openswos_common::Tactics;

    use super::*;
    use crate::fixture::tactics;

    /// The 5-3-2's ninth and tenth outfield players' spots, which `InitUserTactics` gives the
    /// 4-4-2.
    const TAKEN_SPOTS: std::ops::Range<usize> = 8..10;

    /// The built-in tactics.
    fn presets() -> PresetTactics {
        PresetTactics::new(tactics()).expect("every preset")
    }

    /// `tactics`' slot in the session's table.
    fn slot(tactics: Tactics) -> usize {
        usize::from(tactics as u8)
    }

    #[test]
    fn tactics_missing_a_preset_s_shipped_release_are_refused_naming_it() {
        let mut files = tactics();
        let missing = PresetFile {
            preset: Preset::ALL[1],
            release: Release::Shipped,
        };
        files.remove(&missing);
        let invalid = PresetTactics::new(files).expect_err("the 5-4-1 missing");
        assert_eq!(invalid.0.len(), 1, "{invalid}");
        assert!(
            invalid.to_string().contains(&missing.file_name()),
            "{invalid}"
        );
    }

    #[test]
    fn the_session_s_table_is_the_presets_then_the_user_slots_as_the_game_starts_them() {
        let presets = presets();
        let table = presets.session_table(StyleRelease::Amiga);
        assert_eq!(table.len(), Preset::ALL.len() + USER_TACTICS);
        let mut started: Vec<TeamTactics> = Preset::ALL
            .iter()
            .map(|&preset| presets.shipped(preset).clone())
            .collect();
        started.extend(std::iter::repeat_n(started[0].clone(), USER_TACTICS));
        let users = user_tactics(&mut started).expect("the user slots");
        assert_eq!(table, started);
        assert_eq!(table[slot(Tactics::UserA)], users[0]);
        assert_eq!(
            table[slot(Tactics::FourFourTwo)].players[TAKEN_SPOTS],
            table[slot(Tactics::FiveThreeTwo)].players[TAKEN_SPOTS],
            "the 4-4-2 given the 5-3-2's spots"
        );
    }

    #[test]
    fn the_pc_s_formations_are_the_dos_release_s_where_it_has_them() {
        let presets = presets();
        let table = presets.session_table(StyleRelease::Dos);
        let dos = |preset| {
            presets
                .get(PresetFile {
                    preset,
                    release: Release::Dos,
                })
                .expect("a DOS release")
        };
        assert_eq!(
            &table[slot(Tactics::FourThreeThree)],
            dos(Preset::FourThreeThree)
        );
        assert_eq!(
            &table[slot(Tactics::FiveFourOne)],
            presets.shipped(Preset::FiveFourOne),
            "a preset of no DOS release: the shipped one"
        );
        assert_ne!(
            table[slot(Tactics::FourThreeThree)],
            presets.session_table(StyleRelease::Amiga)[slot(Tactics::FourThreeThree)]
        );
    }
}
