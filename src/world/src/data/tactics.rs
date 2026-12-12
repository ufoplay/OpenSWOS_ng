//! The built-in tactics: the twelve presets, and the other releases of those that have one
//! (upstream `bin/data_json/tactics/`); SWOS 2020's improved set, which the CPU tactics option
//! plays (upstream src/tactics_expert.c).

use std::collections::BTreeMap;

use openswos_game_style::Release as StyleRelease;
use openswos_tac_resource::TeamTactics;
use openswos_tactics_json_resource::{Preset, PresetFile, Release};

use crate::validation::{Invalid, Location, Problem, Problems};
use openswos_sim::user_tactics::{USER_TACTICS, take_spots, user_tactics};

/// The folder of the tactics files (upstream `bin/data_json/tactics/`).
pub(crate) const TACTICS_FOLDER: &str = "tactics";

/// The built-in formations a session plays (upstream src/tactics_expert.c, SWOS.ini's
/// `[gameplay] cpu_tactics`, off by default): the game's own, or SWOS 2020's improved set
/// (its IMPROVED CPU TACTICS, the SWOS United Launcher's "Expert"), every team's alike, the
/// computer's and the player's. Upstream plays the game's own in a match online or run by a
/// test rig or the career's autopilot whatever the option says (`TacticsExpert_MatchBegin`):
/// the caller chooses so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuTactics {
    /// The game's own formations (`normal`).
    Normal,
    /// SWOS 2020's improved set (`expert`).
    Expert,
}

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
    /// With `cpu` [`CpuTactics::Expert`], the twelve presets are SWOS 2020's improved set
    /// (`TacticsExpert_Set`: their own names, the 4-4-2 and the sweeper given its 5-3-2's
    /// spots; a preset of no such file the game's own), the user slots still the game's own
    /// 4-4-2's. The tactics being edited (upstream's nineteenth slot) are the menus', not the
    /// session's.
    #[must_use]
    pub fn session_table(&self, formations: StyleRelease, cpu: CpuTactics) -> Vec<TeamTactics> {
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
        match cpu {
            CpuTactics::Normal => {}
            CpuTactics::Expert => {
                let mut set: Vec<TeamTactics> = Preset::ALL
                    .iter()
                    .zip(&table)
                    .map(|(&preset, own)| {
                        self.get(PresetFile {
                            preset,
                            release: Release::Expert,
                        })
                        .unwrap_or(own)
                        .clone()
                    })
                    .collect();
                take_spots(&mut set);
                table[..set.len()].clone_from_slice(&set);
            }
        }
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
        let table = presets.session_table(StyleRelease::Amiga, CpuTactics::Normal);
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
    fn the_expert_cpu_tactics_are_swos_2020_s_set_but_the_user_slots() {
        let presets = presets();
        let own = presets.session_table(StyleRelease::Dos, CpuTactics::Normal);
        let table = presets.session_table(StyleRelease::Dos, CpuTactics::Expert);
        let expert = |preset| {
            presets
                .get(PresetFile {
                    preset,
                    release: Release::Expert,
                })
                .expect("SWOS 2020's")
        };
        assert_eq!(&table[slot(Tactics::Attack)], expert(Preset::Attack));
        assert_eq!(table[slot(Tactics::Attack)].name.as_bytes()[..4], *b"3241");
        let four = &table[slot(Tactics::FourFourTwo)];
        assert_ne!(four, expert(Preset::FourFourTwo), "given the 5-3-2's spots");
        for taker in [Tactics::FourFourTwo, Tactics::Sweep] {
            assert_eq!(
                table[slot(taker)].players[TAKEN_SPOTS],
                expert(Preset::FiveThreeTwo).players[TAKEN_SPOTS],
                "{taker:?}"
            );
        }
        assert_eq!(
            table[slot(Tactics::UserA)..],
            own[slot(Tactics::UserA)..],
            "the user slots the game's own 4-4-2's"
        );
        // A preset of no improved file: the game's own.
        let mut files = tactics();
        files.remove(&PresetFile {
            preset: Preset::Attack,
            release: Release::Expert,
        });
        let partial = PresetTactics::new(files).expect("every preset");
        assert_eq!(
            partial.session_table(StyleRelease::Dos, CpuTactics::Expert)[slot(Tactics::Attack)],
            own[slot(Tactics::Attack)]
        );
    }

    #[test]
    fn the_pc_s_formations_are_the_dos_release_s_where_it_has_them() {
        let presets = presets();
        let table = presets.session_table(StyleRelease::Dos, CpuTactics::Normal);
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
            presets.session_table(StyleRelease::Amiga, CpuTactics::Normal)
                [slot(Tactics::FourThreeThree)]
        );
    }
}
