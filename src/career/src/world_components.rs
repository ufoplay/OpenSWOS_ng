//! A world's components in a career's session (docs/PLAN.md M8 #6l): the hooks the career's
//! steps call ([`CareerComponents`] and the rest), each acting on the world's parts of the
//! career's state ([`WorldParts`](super::state::WorldParts)) as upstream's world components act
//! on their globals, and each only where the world's data has the component: a world without
//! one (World 1996-97 has none) is left as it is. What the components keep between calls and
//! never save is the session's ([`WorldSession`]); the settings a career begins with are the
//! player's ([`CareerSettings`]).

use openswos_common::{BugFixes, TeamFileNumber};
use openswos_competition::codes::GameKind;
use openswos_world_rules_resource::{ContestNames, FinanceSettings};

use super::init_career::CareerComponents;
use super::national_cycles::GroupCopies;
use super::national_season::TourName;
use super::params::CareerParams;
use super::record_lines::write_record_lines;
use super::retired_rows::SlotNames;
use super::roster::WorldSquad;
use super::season_end::Quaternary;
use super::season_flow::FlowComponents;
use super::season_record::RecordComponents;
use super::squads::extras::TeamExtras;
use super::squads::{ExtrasCache, Replacements, WorldSquads};
use super::state::{CareerState, CareerStateError};
use super::wages::{ClubWages, WageError, update_wage};
use super::world_hooks::WorldHookError;
use super::world_money::{FairPlay, PrizeState};
use openswos_competition::league_groups::Entering;
use openswos_competition::league_phase::Cards;
use openswos_competition::league_playoffs::season_end::FinalTables;
use openswos_competition::level_cup::LevelCupSession;
use openswos_competition::slot_cups::SlotHolders;
use openswos_competition::super_cup::{SuperCups, TieKind};
use openswos_competition::world_playoff::{LevelNames, StageTitles, TitlesRead};
use openswos_world::{NoSetting, REPLACEMENTS_SETTING, World};

/// What a world's components keep between a session's calls, never saved (upstream's statics a
/// load leaves; [`WorldParts::session`](super::state::WorldParts::session)): the squads of 30's
/// copies of the team files' players past their 16, the career's slots' holders, the level
/// cup's session, the places of the play-off's round laid out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorldSession {
    /// The squads of 30's kept copies (`SquadExtras_Changed` works them out again).
    pub extras: ExtrasCache,
    /// What holds the career's play-offs' and league cup's slots (`_diyCompetitionPtr`,
    /// `_tertiaryCompetitionPtr` as the slots' cups set them).
    pub holders: SlotHolders,
    /// What last season's end left for the level cup's draw (`s_end`, `s_ranked`).
    pub level_cup: LevelCupSession,
    /// The places of the career club's play-off's round laid out (`s_pairs`).
    pub pairs: i32,
    /// The first of its knockout components' failures in the engine, whose hooks answer
    /// nothing (upstream reads past its memory, or halts).
    pub failed: Option<WorldHookError>,
    /// The cards of the match the engine just played, by its clubs' team words (home, away),
    /// for its league phase's discipline (`LeaguePhase_GameStarting`'s match and its
    /// statistics), forgotten once read.
    pub played_cards: Option<((u16, u16), [Cards; 2])>,
    /// The career club's knockout contest's names (`s_kName`, `s_kShort`: kept until the next
    /// are), none before a build sets them.
    pub knockout_names: Option<ContestNames>,
    /// The group contests' names (`s_tieName`, `s_pName`), none before the session's first
    /// ([`LevelNames::of`] the world's).
    pub level_names: Option<LevelNames>,
    /// The contest the European cups' slot plays (`_quaternaryCompetitionPtr`), as the season's
    /// start or a load set it and a world's writes changed it since.
    pub quaternary: Option<Quaternary>,
    /// The slots the season's end lets enter its leagues with groups from below, until the next
    /// season's start places them (`s_enter`).
    pub entering: Entering,
    /// The final tables a country's season end gathers for its play-offs (`s_in`).
    pub finals: FinalTables,
    /// The qualifying groups' copies' rules a world's national cycles set (upstream's copies'
    /// bytes a fill or a refresh writes: `WorldNationals_FillWorldCupGroups`, …).
    pub national_groups: GroupCopies,
    /// The name the national coach's season gave its tour's copy, none before one
    /// (`_tourCopy`'s `name[0]`).
    pub tour: Option<TourName>,
    /// The names of the contests the career's slots hold (upstream's held pointers'
    /// `comp_name_table`), which a slot's retired calendar rows keep.
    pub slot_names: SlotNames,
}

/// The player's settings a world's career begins with: the Mod's money's switches (none in a
/// world without the money: [`World::finance_settings`]), whether the computer clubs'
/// replacements come from their squads (upstream's `cpu_replacements` setting `from squad`;
/// else INVENTED).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CareerSettings {
    /// The Mod's money's switches.
    pub finance: Option<FinanceSettings>,
    /// The computer clubs' replacements from their squads.
    pub replacements_from_squad: bool,
}

impl CareerSettings {
    /// The settings a career of `world` begins with when the player changes none: its money's
    /// switches by their defaults ([`World::finance_settings`] of none changed), the computer
    /// clubs' replacements INVENTED (a save's default, [`Replacements`]).
    #[must_use]
    pub fn of_world(world: &World) -> Self {
        Self {
            finance: world.finance().map(|finance| finance.defaults),
            replacements_from_squad: false,
        }
    }

    /// The settings a career of `world` begins with when the player's settings `changed` turn
    /// some on or off: its money's switches ([`World::finance_settings`]), the computer clubs'
    /// replacements FROM SQUAD as the last [`REPLACEMENTS_SETTING`] says (else INVENTED).
    ///
    /// # Errors
    ///
    /// [`NoSetting`] for a setting of no rule.
    pub fn changed(world: &World, changed: &[(String, bool)]) -> Result<Self, NoSetting> {
        Ok(Self {
            finance: world.finance_settings(changed)?,
            replacements_from_squad: changed
                .iter()
                .rev()
                .find(|(key, _)| key == REPLACEMENTS_SETTING)
                .is_some_and(|&(_, on)| on),
        })
    }
}

/// A world's components in a career's session: the world, the career's params, the player's
/// settings, the original's bugs fixed, the world's team files' players past their 16.
pub struct WorldComponents<'a, X> {
    /// The world.
    pub world: &'a World,
    /// The career's params.
    pub params: &'a CareerParams,
    /// The player's settings.
    pub settings: CareerSettings,
    /// The original's bugs the career is played without.
    pub fixes: BugFixes,
    /// The team files' players past their 16.
    pub extras: &'a X,
}

impl<X> Clone for WorldComponents<'_, X> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<X> Copy for WorldComponents<'_, X> {}

impl<X: TeamExtras> WorldComponents<'_, X> {
    /// `run` with the world's squads of 30 over the session's copies, out of `state` meanwhile.
    pub fn with_squads<T>(
        &self,
        state: &mut CareerState,
        run: impl FnOnce(&mut WorldSquads<'_, X>, &mut CareerState) -> T,
    ) -> T {
        let mut cache = std::mem::take(&mut state.world.session.extras);
        let ran = run(&mut WorldSquads::new(self.extras, &mut cache), state);
        state.world.session.extras = cache;
        ran
    }
}

/// The wages of the world's players: its squads of 30's and its B team's facts of each.
impl<X: TeamExtras> ClubWages for WorldComponents<'_, X> {
    fn reckon(&self, state: &mut CareerState, slot: usize) -> Result<(), WageError> {
        let facts = self.with_squads(state, |squads, state| squads.wage_facts(state, slot));
        update_wage(state, self.params, slot, facts)
    }
}

/// The career club's stage titles' reading in `world` (`WorldPlayoff_StageWins`' globals): its
/// team word (`_selTeamNumber`), its team file's country
/// (`World_FileCountry(_careerTeam.team.countryNumber)`), the world's seasons ended, the stage
/// titles `titles`.
fn read_with<'a>(state: &CareerState, world: &'a World, titles: &'a StageTitles) -> TitlesRead<'a> {
    let file = TeamFileNumber(state.club[0]);
    TitlesRead {
        leagues: world.play_off_rules(),
        club: state.scalars.sel_team_number,
        country: world.team_numbering().file_country(file).0,
        seasons: state.world.cups.seasons,
        titles,
    }
}

/// [`read_with`] the career's own stage titles.
fn titles_read<'a>(state: &'a CareerState, world: &'a World) -> TitlesRead<'a> {
    read_with(state, world, &state.world.stage_titles)
}

/// What the season's record asks of a world's components (upstream `SuperCup_RecordLine`,
/// `WorldPlayoff_TitleWon`, `LeaguePhase_IsCup(0)`, `Conti_TrophyBit`), read before the record is
/// filled: their globals are none the record changes ([`WorldComponents::record_facts`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecordFacts {
    /// The club won its league's Super Cup this season.
    pub national_super_cup_won: bool,
    /// It won the UEFA one.
    pub uefa_super_cup_won: bool,
    /// It won a title of its league after the league.
    pub title_won: bool,
    /// The European cups play league phases.
    pub league_phases: bool,
    /// The trophy's bit another confederation's cup won in the European cups' slot gives.
    pub conti_trophy_bit: Option<u8>,
}

impl RecordComponents for RecordFacts {
    fn super_cup_won(&self, cup: TieKind) -> bool {
        match cup {
            TieKind::National => self.national_super_cup_won,
            TieKind::Uefa => self.uefa_super_cup_won,
        }
    }

    fn title_won(&self) -> bool {
        self.title_won
    }

    fn league_phases(&self) -> bool {
        self.league_phases
    }

    fn conti_trophy_bit(&self) -> Option<u8> {
        self.conti_trophy_bit
    }
}

/// The season record's line of the Super Cup the career club won this season in `world`, the
/// UEFA one or its league's (`cup`), none (`SuperCup_RecordLine`).
fn super_cup_line<'a>(world: &'a World, state: &CareerState, cup: TieKind) -> Option<&'a str> {
    let cups = SuperCups {
        data: world.super_cups()?,
    };
    cups.record_line(
        &state.world.slot_cups.super_cup,
        state.world.cups.seasons,
        cup,
    )
}

impl<X> WorldComponents<'_, X> {
    /// What the season's record asks of the world's components now ([`RecordFacts`]).
    #[must_use]
    pub(crate) fn record_facts(&self, state: &CareerState) -> RecordFacts {
        let world = self.world;
        RecordFacts {
            national_super_cup_won: super_cup_line(world, state, TieKind::National).is_some(),
            uefa_super_cup_won: super_cup_line(world, state, TieKind::Uefa).is_some(),
            title_won: state.world.play_off.title_won(&titles_read(state, world)),
            league_phases: world.league_phases().format(0).is_some(),
            conti_trophy_bit: world.continental_cups().and_then(|cups| {
                state
                    .world
                    .conti
                    .trophy_bit(cups, state.scalars.euro_cup_slot_index)
            }),
        }
    }
}

impl<X> FlowComponents for WorldComponents<'_, X> {
    /// The play-off's lines of the career club's titles and the Super Cups won
    /// (`WorldPlayoff_RecordLines`) written into the season shown's record
    /// ([`write_record_lines`]), in a club's career only.
    fn record_lines(&mut self, state: &mut CareerState) -> Result<(), CareerStateError> {
        if GameKind::from(state.scalars.game_type) != GameKind::Career {
            return Ok(());
        }
        let world = self.world;
        let super_cups =
            [TieKind::National, TieKind::Uefa].map(|cup| super_cup_line(world, state, cup));
        let (play_off, titles) = (state.world.play_off.clone(), state.world.stage_titles);
        let read = read_with(state, world, &titles);
        let lines = play_off.record_lines(&read, super_cups);
        let mut extras = std::mem::take(&mut state.world.season_extras);
        let written = write_record_lines(state, &mut extras, &lines);
        state.world.season_extras = extras;
        written
    }
}

impl<X> CareerComponents for WorldComponents<'_, X> {
    /// Upstream's resets in its order (`InitCareer`): the pools, the cups' (the national ones,
    /// the level's, the Super Cups, the first season's, the summary), the UEFA coefficients and
    /// qualifying rounds' marks, the seasons' extra lines, the retired rows, the money (each
    /// switch as the settings say; a world without it keeps its own), the computer clubs'
    /// replacements as the settings say (nobody gone, nobody called up: the world's squad's), the
    /// league stages and the promedio, the stage titles, the SEASON
    /// WINNERS page, the other confederations' cups, the keepers' generator, the state
    /// championships; a world's own national competitions' World Cup holder
    /// (`WorldNationals_CareerStart`).
    fn career_started(&mut self, state: &mut CareerState) {
        if let Some(nationals) = self.world.national_competitions() {
            state.scalars.world_cup_host_team = nationals.holder;
        }
        let settings = self.settings;
        let parts = &mut state.world;
        parts.pools = Default::default();
        parts.cups = Default::default();
        parts.slot_cups = Default::default();
        parts.summary = Default::default();
        parts.coefficients.reset();
        parts.qualifying.state.mark = 0;
        parts.qualifying.state.bracket.clear();
        parts.season_extras = Default::default();
        parts.retired_rows = Default::default();
        if let Some(finance) = settings.finance {
            parts.money.prizes = PrizeState::new_career(finance.uefa_prizes);
            parts.money.fair_play = FairPlay::new_career(finance.financial_fair_play);
        }
        parts.squads.replacements = Replacements::new_career(settings.replacements_from_squad);
        parts.split.stages = Default::default();
        parts.season_end.promedio = Default::default();
        parts.stage_titles = Default::default();
        parts.season_end.winners.reset();
        parts.conti.reset();
        parts.keepers = Default::default();
        parts.states = Default::default();
    }

    fn stage_titles(&self, state: &CareerState) -> i16 {
        let wins = state
            .world
            .play_off
            .stage_wins(&titles_read(state, self.world));
        i16::try_from(wins).unwrap_or(i16::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::WorldSquad;
    use crate::roster::tests::career;
    use crate::season_extra::SeasonExtras;
    use crate::squads::{BTeamCall, BTeamCalls, Departed, DepartedPlayer, UsedSquad};
    use crate::world_money::Switch;
    use openswos_sim::{KeeperDraws, PLAYER_LEN};
    use openswos_world::fixture::package;

    /// Team files without players past their 16.
    struct NoExtras;

    impl TeamExtras for NoExtras {
        fn extras(&self, _: u8, _: u8) -> Vec<[u8; PLAYER_LEN]> {
            Vec::new()
        }

        fn born(&self, _: u8, _: u8) -> Vec<u16> {
            Vec::new()
        }
    }

    fn settings(finance: Option<FinanceSettings>) -> CareerSettings {
        CareerSettings {
            finance,
            replacements_from_squad: true,
        }
    }

    #[test]
    fn a_career_s_start_resets_the_world_s_parts_as_its_settings_say() {
        let world = World::from_package(&package()).expect("a valid world");
        let params = CareerParams::default();
        let mut state = career();
        let parts = &mut state.world;
        parts.keepers = KeeperDraws { seed: 9 };
        parts.season_extras.add(0, b"CUP", 1);
        parts.retired_rows.add((4, 0, 1), b"CUP", None);
        parts.cups.seasons = 3;
        parts.squads.departed = Departed::new(
            2,
            vec![DepartedPlayer {
                team: 1,
                index: 17,
                name: [0; openswos_team_resource::PLAYER_NAME_LEN],
            }],
        );
        parts.squads.replacements = Replacements::new(false, vec![UsedSquad { team: 1, mask: 1 }]);
        parts.squads.b_team = BTeamCalls::new(vec![BTeamCall {
            kind: 1,
            index: 0,
            team: 1,
            name: [0; openswos_team_resource::PLAYER_NAME_LEN],
        }]);
        parts.money.prizes.season = 4;
        let mut components = WorldComponents {
            world: &world,
            params: &params,
            settings: settings(Some(FinanceSettings {
                uefa_prizes: false,
                financial_fair_play: true,
            })),
            fixes: BugFixes::default(),
            extras: &NoExtras,
        };
        components.career_started(&mut state);
        components.with_squads(&mut state, |squads, state| squads.career_started(state));
        let parts = &state.world;
        assert_eq!(parts.keepers, KeeperDraws::default());
        assert_eq!(parts.season_extras, SeasonExtras::default());
        assert!(parts.retired_rows.rows().is_empty());
        assert_eq!(parts.cups.seasons, 0);
        assert!(parts.squads.departed.left().is_empty());
        assert_eq!(parts.squads.replacements, Replacements::new_career(true));
        assert!(parts.squads.b_team.called().is_empty());
        assert_eq!(parts.money.prizes, PrizeState::new_career(false));
        assert_eq!(parts.money.fair_play.on, Switch(1));
    }

    #[test]
    fn a_career_s_default_settings_are_its_world_s() {
        let world = World::from_package(&package()).expect("a valid world");
        let settings = CareerSettings::of_world(&world);
        assert_eq!(
            settings.finance,
            world.finance_settings(&[]).expect("no setting changed")
        );
        assert!(!settings.replacements_from_squad);
        assert_eq!(CareerSettings::changed(&world, &[]), Ok(settings));
    }

    #[test]
    fn a_career_s_settings_changed_are_the_player_s() {
        let world = World::from_package(&package()).expect("a valid world");
        let changed = |key: &str, on| (key.to_owned(), on);
        let settings = CareerSettings::changed(
            &world,
            &[
                changed(REPLACEMENTS_SETTING, true),
                changed("uefa_prizes", false),
            ],
        )
        .expect("settings of rules");
        assert!(settings.replacements_from_squad);
        assert_eq!(
            settings.finance,
            world
                .finance_settings(&[changed("uefa_prizes", false)])
                .expect("a money's setting")
        );
        let last = CareerSettings::changed(
            &world,
            &[
                changed(REPLACEMENTS_SETTING, true),
                changed(REPLACEMENTS_SETTING, false),
            ],
        )
        .expect("settings of rules");
        assert!(!last.replacements_from_squad, "the last one");
        assert_eq!(
            CareerSettings::changed(&world, &[changed("radar", true)]),
            Err(NoSetting("radar".to_owned()))
        );
    }

    #[test]
    fn a_world_without_the_money_keeps_its_own() {
        let world = World::from_package(&package()).expect("a valid world");
        let params = CareerParams::default();
        let mut state = career();
        state.world.money.prizes.season = 4;
        let kept = state.world.money;
        WorldComponents {
            world: &world,
            params: &params,
            settings: settings(None),
            fixes: BugFixes::default(),
            extras: &NoExtras,
        }
        .career_started(&mut state);
        assert_eq!(state.world.money, kept);
    }

    #[test]
    fn a_world_s_own_holder_holds_the_world_cup_at_the_start() {
        let mut package = package();
        package.rules.national_competitions =
            Some(openswos_world_rules_resource::NationalCompetitions {
                holder: 0x5017,
                points_for_win: 2,
                world_cup_teams: 24,
                cycles: Vec::new(),
            });
        let params = CareerParams::default();
        let mut state = career();
        state.scalars.world_cup_host_team = 0x5214;
        for (package, holder) in [
            (openswos_world::fixture::package(), 0x5214),
            (package, 0x5017),
        ] {
            let world = World::from_package(&package).expect("a valid world");
            WorldComponents {
                world: &world,
                params: &params,
                settings: settings(None),
                fixes: BugFixes::default(),
                extras: &NoExtras,
            }
            .career_started(&mut state);
            assert_eq!(state.scalars.world_cup_host_team, holder);
        }
    }

    #[test]
    fn no_stage_title_without_a_play_off() {
        let world = World::from_package(&package()).expect("a valid world");
        let params = CareerParams::default();
        let state = career();
        let components = WorldComponents {
            world: &world,
            params: &params,
            settings: settings(None),
            fixes: BugFixes::default(),
            extras: &NoExtras,
        };
        assert_eq!(components.stage_titles(&state), 0);
    }

    #[test]
    fn a_world_without_its_trophies_adds_none_to_the_record() {
        let world = World::from_package(&package()).expect("a valid world");
        let params = CareerParams::default();
        let state = career();
        let components = WorldComponents {
            world: &world,
            params: &params,
            settings: settings(None),
            fixes: BugFixes::default(),
            extras: &NoExtras,
        };
        assert_eq!(components.record_facts(&state), RecordFacts::default());
        let facts = RecordFacts {
            national_super_cup_won: false,
            uefa_super_cup_won: true,
            title_won: true,
            league_phases: true,
            conti_trophy_bit: Some(3),
        };
        assert!(!facts.super_cup_won(TieKind::National) && facts.super_cup_won(TieKind::Uefa));
        assert!(facts.title_won() && facts.league_phases());
        assert_eq!(facts.conti_trophy_bit(), Some(3));
    }

    #[test]
    fn the_titles_lines_are_a_club_career_s_only() {
        let world = World::from_package(&package()).expect("a valid world");
        let params = CareerParams::default();
        let mut state = career();
        let season = usize::from(state.scalars.current_season_showing);
        state.world.season_extras.add(season, b"CUP", 1);
        let mut components = WorldComponents {
            world: &world,
            params: &params,
            settings: settings(None),
            fixes: BugFixes::default(),
            extras: &NoExtras,
        };
        state.scalars.game_type = GameKind::Season.into();
        components.record_lines(&mut state).expect("written");
        assert_eq!(state.world.season_extras.count(season), 1);
        state.scalars.game_type = GameKind::Career.into();
        components.record_lines(&mut state).expect("written");
        assert_eq!(
            state.world.season_extras.count(season),
            0,
            "cleared, no titles"
        );
    }
}
