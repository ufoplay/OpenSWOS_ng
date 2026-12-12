//! Who plays each side of a game (upstream src/game_init.c `SetupPlayers`, docs/PLAN.md M8 #3b):
//! the line-up's menu asked for each human's side (`ShowPlayMatchMenu`: its screen the view's,
//! its answers a driver's), each side's player or coach numbered, both players' sides, the
//! sides' tactics, the computer's injury substitutions allowed. A kit chosen before the last
//! match forgotten (`Uniform_Clear`) is the start's (`TeamsStart::kits_chosen`). The recorded
//! games' rig, a live online match, a mod's match and the arcade mode take other branches (the
//! platform's, out of scope).

use openswos_match_engine::rules::TeamPlayers;
use openswos_team_resource::TeamControls;

/// The players' bits a prompt offers: both, the first prompt's (`ShowPlayMatchMenu`'s `d0` 3).
const BOTH_PLAYERS: u16 = 3;

/// A side's coach flag when its human coaches (`seq` into the word's first byte: the low byte on
/// upstream's little-endian build).
const COACHES: u16 = 0x00FF;

/// No player picked for a side (`_team1SelectedPlayerIndex` 0xFFFF).
const NO_PLAYER: u16 = u16::MAX;

/// A side of the game as the line-up reads it (its `TeamFileEx`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Side {
    /// Its file's controls (`teamControls`).
    pub controls: u8,
    /// Its file's tactics (`tactics`, a signed byte).
    pub tactics: u8,
    /// Whether it is the career's club (`_careerTeam` itself).
    pub career_club: bool,
    /// Whether the career manages it (`aiInjurySubsIsManagedCareerTeam`: a career's game, the
    /// club itself or a copy of it by its number, `_selTeamNumber`).
    pub managed: bool,
}

/// What the line-up is asked for (`SetupPlayers`' parameters).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Call {
    /// The game's sides, its first's first.
    pub sides: [Side; 2],
    /// The bench's size the menu shows (`maxSubs`).
    pub bench: i16,
    /// The menu's excluded entries (`excludeFlags`).
    pub exclude: i16,
    /// The squad's changes allowed in the menu (`allowSquadChanges`).
    pub squad_changes: bool,
    /// The players' numbers left unassigned and the second prompt's side kept first (`mode`
    /// non-zero: a match only watched).
    pub watched: bool,
    /// Whether the career's players are set up for the match (`ShouldSetupPlayers`), asked only
    /// when the career's club plays a game not yet marked the career's.
    pub set_up_career: bool,
}

/// A prompt of the line-up's menu (`ShowPlayMatchMenu`'s parameters).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prompt {
    /// The players' bits still free (3 both).
    pub free: u16,
    /// The bench's size shown.
    pub bench: i16,
    /// The excluded entries.
    pub exclude: i16,
    /// The first prompt (its first side the game's first).
    pub first: bool,
    /// The squad's changes allowed.
    pub squad_changes: bool,
    /// The side asked about: 0 the game's first, 1 its second.
    pub side: usize,
}

/// The line-up's menu's answer (`ShowPlayMatchMenu`'s and the globals it sets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// The game left (`_exitGameFlag`).
    Left,
    /// The player who takes the side (the menu's answer), and whether the career's club is
    /// coached only (`_careerTeamCoachOnly`).
    Taken {
        /// The player's number.
        player: u16,
        /// The career's club coached only.
        coach_only: bool,
    },
}

/// What the line-up writes (upstream's globals), as it was before and as it leaves it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineUp {
    /// Who plays each side (`_topTeamPlayerNo`, `_topTeamCoachNo`, `_pl1Coach`; the bottom's).
    pub controls: [TeamPlayers; 2],
    /// Both sides humans' (`_twoPlayers`, set, never cleared).
    pub two_players: u16,
    /// Each side's tactics (`_pl1Tactics`, `_pl2Tactics`, the second prompt's side first when
    /// watched).
    pub tactics: [i16; 2],
    /// The computer's injury substitutions allowed, each side's (`_aiInjurySubsTeam1Allowed`).
    pub ai_injury_subs: [bool; 2],
    /// The career's club coached only (`_careerTeamCoachOnly`).
    pub coach_only: bool,
    /// The game the career's (`_isCareer`).
    pub is_career: bool,
    /// The game left (`_exitGameFlag`).
    pub exit: bool,
    /// The game canceled (`_gameCanceled`, set, never cleared).
    pub canceled: bool,
    /// Each side's picked player (`_team1SelectedPlayerIndex`).
    pub picked: [u16; 2],
}

/// Whether a side's file is the computer's.
fn computer(side: &Side) -> bool {
    side.controls == TeamControls::Computer
}

/// A side's coach flag (`_pl1Coach`).
fn coach_flag(side: &Side) -> u16 {
    if side.controls == TeamControls::Coach {
        COACHES
    } else {
        0
    }
}

/// The line-up of the game `call` (upstream `SetupPlayers`' own branch), each human's side asked
/// of `menu`, into `line_up`: the career club's remap noted when the career does not set up its
/// players; not the career's yet, nothing left, no player picked; both sides humans' noted; the
/// first prompt (unless only the second side is a human's: both the computer's still asked, a
/// match watched), its player numbering the first side (its coach's when it coaches, none when
/// watched); a career's club coached only takes the second side by the first answer; else the
/// second prompt (the first's players taken out); then the tactics and the computer's
/// substitutions. A game left is canceled, the career's when its club plays. Answers whether
/// the career club's remap table is made again, the career not setting up its players
/// (`InitPlayerRemapTableForTeam`: the caller's).
pub fn line_up(call: &Call, line_up: &mut LineUp, mut menu: impl FnMut(Prompt) -> Answer) -> bool {
    let [first, second] = &call.sides;
    line_up.ai_injury_subs = [false; 2];
    line_up.coach_only = false;
    let career_plays = first.career_club || second.career_club;
    let remap = !line_up.is_career && career_plays && !call.set_up_career;
    play(call, line_up, career_plays, &mut menu);
    remap
}

/// [`line_up`] past the career club's remap.
fn play(
    call: &Call,
    line_up: &mut LineUp,
    career_plays: bool,
    menu: &mut impl FnMut(Prompt) -> Answer,
) {
    let [first, second] = &call.sides;
    line_up.is_career = false;
    line_up.exit = false;
    line_up.picked = [NO_PLAYER; 2];
    if !computer(first) && !computer(second) {
        line_up.two_players = 1;
    }
    line_up.controls[0].player_coaches = coach_flag(first);
    line_up.controls[0].player = 0;
    line_up.controls[0].coach = 0;
    let mut answer = 0;
    if !(computer(first) && !computer(second)) {
        let prompt = Prompt {
            free: BOTH_PLAYERS,
            bench: call.bench,
            exclude: call.exclude,
            first: true,
            squad_changes: call.squad_changes,
            side: 0,
        };
        let Answer::Taken { player, coach_only } = menu(prompt) else {
            return cancel(line_up, career_plays);
        };
        answer = player;
        line_up.coach_only = coach_only;
        if coach_only {
            line_up.controls[0] = TeamPlayers::default();
        }
        if !computer(first) && !call.watched {
            number(&mut line_up.controls[0], first, answer);
        }
    }
    line_up.controls[1].player_coaches = coach_flag(second);
    line_up.controls[1].player = 0;
    line_up.controls[1].coach = 0;
    if !computer(second) {
        if !line_up.coach_only {
            let taken = line_up.controls[0].player | line_up.controls[0].coach;
            let prompt = Prompt {
                free: taken ^ BOTH_PLAYERS,
                bench: call.bench,
                exclude: call.exclude,
                first: false,
                squad_changes: call.squad_changes,
                side: 1,
            };
            let Answer::Taken { player, coach_only } = menu(prompt) else {
                return cancel(line_up, career_plays);
            };
            answer = player;
            line_up.coach_only = coach_only;
            if call.watched {
                return settle(line_up, [second, first]);
            }
        }
        number(&mut line_up.controls[1], second, answer);
    }
    settle(line_up, [first, second]);
}

/// A side's player or coach numbered `player` by its file's controls.
fn number(controls: &mut TeamPlayers, side: &Side, player: u16) {
    if side.controls == TeamControls::Coach {
        controls.coach = player;
    } else {
        controls.player = player;
    }
}

/// The tactics and the computer's substitutions of the sides `[first, second]` (the prompts'
/// order: the game's own, or the second prompt's side first when watched).
fn settle(line_up: &mut LineUp, [first, second]: [&Side; 2]) {
    line_up.tactics = [first, second].map(|side| i16::from(side.tactics.cast_signed()));
    let [top, bottom] = line_up.controls;
    line_up.ai_injury_subs = [(first, top), (second, bottom)].map(|(side, controls)| {
        computer(side) && !side.managed && controls.player == 0 && controls.coach == 0
    });
}

/// The game left at a prompt: canceled, the career's when its club plays.
fn cancel(line_up: &mut LineUp, career_plays: bool) {
    line_up.exit = true;
    line_up.canceled = true;
    line_up.is_career = career_plays;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A side of `controls`, its tactics `tactics`.
    fn side(controls: u8, tactics: u8) -> Side {
        Side {
            controls,
            tactics,
            career_club: false,
            managed: false,
        }
    }

    /// A call of `sides`.
    fn call(sides: [Side; 2]) -> Call {
        Call {
            sides,
            bench: 5,
            exclude: 1,
            squad_changes: true,
            watched: false,
            set_up_career: true,
        }
    }

    /// The prompts asked, each answered by `answers` in turn, and the remap's answer.
    fn run(call: &Call, state: &mut LineUp, answers: &[Answer]) -> (Vec<Prompt>, bool) {
        let mut asked = Vec::new();
        let remap = line_up(call, state, |prompt| {
            let answer = *answers.get(asked.len()).expect("an answer for each prompt");
            asked.push(prompt);
            answer
        });
        (asked, remap)
    }

    /// Player `player` takes the side.
    const fn taken(player: u16) -> Answer {
        Answer::Taken {
            player,
            coach_only: false,
        }
    }

    #[test]
    fn two_humans_are_asked_in_turn_each_numbered() {
        let call = call([
            side(TeamControls::PlayerCoach.into(), 3),
            side(TeamControls::Coach.into(), 0xFE),
        ]);
        let mut state = LineUp {
            ai_injury_subs: [true; 2],
            ..LineUp::default()
        };
        let (asked, _) = run(&call, &mut state, &[taken(1), taken(2)]);
        assert_eq!(asked.len(), 2);
        assert_eq!((asked[0].free, asked[0].first, asked[0].side), (3, true, 0));
        assert_eq!(
            (asked[1].free, asked[1].first, asked[1].side),
            (2, false, 1)
        );
        assert_eq!(state.two_players, 1);
        let [top, bottom] = state.controls;
        assert_eq!((top.player, top.coach, top.player_coaches), (1, 0, 0));
        assert_eq!(
            (bottom.player, bottom.coach, bottom.player_coaches),
            (0, 2, COACHES)
        );
        assert_eq!(state.tactics, [3, -2], "a signed byte");
        assert_eq!(state.ai_injury_subs, [false; 2]);
        assert_eq!(state.picked, [NO_PLAYER; 2]);
        assert!(!state.canceled && !state.exit && !state.is_career);
    }

    #[test]
    fn the_computer_s_first_side_skips_the_first_prompt_both_the_computer_s_still_ask() {
        let mut state = LineUp::default();
        let (asked, _) = run(
            &call([
                side(TeamControls::Computer.into(), 0),
                side(TeamControls::PlayerCoach.into(), 0),
            ]),
            &mut state,
            &[taken(2)],
        );
        assert_eq!((asked.len(), asked[0].side, asked[0].free), (1, 1, 3));
        assert_eq!(state.controls[1].player, 2);
        assert_eq!(state.ai_injury_subs, [true, false]);
        assert_eq!(state.two_players, 0, "left as it was");
        let mut state = LineUp::default();
        let (both, _) = run(
            &call([
                side(TeamControls::Computer.into(), 0),
                side(TeamControls::Computer.into(), 0),
            ]),
            &mut state,
            &[taken(1)],
        );
        assert_eq!(both.len(), 1, "a match watched");
        assert_eq!(state.controls, [TeamPlayers::default(); 2]);
        assert_eq!(state.ai_injury_subs, [true; 2]);
    }

    #[test]
    fn a_managed_club_is_never_the_computer_s_to_substitute() {
        let mut managed = side(TeamControls::Computer.into(), 0);
        managed.managed = true;
        let mut state = LineUp::default();
        run(
            &call([managed, side(TeamControls::Computer.into(), 0)]),
            &mut state,
            &[taken(1)],
        );
        assert_eq!(state.ai_injury_subs, [false, true]);
    }

    #[test]
    fn a_career_club_coached_only_takes_the_second_side_by_the_first_answer() {
        let mut state = LineUp::default();
        let first = Answer::Taken {
            player: 1,
            coach_only: true,
        };
        let (asked, _) = run(
            &call([
                side(TeamControls::PlayerCoach.into(), 0),
                side(TeamControls::PlayerCoach.into(), 0),
            ]),
            &mut state,
            &[first],
        );
        assert_eq!(asked.len(), 1);
        // Faithful to the original: the coached-only reset is overwritten by the numbering.
        assert_eq!(state.controls[0].player, 1);
        assert_eq!(state.controls[1].player, 1, "the first answer again");
        assert!(state.coach_only);
    }

    #[test]
    fn a_watched_match_numbers_nobody_and_keeps_the_second_side_first() {
        let mut watched = call([
            side(TeamControls::PlayerCoach.into(), 4),
            side(TeamControls::PlayerCoach.into(), 6),
        ]);
        watched.watched = true;
        let mut state = LineUp::default();
        run(&watched, &mut state, &[taken(1), taken(2)]);
        assert_eq!(state.controls[0].player, 0);
        assert_eq!(state.controls[1].player, 0);
        assert_eq!(state.tactics, [6, 4], "the second side's first");
    }

    #[test]
    fn a_game_left_is_canceled_the_career_s_when_its_club_plays() {
        let mut club = side(TeamControls::PlayerCoach.into(), 0);
        club.career_club = true;
        let mut state = LineUp {
            controls: [
                TeamPlayers::default(),
                TeamPlayers {
                    player: 2,
                    coach: 0,
                    player_coaches: 0,
                },
            ],
            tactics: [7, 7],
            ..LineUp::default()
        };
        let (_, remap) = run(
            &call([club, side(TeamControls::PlayerCoach.into(), 0)]),
            &mut state,
            &[Answer::Left],
        );
        assert!(state.exit && state.canceled && state.is_career);
        assert_eq!(state.controls[1].player, 2, "the second side not reached");
        assert_eq!(state.tactics, [7, 7], "no tactics set");
        assert!(!remap, "the career sets its players up");
        let mut state = LineUp::default();
        run(
            &call([
                side(TeamControls::PlayerCoach.into(), 0),
                side(TeamControls::PlayerCoach.into(), 0),
            ]),
            &mut state,
            &[taken(1), Answer::Left],
        );
        assert!(state.canceled && !state.is_career);
        assert_eq!(state.controls[1].player, 0, "cleared before its prompt");
    }

    #[test]
    fn the_career_club_s_remap_is_made_again_when_it_does_not_set_up_its_players() {
        let mut club = side(TeamControls::Computer.into(), 0);
        club.career_club = true;
        let mut skipped = call([club, side(TeamControls::Computer.into(), 0)]);
        skipped.set_up_career = false;
        let mut state = LineUp::default();
        assert!(run(&skipped, &mut state, &[taken(1)]).1);
        let mut state = LineUp {
            is_career: true,
            ..LineUp::default()
        };
        assert!(
            !run(&skipped, &mut state, &[taken(1)]).1,
            "already the career's"
        );
        assert!(!state.is_career, "no longer");
    }
}
