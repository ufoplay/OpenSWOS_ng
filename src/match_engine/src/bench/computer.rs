//! The computer's injury substitutions (upstream `aiCheckInjuredSubs`, `aiReplaceInjuredPlayer`,
//! `aiSubPositionCost`: benefactorr's Career+, the `ai_injury_subs` tweak): at a stoppage, a
//! computer team's injured player of the eleven taken off for the bench's player of the
//! nearest position and the best skills, a goalkeeper for the reserve goalkeeper only.

use super::super::form::apply_team_tactics;
use super::super::player_sprites::initialize_player_sprite_frame_indices;
use super::super::portable::{Pointer, TeamSide};
use super::super::sound::{DosEvent, dos_event};
use super::menu::SENT_OFF_CARDS;
use super::places::{player, set_player, swap_names};
use super::{Bench, BenchError};
use openswos_common::Position;
use openswos_hil_resource::DosPlayerGame;

/// The eleven's places.
const ELEVEN: u16 = 11;

/// The reserve goalkeeper's place (the bench's first).
const RESERVE_KEEPER: u16 = 11;

/// The costs of a position's change: a goalkeeper's, a side's, a line's, an attacker's from
/// the midfield, any other.
const KEEPER_COST: i32 = 1000;

/// See [`KEEPER_COST`].
const SIDE_COST: i32 = 10;

/// See [`KEEPER_COST`].
const LINE_COST: i32 = 15;

/// See [`KEEPER_COST`].
const ATTACK_COST: i32 = 30;

/// See [`KEEPER_COST`].
const OTHER_COST: i32 = 100;

/// A position's cost's weight against the skills.
const COST_WEIGHT: i32 = 100;

/// A score above any candidate's.
const NO_SCORE: i32 = 100_000;

/// No player marked (`-1`).
const NO_MARK: i16 = -1;

/// A position of no player (`-1`).
const NO_POSITION: i8 = -1;

/// The position of `player`, none once he is off.
fn placed(player: &DosPlayerGame) -> Option<Position> {
    u8::try_from(player.position)
        .ok()
        .and_then(|code| Position::try_from(code).ok())
}

/// The cost of a player of position `old` replaced by one of position `new` (upstream
/// `aiSubPositionCost`).
fn position_cost(old: Position, new: Position) -> i32 {
    let swapped = |a: Position, b: Position| (old == a && new == b) || (old == b && new == a);
    let midfield =
        |position: Position| (Position::RightWing..=Position::Midfielder).contains(&position);
    if old == new {
        0
    } else if old == Position::Goalkeeper || new == Position::Goalkeeper {
        KEEPER_COST
    } else if swapped(Position::RightBack, Position::LeftBack)
        || swapped(Position::RightWing, Position::LeftWing)
    {
        SIDE_COST
    } else if (old <= Position::CentreDefender && new <= Position::CentreDefender)
        || (midfield(old) && midfield(new))
    {
        LINE_COST
    } else if (old == Position::Striker && new >= Position::RightWing)
        || (new == Position::Striker && old >= Position::RightWing)
    {
        ATTACK_COST
    } else {
        OTHER_COST
    }
}

impl Bench<'_> {
    /// The computer's injured players substituted at a stoppage (upstream
    /// `aiCheckInjuredSubs`), the top team's then the bottom's: none in training or while a
    /// substitution is under way.
    pub(super) fn check_injured_subs(&mut self) -> Result<(), BenchError> {
        if !self.rules.ai_injury_subs.contains(&true) || self.rules.training {
            return Ok(());
        }
        for (team, allowed) in [TeamSide::Top, TeamSide::Bottom]
            .into_iter()
            .zip(self.rules.ai_injury_subs)
        {
            if allowed {
                self.replace_injured_player(team)?;
            }
        }
        Ok(())
    }

    /// A computer team's injured player replaced (upstream `aiReplaceInjuredPlayer`): of its
    /// eleven's injured, the candidate of the bench's best by the position's cost and his
    /// skills, while the team may substitute; the two places swapped as a human's substitution,
    /// the man coming on well, the team's form and faces rolled again.
    fn replace_injured_player(&mut self, team: TeamSide) -> Result<(), BenchError> {
        let team_info = self.state.teams.info(team);
        let made = match team {
            TeamSide::Top => self.state.bench.team1_num_subs,
            TeamSide::Bottom => self.state.bench.team2_num_subs,
        };
        if team_info.player_number != 0
            || team_info.player_coach_number != 0
            || made >= self.subs_allowed()
            || self.rules.max_subs == 0
        {
            return Ok(());
        }
        let Some((leaving, entering)) = self.best_replacement(team)? else {
            return Ok(());
        };
        let saved = (
            self.state.bench.bench_team,
            self.state.bench.bench_team_game,
        );
        self.state.bench.bench_team = Pointer::To(team);
        self.state.bench.bench_team_game = Pointer::To(team);
        swap_names(
            self.state,
            team,
            (entering.cast_signed(), leaving.cast_signed()),
        )?;
        let coming = player(self.state, team, entering)?;
        let mut going = player(self.state, team, leaving)?;
        going.position = NO_POSITION;
        let mut replacement = coming;
        replacement.is_injured = 0;
        set_player(self.state, team, entering, going)?;
        set_player(self.state, team, leaving, replacement)?;
        let record = self.state.teams.in_game_mut(team);
        let marked = record.marked_player;
        if marked == leaving.cast_signed() || marked == entering.cast_signed() {
            record.marked_player = NO_MARK;
        }
        let sprite = self.table_sprite(team, leaving)?;
        let sprite = &mut self.state.sprites[sprite];
        sprite.injury_level = 0;
        sprite.sent_away = 0;
        sprite.cards = 0;
        let (made, keepers) = match team {
            TeamSide::Top => (
                &mut self.state.bench.team1_num_subs,
                &mut self.state.bench.team1_goalkeeper_replaced,
            ),
            TeamSide::Bottom => (
                &mut self.state.bench.team2_num_subs,
                &mut self.state.bench.team2_goalkeeper_replaced,
            ),
        };
        *made = made.wrapping_add(1);
        if entering == RESERVE_KEEPER {
            *keepers = keepers.wrapping_add(1);
        }
        initialize_player_sprite_frame_indices(self.state, self.set_up.faces)
            .map_err(BenchError::Faces)?;
        apply_team_tactics(
            self.state,
            (self.rules, self.set_up.tactics),
            self.set_up.form,
            team,
        )
        .map_err(BenchError::Form)?;
        (
            self.state.bench.bench_team,
            self.state.bench.bench_team_game,
        ) = saved;
        dos_event(self.state, DosEvent::Substitution, false);
        Ok(())
    }

    /// The injured player of `team`'s eleven to take off and the bench's player to bring on:
    /// the lowest score of the position's cost against the skills, the first of equals; a
    /// goalkeeper for the reserve goalkeeper only, the bench's skipped, unplaced, injured and
    /// sent off passed over.
    fn best_replacement(&self, team: TeamSide) -> Result<Option<(u16, u16)>, BenchError> {
        let mut best = (NO_SCORE, None);
        for leaving in 0..ELEVEN {
            let hurt = player(self.state, team, leaving)?;
            let Some(old) = placed(&hurt) else {
                continue;
            };
            if hurt.is_injured == 0 || hurt.skip != 0 {
                continue;
            }
            for entering in ELEVEN..self.rules.bench_places.0 {
                let candidate = player(self.state, team, entering)?;
                let Some(new) = placed(&candidate) else {
                    continue;
                };
                if candidate.skip != 0
                    || candidate.is_injured != 0
                    || candidate.num_yellow_cards.cast_unsigned() >= SENT_OFF_CARDS
                {
                    continue;
                }
                if (leaving == 0) != (entering == RESERVE_KEEPER) {
                    continue;
                }
                let skills = [
                    candidate.passing,
                    candidate.shooting,
                    candidate.tackling,
                    candidate.ball_control,
                    candidate.speed,
                    candidate.goalie_skill,
                ]
                .map(i32::from)
                .iter()
                .sum::<i32>();
                let score = position_cost(old, new) * COST_WEIGHT - skills;
                if score < best.0 {
                    best = (score, Some((leaving, entering)));
                }
            }
        }
        Ok(best.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keeper_on_the_bench_comes_on_outfield_only_with_skills() {
        use super::super::tests::{Fixture, stopped};
        use crate::rules::MatchRules;
        use openswos_game_style::Amiga50Hz;
        for (skill, replaced) in [(0, false), (5, true)] {
            let mut state = stopped();
            let players = &mut state.teams.top_team_in_game.players;
            players[3].position = u8::from(Position::CentreDefender).cast_signed();
            players[3].is_injured = 1;
            for player in players.iter_mut().skip(usize::from(ELEVEN)) {
                player.skip = 1;
            }
            players[12].skip = 0;
            players[12].position = u8::from(Position::Goalkeeper).cast_signed();
            players[12].passing = skill;
            let rules = MatchRules {
                max_subs: 3,
                ..MatchRules::default()
            };
            let fixture = Fixture::new();
            let bench = Bench {
                state: &mut state,
                style: &Amiga50Hz,
                rules: &rules,
                set_up: fixture.set_up(),
            };
            assert_eq!(
                bench.best_replacement(TeamSide::Top).expect("looked"),
                replaced.then_some((3, 12)),
                "{skill}"
            );
        }
    }

    #[test]
    fn a_position_s_change_costs_by_how_far_it_moves() {
        assert_eq!(
            position_cost(Position::CentreDefender, Position::CentreDefender),
            0
        );
        assert_eq!(
            position_cost(Position::Goalkeeper, Position::CentreDefender),
            KEEPER_COST
        );
        assert_eq!(
            position_cost(Position::CentreDefender, Position::Goalkeeper),
            KEEPER_COST
        );
        assert_eq!(
            position_cost(Position::LeftBack, Position::RightBack),
            SIDE_COST
        );
        assert_eq!(
            position_cost(Position::RightWing, Position::LeftWing),
            SIDE_COST
        );
        assert_eq!(
            position_cost(Position::RightBack, Position::CentreDefender),
            LINE_COST
        );
        assert_eq!(
            position_cost(Position::Midfielder, Position::LeftWing),
            LINE_COST
        );
        assert_eq!(
            position_cost(Position::Striker, Position::RightWing),
            ATTACK_COST
        );
        assert_eq!(
            position_cost(Position::Midfielder, Position::Striker),
            ATTACK_COST
        );
        assert_eq!(
            position_cost(Position::CentreDefender, Position::Striker),
            OTHER_COST
        );
        assert_eq!(
            position_cost(Position::CentreDefender, Position::Midfielder),
            OTHER_COST
        );
    }
}
