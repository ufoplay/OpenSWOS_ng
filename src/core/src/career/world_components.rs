//! A world's components in a career's session (docs/PLAN.md M8 #6l): the hooks the career's
//! steps call ([`CareerComponents`] and the rest), each acting on the world's parts of the
//! career's state ([`WorldParts`](super::state::WorldParts)) as upstream's world components act
//! on their globals, and each only where the world's data has the component: a world without
//! one (World 1996-97 has none) is left as it is. What the components keep between calls and
//! never save is the session's ([`WorldSession`]); the settings a career begins with are the
//! player's ([`CareerSettings`]).

use openswos_common::TeamFileNumber;
use openswos_rng::Rng;
use openswos_world_rules_resource::FinanceSettings;

use super::init_career::CareerComponents;
use super::params::CareerParams;
use super::squads::extras::TeamExtras;
use super::squads::{BTeamError, ExtrasCache, Replacements, WorldSquads};
use super::state::CareerState;
use super::world_money::{FairPlay, PrizeState};
use crate::competition::world_playoff::TitlesRead;
use crate::world::World;

/// What a world's components keep between a session's calls, never saved: the squads of 30's
/// copies of the team files' players past their 16.
#[derive(Debug, Default)]
pub struct WorldSession {
    /// The squads of 30's kept copies (`SquadExtras_Changed` works them out again).
    pub extras: ExtrasCache,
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

/// A world's components in a career's session: the world, the career's params, the player's
/// settings, the world's team files' players past their 16, the session's kept state.
pub struct WorldComponents<'a, X> {
    /// The world.
    pub world: &'a World,
    /// The career's params.
    pub params: &'a CareerParams,
    /// The player's settings.
    pub settings: CareerSettings,
    /// The team files' players past their 16.
    pub extras: &'a X,
    /// The session's kept state.
    pub session: &'a mut WorldSession,
}

impl<X: TeamExtras> WorldComponents<'_, X> {
    /// The world's squads of 30 over the session's copies.
    fn squads(&mut self) -> WorldSquads<'_, X> {
        WorldSquads::new(self.extras, &mut self.session.extras)
    }
}

/// The career club's stage titles' reading in `world` (`WorldPlayoff_StageWins`' globals): its
/// team word (`_selTeamNumber`), its team file's country
/// (`World_FileCountry(_careerTeam.team.countryNumber)`), the world's seasons ended.
fn titles_read<'a>(state: &'a CareerState, world: &'a World) -> TitlesRead<'a> {
    let file = TeamFileNumber(state.club[0]);
    TitlesRead {
        world,
        club: state.scalars.sel_team_number,
        country: world.team_numbering().file_country(file).0,
        seasons: state.world.cups.seasons,
        titles: &state.world.stage_titles,
    }
}

impl<X: TeamExtras> CareerComponents for WorldComponents<'_, X> {
    /// Upstream's resets in its order (`InitCareer`): the pools, the cups' (the national ones,
    /// the level's, the Super Cups, the first season's, the summary), the UEFA coefficients and
    /// qualifying rounds' marks, the seasons' extra lines, the retired rows, the money (each
    /// switch as the settings say; a world without it keeps its own), the squads (the replacements as the settings say, nobody
    /// gone, nobody called up), the league stages and the promedio, the stage titles, the SEASON
    /// WINNERS page, the other confederations' cups, the keepers' generator, the state
    /// championships. A classic world's World Cup holder (`WorldNationals_CareerStart`) is
    /// Europe 1984-85's (M8 #7).
    fn career_started(&mut self, state: &mut CareerState) {
        let settings = self.settings;
        let parts = &mut state.world;
        parts.pools = Default::default();
        parts.cups = Default::default();
        parts.level_cup = Default::default();
        parts.super_cups = Default::default();
        parts.first_season_cup = Default::default();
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
        let mut squads = self.squads();
        squads.reset(&mut state.world.squads);
        squads.reset_call_ups(&mut state.world.squads);
        let parts = &mut state.world;
        parts.stage_banks = Default::default();
        parts.season_end.promedio = Default::default();
        parts.stage_titles = Default::default();
        parts.season_end.winners.reset();
        parts.conti.reset();
        parts.keepers = Default::default();
        parts.states = Default::default();
    }

    /// None here: a world's own first season's clubs are the caller's opening's
    /// ([`CareerOpening::first_season`](super::init_career::CareerOpening::first_season): its
    /// league phases' clubs' records as their team files hold them,
    /// `Career_LoadWorldEuropeTmd`), appended as the European cups' are.
    fn own_first_season(&mut self, _: &mut CareerState) -> bool {
        false
    }

    fn stage_titles(&self, state: &CareerState) -> i16 {
        let wins = state
            .world
            .play_off
            .stage_wins(&titles_read(state, self.world));
        i16::try_from(wins).unwrap_or(i16::MAX)
    }

    fn season_ended(&mut self, state: &mut CareerState, rng: &mut Rng) -> Result<(), BTeamError> {
        let (params, numbering) = (self.params, self.world.team_numbering());
        self.squads().return_all(state, (params, numbering), rng)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::roster::tests::career;
    use crate::career::season_extra::SeasonExtras;
    use crate::career::squads::{BTeamCall, BTeamCalls, Departed, DepartedPlayer, UsedSquad};
    use crate::career::world_money::Switch;
    use crate::fixture::package;
    use crate::sim::{KeeperDraws, PLAYER_LEN};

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
        let mut session = WorldSession::default();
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
                name: [0; crate::career::squads::NAME_LEN],
            }],
        );
        parts.squads.replacements = Replacements::new(false, vec![UsedSquad { team: 1, mask: 1 }]);
        parts.squads.b_team = BTeamCalls::new(vec![BTeamCall {
            kind: 1,
            index: 0,
            team: 1,
            name: [0; crate::career::squads::NAME_LEN],
        }]);
        parts.money.prizes.season = 4;
        let mut components = WorldComponents {
            world: &world,
            params: &params,
            settings: settings(Some(FinanceSettings {
                uefa_prizes: false,
                financial_fair_play: true,
            })),
            extras: &NoExtras,
            session: &mut session,
        };
        components.career_started(&mut state);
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
    fn a_world_without_the_money_keeps_its_own() {
        let world = World::from_package(&package()).expect("a valid world");
        let params = CareerParams::default();
        let mut session = WorldSession::default();
        let mut state = career();
        state.world.money.prizes.season = 4;
        let kept = state.world.money;
        WorldComponents {
            world: &world,
            params: &params,
            settings: settings(None),
            extras: &NoExtras,
            session: &mut session,
        }
        .career_started(&mut state);
        assert_eq!(state.world.money, kept);
    }

    #[test]
    fn no_stage_title_without_a_play_off() {
        let world = World::from_package(&package()).expect("a valid world");
        let params = CareerParams::default();
        let mut session = WorldSession::default();
        let mut state = career();
        let mut components = WorldComponents {
            world: &world,
            params: &params,
            settings: settings(None),
            extras: &NoExtras,
            session: &mut session,
        };
        assert_eq!(components.stage_titles(&state), 0);
        assert!(!components.own_first_season(&mut state));
        components
            .season_ended(&mut state, &mut Rng::default())
            .expect("nobody called up");
    }
}
