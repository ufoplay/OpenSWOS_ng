//! The match's end on its teams' files (upstream src/game_init.c
//! `InitializeInGameTeamsAndStartGame`'s end, `UpdatePlayerInjuries`,
//! `AccumulateMatchGoalsIntoTeamFile`, `ApplyPlayerStatusAfterSim`; src/career_status.c
//! `InitInGameTeams_PlayerControlled`): a training game's teams flagged played and their
//! players' injuries kept; another's statuses counted down (as a simulated match's, by the
//! competition's track of cards), then, in a competition, each team's goals counted into its
//! column, its players' injuries kept, its keeper's injury rolled where a world plays the SWOS
//! 96/97 Mod's rules (src/world_rules.c `WorldRules_GkAfterMatch`, M8 #6b), its players' cards
//! kept.
//!
//! A world's computer clubs field available players for the match (`WorldRules_CpuLineupsBegin`,
//! `WorldRules_CpuLineupsEnd`): the files are swapped before the match's teams are set up
//! ([`field_available`](crate::sim::field_available)) and put back after its end
//! ([`restore_order`](crate::sim::restore_order)). A long bench's places past the 16 are kept as
//! the 16 are (src/long_bench.c `LongBench_Record`, M8 #6d4b): the career club's in its records,
//! a world club's players past its 16 in its squad's ([`MatchTeam::squad`]: the caller's to keep
//! as the session's copy). The career club's players' records after it
//! (`UpdateCareerPlayerStatsAfterMatch`) are the career's (M7); the menus' music after it is the
//! view's.

use thiserror::Error;

use openswos_hil_resource::{DosPlayerGame, TeamGame};
use openswos_rng::Rng;
use openswos_team_resource::TeamControls;

use super::bench::place_player;
use super::portable::TeamSide;
use super::rules::{BenchPlaces, MatchRules};
use super::state::MatchState;
use crate::sim::{
    ComputerStatuses, GameType, KeeperDraws, KeeperRoll, MatchTeam, ModRules, Pair, SimError,
    SimRules, StatusRules, countdown, keeper_injury,
};

/// The places a team's record holds (`LB_GAME_PLACES`).
const PLACES: usize = 16;

/// A long bench's places past the 16 at most, each team's (`LB_EXTRA_PLACES`).
const LONG_BENCH_PLACES: u16 = 10;

/// A team's match's flag set when it played a training game (`andWith0xFE`'s bit 0).
const PLAYED_FLAG: u8 = 0x01;

/// A player's cards and injuries in `cardsInjuries` (bits 4-0), kept as his injuries are.
const CARDS_AND_INJURIES: u8 = 0x1F;

/// A league's or friendly's cards' bits, shifted down, and their shift in `cardsInjuries` (bits
/// 4-2, upstream's `0x1C`).
const LEAGUE_CARD_BITS: u8 = 0x07;

/// See [`LEAGUE_CARD_BITS`].
const LEAGUE_CARDS_SHIFT: u32 = 2;

/// See [`LEAGUE_CARD_BITS`]: the cards' bits in place.
const LEAGUE_CARDS: u8 = LEAGUE_CARD_BITS << LEAGUE_CARDS_SHIFT;

/// A league's lone yellow card (its bits), not kept when the cards are not drawn.
const LONE_YELLOW: u8 = 0x04;

/// Two yellow cards (their bits), which the cards not drawn become.
const TWO_YELLOWS: u8 = 0x08;

/// A cup's or career's cards in `cardsInjuries` (bits 1-0).
const CUP_CARDS: u8 = 0x03;

/// How the match ended and what its teams keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchEnd {
    /// The game canceled (`_gameCanceled`): nothing kept.
    pub canceled: bool,
    /// The column each team's players' goals are counted in (`paramD7`), none to keep nothing
    /// after the countdown (a friendly's -1).
    pub goals_column: Option<u16>,
    /// Whether the players' cards are kept as the match drew them
    /// (`ShouldApplyRandomPlayerStatusAfterSim`: not in a career with a national selector
    /// outside a major tournament).
    pub drawn_cards: bool,
    /// The statuses a computer club's records keep (a world's CPU RED CARDS, CPU INJURIES).
    pub computer: ComputerStatuses,
    /// The kind of game (the countdown's, the keepers' injuries').
    pub game: GameType,
    /// The SWOS 96/97 Mod's rules the world plays (its keepers' injuries).
    pub mod_rules: ModRules,
}

/// Why the match's end cannot be kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EndError {
    /// A player's record past his team's (upstream reads past them).
    #[error("player record {0} is past the team's")]
    PastRecords(i8),
    /// A goals' column past the team's records (upstream writes past them; a column past a
    /// record's five reaches the next record's bytes).
    #[error("goals' column {0} is past the team's records")]
    PastColumns(u16),
    /// The statuses cannot be counted down.
    #[error("the countdown: {0}")]
    Countdown(SimError),
    /// A team's places past a long bench's (upstream reads past them).
    #[error("{0} places are past a long bench's")]
    PastLongBench(u16),
    /// A long bench's places in a match without one.
    #[error("the match's {0} places are a long bench's, it has none")]
    NoLongBench(u16),
}

/// A team's places at the match's end (upstream's loops over `LongBench_Places()` by
/// `LongBench_Player`): its game record's 16, a long bench's past them.
#[derive(Debug, Clone, Copy)]
pub struct TeamPlaces<'a> {
    /// Its game record.
    pub game: &'a TeamGame,
    /// A long bench's places past the 16, none without one.
    pub long_bench: &'a [DosPlayerGame],
}

impl<'a> TeamPlaces<'a> {
    /// The game's 16 places of `game` alone.
    #[must_use]
    pub fn game(game: &'a TeamGame) -> Self {
        Self {
            game,
            long_bench: &[],
        }
    }

    /// Its places from the last to the first, as upstream's loops run.
    fn last_first(&self) -> impl Iterator<Item = &'a DosPlayerGame> {
        self.long_bench
            .iter()
            .rev()
            .chain(self.game.players[..PLACES].iter().rev())
    }
}

/// `side`'s long bench's places past the 16 up to `places`, none without one.
///
/// # Errors
///
/// [`EndError`] when the places are past a long bench's or the match has none.
pub fn long_bench_places(
    state: &MatchState,
    side: TeamSide,
    places: BenchPlaces,
) -> Result<Vec<DosPlayerGame>, EndError> {
    let first = u16::try_from(PLACES).expect("16 places");
    if places.0 <= first {
        return Ok(Vec::new());
    }
    if places.0 > first + LONG_BENCH_PLACES {
        return Err(EndError::PastLongBench(places.0));
    }
    if state.long_bench.is_none() {
        return Err(EndError::NoLongBench(places.0));
    }
    Ok((first..places.0)
        .map(|place| place_player(state, side, place).expect("a long bench's place"))
        .collect())
}

/// The two teams' places: their 16 and their long benches.
fn team_places<'a>(
    state: &'a MatchState,
    [top, bottom]: &'a [Vec<DosPlayerGame>; 2],
) -> [TeamPlaces<'a>; 2] {
    [
        TeamPlaces {
            game: &state.teams.top_team_in_game,
            long_bench: top,
        },
        TeamPlaces {
            game: &state.teams.bottom_team_in_game,
            long_bench: bottom,
        },
    ]
}

/// The match's end kept in its teams' files `[top, bottom]` (upstream
/// `InitializeInGameTeamsAndStartGame`'s end), from the in-game teams of `state`; the
/// countdown's draws from the match's second generator, the keepers' injuries' from `keepers`.
///
/// # Errors
///
/// [`EndError`] when a player's record is past his team's, a goals' column past it, or the
/// statuses cannot be counted down.
pub fn end_match(
    state: &mut MatchState,
    rules: &MatchRules,
    [top, bottom]: [&mut MatchTeam; 2],
    (end, keepers): (&MatchEnd, &mut KeeperDraws),
) -> Result<(), EndError> {
    if end.canceled {
        return Ok(());
    }
    let long_benches = [
        long_bench_places(state, TeamSide::Top, rules.bench_places)?,
        long_bench_places(state, TeamSide::Bottom, rules.bench_places)?,
    ];
    if rules.training {
        for file in [&mut *top, &mut *bottom] {
            file.set_match_flags(file.match_flags() | PLAYED_FLAG);
        }
        for (team, file) in team_places(state, &long_benches)
            .into_iter()
            .zip([&mut *top, &mut *bottom])
        {
            update_player_injuries(team, file, end.computer)?;
        }
        return Ok(());
    }
    count_down(state, rules, [&mut *top, &mut *bottom], end)?;
    let Some(column) = end.goals_column else {
        return Ok(());
    };
    let mut rng = Rng::default();
    rng.primary = state.generators.primary;
    rng.secondary = state.generators.secondary;
    let mut roll = KeeperRoll {
        rules: &end.mod_rules,
        game: end.game,
        draws: keepers,
        rng: &rng,
    };
    for (team, file) in team_places(state, &long_benches)
        .into_iter()
        .zip([top, bottom])
    {
        accumulate_goals(team, file, column)?;
        update_player_injuries(team, file, end.computer)?;
        keeper_after_match(team.game, file, rules, &mut roll)?;
        apply_player_status(team, file, (rules, end))?;
    }
    Ok(())
}

/// The teams' files' statuses counted down after the match (upstream
/// `InitInGameTeams_PlayerControlled`: a simulated match's countdown, the competition's track of
/// cards its mode), drawn from the match's second generator.
///
/// # Errors
///
/// [`EndError::Countdown`] when the statuses cannot be counted down.
pub fn count_down(
    state: &mut MatchState,
    rules: &MatchRules,
    files: [&mut MatchTeam; 2],
    end: &MatchEnd,
) -> Result<(), EndError> {
    let sim_rules = SimRules {
        status: StatusRules {
            mode: rules.cards_track.cast_signed(),
            training: rules.training,
            no_injuries_cards: rules.no_injuries_cards,
        },
        game: end.game,
        computer: end.computer,
    };
    let mut rng = Rng::default();
    rng.secondary = state.generators.secondary;
    rng.fixed = rules.fixed_random;
    countdown(&mut Pair::Two(files), &sim_rules, &mut rng).map_err(EndError::Countdown)?;
    state.generators.secondary = rng.secondary;
    Ok(())
}

/// The record of `player` in `file` (upstream `LongBench_Record`), none for no player (an index
/// below 0) or another club's past its 16 its squad does not hold
/// ([`MatchTeam::holds_extra`]: `SquadExtras_BenchRecord`).
///
/// # Errors
///
/// [`EndError::PastRecords`] when the index is past the career club's records.
fn record_slot(player: &DosPlayerGame, file: &MatchTeam) -> Result<Option<usize>, EndError> {
    let Ok(slot) = usize::try_from(player.player_index) else {
        return Ok(None);
    };
    if slot >= PLACES && !file.is_career() && !file.holds_extra(slot) {
        return Ok(None);
    }
    if slot >= file.records() {
        return Err(EndError::PastRecords(player.player_index));
    }
    Ok(Some(slot))
}

/// The team's own goals and its players' goals counted into `file`'s column `column` (upstream
/// `AccumulateMatchGoalsIntoTeamFile`), wrapping as its bytes do.
///
/// # Errors
///
/// [`EndError`] when a player's record or the column is past the team's.
pub fn accumulate_goals(
    team: TeamPlaces<'_>,
    file: &mut MatchTeam,
    column: u16,
) -> Result<(), EndError> {
    let own = file
        .own_goals()
        .wrapping_add(team.game.num_own_goals.to_le_bytes()[0]);
    file.set_own_goals(own);
    for player in team.last_first() {
        if player.goals_scored == 0 {
            continue;
        }
        let Some(slot) = record_slot(player, file)? else {
            continue;
        };
        let at = usize::from(column);
        if !file.has_goals(slot, at) {
            return Err(EndError::PastColumns(column));
        }
        let goals = file
            .goals(slot, at)
            .wrapping_add(player.goals_scored.cast_unsigned());
        file.set_goals(slot, at, goals);
    }
    Ok(())
}

/// Each injured player's injuries kept in `file` (upstream `UpdatePlayerInjuries`): a
/// computer club's only where a world keeps them; the substituted kept as they were.
///
/// # Errors
///
/// [`EndError::PastRecords`] when a player's record is past the team's.
pub fn update_player_injuries(
    team: TeamPlaces<'_>,
    file: &mut MatchTeam,
    computer: ComputerStatuses,
) -> Result<(), EndError> {
    if computer_kept(file, computer.injuries) {
        return Ok(());
    }
    for player in team.last_first() {
        if player.skip != 0 || player.is_injured == 0 {
            continue;
        }
        let Some(slot) = record_slot(player, file)? else {
            continue;
        };
        let status = (file.cards_injuries(slot) & CARDS_AND_INJURIES)
            | player.injuries_bitfield.cast_unsigned();
        file.set_cards_injuries(slot, status);
    }
    Ok(())
}

/// The injury of `file`'s keeper on the pitch at the final whistle (upstream
/// `WorldRules_GkAfterMatch`): the in-game team's first player (a substitution swaps the whole
/// player), none substituted or injured in the match, none of no record, none in a training
/// game; rolled by `roll` ([`keeper_injury`]: its generator seeded from the match's generators
/// as they are).
///
/// Upstream finds his record by `GetPlayer`, by the team's number (the menus' current team's
/// copy when it is the current one, a world's squads' past the 16): here in the match's file.
///
/// # Errors
///
/// [`EndError::PastRecords`] when his record is past the team's.
pub fn keeper_after_match(
    game: &TeamGame,
    file: &mut MatchTeam,
    rules: &MatchRules,
    roll: &mut KeeperRoll<'_>,
) -> Result<(), EndError> {
    let [keeper, ..] = &game.players;
    if rules.training || keeper.skip != 0 || keeper.is_injured != 0 {
        return Ok(());
    }
    let Some(slot) = record_slot(keeper, file)? else {
        return Ok(());
    };
    let computer = file.controls() == u8::from(TeamControls::Computer);
    let status = keeper_injury(file.cards_injuries(slot), computer, roll);
    file.set_cards_injuries(slot, status);
    Ok(())
}

/// Whether `file` is a computer club's whose statuses of a kind the world does not keep
/// (`open` false).
fn computer_kept(file: &MatchTeam, open: bool) -> bool {
    file.controls() == u8::from(TeamControls::Computer) && !open
}

/// Each booked player's cards kept in `file` (upstream `ApplyPlayerStatusAfterSim`): none in a
/// training game, a computer club's only where a world keeps them; the substituted kept as they
/// were. A league's or friendly's track keeps his yellow cards (not drawn: a lone one kept as it
/// was, more two); a cup's or career's one fewer, a lone one none.
///
/// # Errors
///
/// [`EndError::PastRecords`] when a player's record is past the team's.
pub fn apply_player_status(
    team: TeamPlaces<'_>,
    file: &mut MatchTeam,
    (rules, end): (&MatchRules, &MatchEnd),
) -> Result<(), EndError> {
    if rules.training || computer_kept(file, end.computer.cards) {
        return Ok(());
    }
    for player in team.last_first() {
        if player.skip != 0 || player.num_yellow_cards == 0 {
            continue;
        }
        let Some(slot) = record_slot(player, file)? else {
            continue;
        };
        let cards = player.num_yellow_cards.cast_unsigned();
        let status = file.cards_injuries(slot);
        let status = if rules.cards_track == 0 {
            let mut kept = (cards & LEAGUE_CARD_BITS) << LEAGUE_CARDS_SHIFT;
            if !end.drawn_cards {
                if kept == LONE_YELLOW {
                    continue;
                }
                kept = TWO_YELLOWS;
            }
            (status & !LEAGUE_CARDS) | kept
        } else {
            if cards == 1 {
                continue;
            }
            (status & !CUP_CARDS) | (cards.wrapping_sub(1) & CUP_CARDS)
        };
        file.set_cards_injuries(slot, status);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{CAREER_LINE_UP, CAREER_RECORD_LEN, CareerLineUp, RECORD_LEN};

    /// A selected team's file: its line-up in file order, the player-coach's.
    fn file() -> MatchTeam {
        let mut image = [0; RECORD_LEN];
        image[4] = u8::from(TeamControls::PlayerCoach);
        for number in 0..16u8 {
            image[60 + usize::from(number)] = number;
        }
        MatchTeam::selected(&image)
    }

    /// A competition's end: the goals into column 1, the cards as drawn.
    const END: MatchEnd = MatchEnd {
        canceled: false,
        goals_column: Some(1),
        drawn_cards: true,
        computer: ComputerStatuses {
            cards: false,
            injuries: false,
        },
        game: GameType::Competition,
        mod_rules: ModRules::NONE,
    };

    /// A state whose top team's first player (record 2) scored twice, was booked once and was
    /// injured (`0x40`), its second (record 3) substituted.
    fn played() -> MatchState {
        let mut state = MatchState::default();
        let team = &mut state.teams.top_team_in_game;
        team.num_own_goals = 1;
        for (place, player) in team.players.iter_mut().enumerate() {
            player.player_index = -1;
            player.skip = i8::from(place == 1);
        }
        let first = &mut team.players[0];
        (
            first.player_index,
            first.goals_scored,
            first.num_yellow_cards,
        ) = (2, 2, 1);
        (first.is_injured, first.injuries_bitfield) = (1, 0x40);
        let second = &mut team.players[1];
        (
            second.player_index,
            second.is_injured,
            second.injuries_bitfield,
        ) = (3, 1, 0x60);
        state
    }

    #[test]
    fn a_competition_s_end_counts_the_goals_keeps_the_injuries_and_cards() {
        let mut state = played();
        let (mut top, mut bottom) = (file(), file());
        end_match(
            &mut state,
            &MatchRules::default(),
            [&mut top, &mut bottom],
            (&END, &mut KeeperDraws::default()),
        )
        .expect("kept");
        assert_eq!(top.own_goals(), 1);
        assert_eq!(top.goals(2, 1), 2);
        assert_eq!(top.cards_injuries(2), 0x40 | 0x04, "injured, a yellow card");
        assert_eq!(top.cards_injuries(3), 0, "substituted: kept as he was");
        assert_eq!(bottom.image(), file().image());
    }

    #[test]
    fn a_friendly_s_end_counts_the_statuses_down_only() {
        let mut state = played();
        let (mut top, mut bottom) = (file(), file());
        top.set_cards_injuries(5, 0x10);
        let friendly = MatchEnd {
            goals_column: None,
            ..END
        };
        end_match(
            &mut state,
            &MatchRules::default(),
            [&mut top, &mut bottom],
            (&friendly, &mut KeeperDraws::default()),
        )
        .expect("kept");
        assert_eq!(top.goals(2, 1), 0);
        assert_eq!(
            top.cards_injuries(5),
            0x0C,
            "a serious injury healed to a moderate one"
        );
    }

    #[test]
    fn a_training_game_s_end_flags_the_teams_and_keeps_the_injuries() {
        let mut state = played();
        let (mut top, mut bottom) = (file(), file());
        let training = MatchRules {
            training: true,
            ..MatchRules::default()
        };
        let mut keepers = KeeperDraws::default();
        end_match(
            &mut state,
            &training,
            [&mut top, &mut bottom],
            (&END, &mut keepers),
        )
        .expect("kept");
        assert_eq!((top.match_flags(), bottom.match_flags()), (1, 1));
        assert_eq!(top.cards_injuries(2), 0x40, "the injury, no card");
        assert_eq!(top.goals(2, 1), 0);
        let mut canceled = file();
        let mut other = file();
        let end = MatchEnd {
            canceled: true,
            ..END
        };
        end_match(
            &mut played(),
            &training,
            [&mut canceled, &mut other],
            (&end, &mut keepers),
        )
        .expect("kept");
        assert_eq!(canceled.image(), file().image(), "nothing kept");
    }

    /// A keepers' generator whose next draw injures a keeper, out of the next match.
    const INJURING_ONE: u32 = 18;

    /// Out of the next match: status bucket 2.
    const OUT_ONE: u8 = 0x40;

    /// The bottom team's keeper's record.
    const KEEPER: usize = 4;

    /// A player's status of one yellow card (its bits 2-4).
    const ONE_YELLOW: u8 = 0x04;

    #[test]
    fn a_world_s_keeper_on_the_pitch_may_be_injured_after_a_competition_s_match() {
        let all = MatchEnd {
            mod_rules: ModRules {
                stoppage: true,
                cpu_cards: true,
                cpu_injuries: true,
                keeper_injuries: true,
            },
            ..END
        };
        let ended = |end: &MatchEnd, rules: &MatchRules, keepers: &mut KeeperDraws| {
            let mut state = played();
            let keeper = &mut state.teams.bottom_team_in_game.players[0];
            keeper.player_index = i8::try_from(KEEPER).expect("a record");
            let (mut top, mut bottom) = (file(), file());
            end_match(&mut state, rules, [&mut top, &mut bottom], (end, keepers)).expect("kept");
            (top, bottom)
        };
        let mut keepers = KeeperDraws { seed: INJURING_ONE };
        let (top, bottom) = ended(&all, &MatchRules::default(), &mut keepers);
        assert_eq!(
            bottom.cards_injuries(KEEPER),
            OUT_ONE,
            "the bottom team's keeper"
        );
        assert_eq!(
            top.cards_injuries(2),
            OUT_ONE | ONE_YELLOW,
            "injured in the match: no roll"
        );
        assert_ne!(keepers.seed, INJURING_ONE);
        for (end, rules) in [
            (&END, MatchRules::default()),
            (
                &MatchEnd {
                    goals_column: None,
                    ..all
                },
                MatchRules::default(),
            ),
            (
                &all,
                MatchRules {
                    training: true,
                    ..MatchRules::default()
                },
            ),
        ] {
            let mut keepers = KeeperDraws { seed: INJURING_ONE };
            let (_, bottom) = ended(end, &rules, &mut keepers);
            assert_eq!(bottom.cards_injuries(KEEPER), 0);
            assert_eq!(keepers.seed, INJURING_ONE, "no roll");
        }
        // Called on its own in a training game: no roll either.
        let mut game = played().teams.bottom_team_in_game;
        game.players[0].player_index = i8::try_from(KEEPER).expect("a record");
        let rng = Rng::default();
        let mut keepers = KeeperDraws { seed: INJURING_ONE };
        let mut roll = KeeperRoll {
            rules: &all.mod_rules,
            game: all.game,
            draws: &mut keepers,
            rng: &rng,
        };
        let mut bottom = file();
        let training = MatchRules {
            training: true,
            ..MatchRules::default()
        };
        keeper_after_match(&game, &mut bottom, &training, &mut roll).expect("kept");
        assert_eq!(bottom.cards_injuries(KEEPER), 0, "a training game");
        keeper_after_match(&game, &mut bottom, &MatchRules::default(), &mut roll).expect("kept");
        assert_eq!(bottom.cards_injuries(KEEPER), OUT_ONE);
    }

    #[test]
    fn the_cards_are_kept_by_the_track() {
        let state = played();
        let game = &state.teams.top_team_in_game;
        let mut league = file();
        let undrawn = MatchEnd {
            drawn_cards: false,
            ..END
        };
        apply_player_status(
            TeamPlaces::game(game),
            &mut league,
            (&MatchRules::default(), &undrawn),
        )
        .expect("kept");
        assert_eq!(
            league.cards_injuries(2),
            0,
            "a lone yellow, not drawn: kept as it was"
        );
        let mut booked = state.clone();
        booked.teams.top_team_in_game.players[0].num_yellow_cards = 2;
        let game = &booked.teams.top_team_in_game;
        apply_player_status(
            TeamPlaces::game(game),
            &mut league,
            (&MatchRules::default(), &undrawn),
        )
        .expect("kept");
        assert_eq!(league.cards_injuries(2), 0x08, "two");
        let cup = MatchRules {
            cards_track: 1,
            ..MatchRules::default()
        };
        let mut cup_file = file();
        apply_player_status(TeamPlaces::game(game), &mut cup_file, (&cup, &END)).expect("kept");
        assert_eq!(cup_file.cards_injuries(2), 1, "one fewer");
        let mut computer = file();
        computer.set_controls(u8::from(TeamControls::Computer));
        apply_player_status(TeamPlaces::game(game), &mut computer, (&cup, &END)).expect("kept");
        assert_eq!(computer.cards_injuries(2), 0, "a computer club's: not kept");
    }

    #[test]
    fn a_record_is_none_below_0_or_past_a_selected_team_s_16() {
        let team = file();
        let mut player = MatchState::default().teams.top_team_in_game.players[0].clone();
        player.player_index = -1;
        assert_eq!(record_slot(&player, &team), Ok(None));
        player.player_index = 16;
        assert_eq!(record_slot(&player, &team), Ok(None));
        player.player_index = 15;
        assert_eq!(record_slot(&player, &team), Ok(Some(15)));
        // The career club's past its 16, to its last.
        let line_up = CareerLineUp {
            order: [0; CAREER_LINE_UP],
            players: 32,
            form_modifiers: [0; CAREER_LINE_UP],
        };
        let club = MatchTeam::career(&[0; CAREER_RECORD_LEN], line_up);
        player.player_index = 31;
        assert_eq!(record_slot(&player, &club), Ok(Some(31)));
        player.player_index = 32;
        assert_eq!(record_slot(&player, &club), Err(EndError::PastRecords(32)));
    }

    #[test]
    fn a_long_bench_s_places_are_kept_in_the_club_s_squad_past_its_16() {
        let state = MatchState::at_start(crate::match_engine::state::Shape {
            long_bench: true,
            ..crate::match_engine::state::Shape::default()
        });
        let mut extra = state.teams.top_team_in_game.players[0].clone();
        (extra.player_index, extra.goals_scored) = (20, 3);
        (extra.is_injured, extra.injuries_bitfield) = (1, 0x40);
        let mut image = [0; CAREER_RECORD_LEN];
        image[..RECORD_LEN].copy_from_slice(file().image());
        // Player 20 named: a player of the squad's.
        image[76 + 20 * 38 + 3] = b'X';
        let mut squad = MatchTeam::squad(&image);
        let bench = [extra.clone()];
        let team = TeamPlaces {
            game: &state.teams.top_team_in_game,
            long_bench: &bench,
        };
        accumulate_goals(team, &mut squad, 1).expect("kept");
        update_player_injuries(team, &mut squad, END.computer).expect("kept");
        assert_eq!(squad.goals(20, 1), 3, "his goals in his record past the 16");
        assert_eq!(squad.cards_injuries(20), 0x40, "his injuries");
        // A selected team's: none past its 16.
        let mut selected = file();
        accumulate_goals(team, &mut selected, 1).expect("kept");
        assert_eq!(selected.image(), file().image(), "nothing kept");
    }

    #[test]
    fn a_long_bench_s_places_are_read_up_to_its_own() {
        let state = MatchState::at_start(crate::match_engine::state::Shape {
            long_bench: true,
            ..crate::match_engine::state::Shape::default()
        });
        let places = long_bench_places(&state, TeamSide::Top, BenchPlaces(20)).expect("read");
        assert_eq!(places.len(), 4);
        assert_eq!(
            long_bench_places(&state, TeamSide::Top, BenchPlaces(16)).map(|places| places.len()),
            Ok(0)
        );
        assert_eq!(
            long_bench_places(&state, TeamSide::Top, BenchPlaces(27)),
            Err(EndError::PastLongBench(27))
        );
        assert_eq!(
            long_bench_places(&MatchState::default(), TeamSide::Top, BenchPlaces(17)),
            Err(EndError::NoLongBench(17))
        );
    }

    #[test]
    fn a_goals_column_reaches_the_next_records_not_past_the_team_s() {
        let state = played();
        let mut team = file();
        // Column 5 of record 2: record 3's first byte, as upstream writes it.
        accumulate_goals(
            TeamPlaces::game(&state.teams.top_team_in_game),
            &mut team,
            5,
        )
        .expect("kept");
        assert_eq!(team.nationality(3), 2);
        assert_eq!(
            accumulate_goals(
                TeamPlaces::game(&state.teams.top_team_in_game),
                &mut team,
                600
            ),
            Err(EndError::PastColumns(600))
        );
    }
}
