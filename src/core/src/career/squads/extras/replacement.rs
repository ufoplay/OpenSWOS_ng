//! The computer clubs' replacements from their squads (docs/PLAN.md M8 #6d2; upstream
//! src/cpu_repl.c, ported from the SWOS 96/97 Mod 4.1's tools/cpurefill.py, Copyright (c) 2026
//! Davide Lorigliola, MIT licence: "Permission is hereby granted, free of charge, to any person
//! obtaining a copy of this software and associated documentation files (the "Software"), to
//! deal in the Software without restriction, including without limitation the rights to use,
//! copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and
//! to permit persons to whom the Software is furnished to do so, subject to the following
//! conditions: The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT
//! WARRANTY OF ANY KIND.").
//!
//! A player the club buys from one of a computer club's 16 leaves a hole the game fills at once
//! with an invented trialist. With FROM SQUAD ([`Replacements`](crate::career::squads::Replacements)'
//! `from_squad`, the career's) one of the club's own players from place 17 on takes the hole
//! instead: the most valuable of the hole's role (a goalkeeper; a defender RB LB D; a
//! midfielder RW LW M; a forward), else the most valuable outfield player (a goalkeeper only for
//! a goalkeeper, never for an outfield place), the lowest place on a tie; nobody gone from the
//! club, on the career contest, already used, or whose name is in the club's 16. Nobody fits:
//! the trialist stays. A world whose team files hold 16 has nobody to take.
//!
//! Upstream's `CpuRepl_MenuInit`, `label` and `BuyPlayerCpuReplacements` (BUY PLAYER's button:
//! its switch is `from_squad`'s) are the menus'; `CpuRepl_SelfTest` its test's hook: not ported.

use super::{FACE_AT, FIRST_EXTRA, NAME_AT, PRICE_AT, TeamExtras, WorldSquads, name_of};
use crate::career::market::{self, List};
use crate::career::match_stats::Game;
use crate::career::params::CareerParams;
use crate::career::pool::write_team_player;
use crate::career::squads::{Name, same_name};
use crate::career::state::CareerState;
use crate::career::team_file::{TeamFileError, TeamFiles, TeamReader, player_of, player_record};
use crate::career::transfer::TransferError;
use crate::sim::{PLAYER_LEN, PLAYERS};

/// A club's players from place 17 on a replacement reads, at most (`EXTRAS_MAX`: more than the
/// squads of 30 keep, [`super::EXTRAS_MAX`]; those past them are never there).
const EXTRAS_READ: usize = 16;

/// A player record's position bits (`PF_POSITION_MASK`: 0 GK, 1 RB, 2 LB, 3 D, 4 RW, 5 LW,
/// 6 M, 7 F) and their shift.
const POSITION_MASK: u8 = 0xE0;

/// See [`POSITION_MASK`].
const POSITION_SHIFT: u8 = 5;

/// The last defender's position (D) and the last midfielder's (M).
const LAST_DEFENDER: u8 = 3;

/// See [`LAST_DEFENDER`].
const LAST_MIDFIELDER: u8 = 6;

/// A player record's goals (`goalStats[4]`).
const GOALS: std::ops::Range<usize> = 33..37;

/// A player record's cards and injuries (`cardsInjuries`).
const CARDS_AT: usize = 27;

/// A player's role group (cpurefill.py's: `positionAndFace >> 5` 0, 1-3, 4-6, 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// A goalkeeper.
    Keeper,
    /// A defender.
    Defender,
    /// A midfielder.
    Midfielder,
    /// A forward.
    Forward,
}

/// `player`'s role group (`role`).
fn role(player: &[u8; PLAYER_LEN]) -> Role {
    let position = (player[FACE_AT] & POSITION_MASK) >> POSITION_SHIFT;
    if position == 0 {
        Role::Keeper
    } else if position <= LAST_DEFENDER {
        Role::Defender
    } else if position <= LAST_MIDFIELDER {
        Role::Midfielder
    } else {
        Role::Forward
    }
}

impl<X: TeamExtras> WorldSquads<'_, X> {
    /// Team `team`'s player in place `slot` sold to the club, a trialist in his place
    /// (`CpuRepl_AfterSale`): with FROM SQUAD, in a career's game, the team's pick of its own
    /// players from place 17 on (read from its team file, as many as [`EXTRAS_READ`]) for the
    /// hole's role written in his place for the rest of the career, his goals, cards and
    /// injuries cleared ([`write_team_player`], the params' pool capacity); then marked used,
    /// off the career contest and listed as gone from the club's players past its 16. The team's
    /// players are read where upstream's `GetPlayer` reaches them, by `reader`.
    ///
    /// # Errors
    ///
    /// As the team's read, the career contest's and the career pool's; the state is left.
    pub(super) fn replace_sold<F: TeamFiles>(
        &mut self,
        state: &mut CareerState,
        (reader, params): (&TeamReader<'_, F>, &CareerParams),
        (team, slot): (u16, u16),
    ) -> Result<(), TransferError> {
        if !state.world.squads.replacements.from_squad
            || reader.game != Game::Career
            || usize::from(slot) >= PLAYERS
        {
            return Ok(());
        }
        let [number, ordinal] = team.to_be_bytes();
        let extras = {
            let mut extras = self.extras.extras(number, ordinal);
            extras.truncate(EXTRAS_READ);
            extras
        };
        if extras.is_empty() {
            return Ok(());
        }
        let mut next = state.clone();
        let hole = player_of(&mut next, reader, team, usize::from(slot))?;
        let want =
            role(player_record(&next, hole).ok_or(TeamFileError::Record(usize::from(slot), team))?);
        let used = next.world.squads.replacements.used_of(team);
        let best = self.pick(&mut next, reader, (&extras, want, used), (team, slot))?;
        if let Some(best) = best {
            let mut player = extras[best];
            player[GOALS].fill(0);
            player[CARDS_AT] = 0;
            if write_team_player(&mut next, params, (team, slot), &player)? {
                let at = u8::try_from(best).expect("at most 16");
                next.world.squads.replacements.mark_used(team, at);
                let index = FIRST_EXTRA + u16::from(at);
                let [place, _] = index.to_le_bytes();
                // (none: the pick skips a player on the contest; kept as upstream's)
                market::remove(&mut next, List::Contest, (team, place))?;
                self.left(&mut next.world.squads, team, index, &player[NAME_AT]);
            }
        }
        *state = next;
        Ok(())
    }

    /// Team `team`'s pick of `extras` (its players from place 17 on) for a hole of role `want`
    /// in place `slot` (`pick`): the same role's most valuable (by its price step), else any
    /// other's of the hole's kind (a goalkeeper only for a goalkeeper), the lowest place on a
    /// tie; none unnamed, `used`, gone from the club (its squads of 30's), on the career
    /// contest, or of a name in the club's 16 but the hole's. None when nobody fits.
    fn pick<F: TeamFiles>(
        &mut self,
        state: &mut CareerState,
        reader: &TeamReader<'_, F>,
        (extras, want, used): (&[[u8; PLAYER_LEN]], Role, u16),
        (team, slot): (u16, u16),
    ) -> Result<Option<usize>, TransferError> {
        let mut best: Option<(usize, bool)> = None;
        for (at, candidate) in extras.iter().enumerate() {
            // (a used one is gone from the club's squads of 30 as well; kept as upstream's)
            if candidate[NAME_AT.start] == 0 || (used >> at) & 1 != 0 {
                continue;
            }
            let index = FIRST_EXTRA + u16::try_from(at).expect("at most 16");
            let [place, _] = index.to_le_bytes();
            if self.player(state, team, index).is_none()
                || market::find(state, List::Contest, (team, place))?.is_some()
            {
                continue;
            }
            let role = role(candidate);
            if (want == Role::Keeper) != (role == Role::Keeper)
                || in_squad(state, reader, (team, slot), &name_of(candidate))?
            {
                continue;
            }
            let same = role == want;
            let better = best.is_none_or(|(best, best_same)| {
                (same && !best_same)
                    || (same == best_same && candidate[PRICE_AT] > extras[best][PRICE_AT])
            });
            if better {
                best = Some((at, same));
            }
        }
        Ok(best.map(|(at, _)| at))
    }
}

/// Whether `name` is one of team `team`'s 16 but the player in place `slot`, as upstream's
/// `GetPlayer` reaches them.
fn in_squad<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    (team, slot): (u16, u16),
    name: &Name,
) -> Result<bool, TeamFileError> {
    for record in (0..PLAYERS).filter(|&record| record != usize::from(slot)) {
        let found = player_of(state, reader, team, record)?;
        let player = player_record(state, found).ok_or(TeamFileError::Record(record, team))?;
        if same_name(&name_of(player), name) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::roster::tests::{career, numbering};
    use crate::career::squads::extras::ExtrasCache;
    use crate::career::squads::{Departed, DepartedPlayer, Replacements, UsedSquad};
    use crate::competition::team_pool::TeamPools;
    use crate::sim::RECORD_LEN;
    use openswos_career_params_json_resource::UnsignedKnob;

    /// The club selling, a selected team.
    const SELLER: u16 = 0x0A02;

    /// The offset of a team record's first player.
    const FIRST_PLAYER: usize = RECORD_LEN - PLAYER_LEN * PLAYERS;

    /// The career contest's bytes.
    const CONTEST_LEN: usize = 100;

    /// The seller's players from place 17 on and no team files.
    struct Files(Vec<[u8; PLAYER_LEN]>);

    impl TeamExtras for Files {
        fn extras(&self, number: u8, ordinal: u8) -> Vec<[u8; PLAYER_LEN]> {
            if u16::from_be_bytes([number, ordinal]) == SELLER {
                self.0.clone()
            } else {
                Vec::new()
            }
        }

        fn born(&self, _: u8, _: u8) -> Vec<u16> {
            Vec::new()
        }
    }

    impl TeamFiles for Files {
        fn records(&self, _: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            None
        }

        fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
    }

    /// A player record named `name`, of position `position`, price step `price`, with goals
    /// and cards.
    fn player(name: &str, position: u8, price: u8) -> [u8; PLAYER_LEN] {
        let mut record = [0; PLAYER_LEN];
        record[NAME_AT][..name.len()].copy_from_slice(name.as_bytes());
        record[FACE_AT] = position << POSITION_SHIFT;
        record[PRICE_AT] = price;
        record[GOALS].fill(2);
        record[CARDS_AT] = 3;
        record
    }

    /// The seller's players from place 17 on: a keeper, two defenders, a midfielder, a defender
    /// named as one of its 16 and one unnamed.
    fn extras() -> Files {
        Files(vec![
            player("K1", 0, 9),
            player("D1", 1, 3),
            player("D2", 3, 7),
            player("M1", 6, 20),
            player("S3", 2, 30),
            player("", 2, 40),
        ])
    }

    /// The career with FROM SQUAD, the seller selected: its 16 named `S0` to `S15`, a keeper
    /// first, a defender in place 5, a forward in place 9, the others midfielders.
    fn state() -> CareerState {
        let mut state = career();
        state.world.squads.replacements.from_squad = true;
        let mut seller = [0; RECORD_LEN];
        seller[..2].copy_from_slice(&SELLER.to_be_bytes());
        for slot in 0..PLAYERS {
            let position = match slot {
                0 => 0,
                5 => 2,
                9 => 7,
                _ => 5,
            };
            let start = FIRST_PLAYER + slot * PLAYER_LEN;
            seller[start..start + PLAYER_LEN].copy_from_slice(&player(
                &format!("S{slot}"),
                position,
                1,
            ));
        }
        state.teams.selected = vec![seller];
        state.scalars.num_selected_teams_inner = 1;
        state.scalars.home_market_players = vec![0; CONTEST_LEN];
        state
    }

    /// The seller's player in place `slot`.
    fn seller_at(state: &CareerState, slot: usize) -> [u8; PLAYER_LEN] {
        let start = FIRST_PLAYER + slot * PLAYER_LEN;
        state.teams.selected[0][start..start + PLAYER_LEN]
            .try_into()
            .expect("a record")
    }

    /// `state`'s sale of the seller's place `slot` replaced, in game `game`.
    fn replace(
        files: &Files,
        state: &mut CareerState,
        (slot, game): (u16, Game),
    ) -> Result<(), TransferError> {
        let numbering = numbering(false);
        let reader = TeamReader {
            files,
            numbering: &numbering,
            game,
            auto_advance: false,
        };
        let mut cache = ExtrasCache::default();
        WorldSquads::new(files, &mut cache).replace_sold(
            state,
            (&reader, &CareerParams::default()),
            (SELLER, slot),
        )
    }

    /// The name in a player's record.
    fn name_in(player: &[u8; PLAYER_LEN]) -> Name {
        name_of(player)
    }

    #[test]
    fn a_defender_sold_is_replaced_by_the_most_valuable_defender_not_in_the_16() {
        let files = extras();
        let mut state = state();
        replace(&files, &mut state, (5, Game::Career)).expect("replaced");
        let mut expected = player("D2", 3, 7);
        expected[GOALS].fill(0);
        expected[CARDS_AT] = 0;
        assert_eq!(seller_at(&state, 5), expected, "goals and cards cleared");
        let replacements = &state.world.squads.replacements;
        assert_eq!(
            replacements.used(),
            [UsedSquad {
                team: SELLER,
                mask: 1 << 2
            }]
        );
        let gone = state.world.squads.departed.left();
        assert_eq!(gone.len(), 1);
        assert_eq!((gone[0].team, gone[0].index), (SELLER, 18));
        assert_eq!(name_in(&seller_at(&state, 5)), gone[0].name);
        let pool = &state.markets.foreign_pool[0];
        assert_eq!(pool[..3], [0x0A, 0x02, 5], "the pool holds him");
        // In place 4 (a midfielder) the 16's S3 is no longer another's name.
        let mut state = self::state();
        let start = FIRST_PLAYER + 3 * PLAYER_LEN;
        state.teams.selected[0][start + FACE_AT] = 2 << POSITION_SHIFT;
        replace(&files, &mut state, (3, Game::Career)).expect("replaced");
        assert_eq!(name_in(&seller_at(&state, 3)), name_in(&player("S3", 0, 0)));
    }

    #[test]
    fn a_keeper_takes_a_keeper_s_place_an_outfield_place_the_most_valuable_outfielder() {
        let files = extras();
        let mut state = state();
        replace(&files, &mut state, (0, Game::Career)).expect("replaced");
        assert_eq!(name_in(&seller_at(&state, 0)), name_in(&player("K1", 0, 0)));
        // A forward's place: no forward, the most valuable outfielder (S3 in the 16).
        replace(&files, &mut state, (9, Game::Career)).expect("replaced");
        assert_eq!(name_in(&seller_at(&state, 9)), name_in(&player("M1", 0, 0)));
        // A keeper's place again: the keeper used, nobody.
        let before = seller_at(&state, 0);
        let files = Files(vec![player("K1", 0, 9), player("D1", 1, 3)]);
        state.world.squads.replacements = Replacements::new(
            true,
            vec![UsedSquad {
                team: SELLER,
                mask: 1,
            }],
        );
        replace(&files, &mut state, (0, Game::Career)).expect("none");
        assert_eq!(
            seller_at(&state, 0),
            before,
            "nobody fits: the trialist stays"
        );
    }

    #[test]
    fn the_gone_the_listed_and_the_used_are_skipped_the_lowest_place_first_on_a_tie() {
        let files = Files(vec![
            player("A", 1, 7),
            player("B", 1, 7),
            player("C", 1, 7),
            player("D", 1, 7),
        ]);
        let mut state = state();
        state.world.squads.departed = Departed::new(
            0,
            vec![DepartedPlayer {
                team: SELLER,
                index: 16,
                name: name_in(&player("A", 0, 0)),
            }],
        );
        state.world.squads.replacements = Replacements::new(
            true,
            vec![UsedSquad {
                team: SELLER,
                mask: 1 << 1,
            }],
        );
        state.scalars.home_market_players[..3].copy_from_slice(&[0x0A, 0x02, 18]);
        state.scalars.num_home_market_players = 1;
        replace(&files, &mut state, (5, Game::Career)).expect("replaced");
        assert_eq!(name_in(&seller_at(&state, 5)), name_in(&player("D", 0, 0)));
        assert_eq!(state.scalars.num_home_market_players, 1, "C's entry stays");
        // The only one on the contest: nobody.
        let files = Files(vec![player("A", 1, 7)]);
        let mut state = self::state();
        state.scalars.home_market_players[..3].copy_from_slice(&[0x0A, 0x02, 16]);
        state.scalars.num_home_market_players = 1;
        replace(&files, &mut state, (5, Game::Career)).expect("none");
        assert_eq!(state.world.squads.replacements.used(), []);
    }

    #[test]
    fn invented_a_season_s_game_a_place_past_16_or_a_full_pool_replace_nobody() {
        let files = extras();
        let fresh = state();
        let mut state = fresh.clone();
        state.world.squads.replacements.from_squad = false;
        let invented = state.clone();
        replace(&files, &mut state, (5, Game::Career)).expect("none");
        assert_eq!(state, invented);
        let mut state = fresh.clone();
        replace(&files, &mut state, (5, Game::Season)).expect("none");
        assert_eq!(state, fresh);
        let slot = u16::try_from(PLAYERS).expect("a word");
        replace(&files, &mut state, (slot, Game::Career)).expect("none");
        assert_eq!(state, fresh);
        let mut state = fresh.clone();
        state.scalars.num_foreign_market_players_2 =
            CareerParams::default().unsigned(UnsignedKnob::ForeignPoolCapacity);
        let full = state.clone();
        replace(&files, &mut state, (5, Game::Career)).expect("refused");
        assert_eq!(state, full, "nothing used nor gone");
    }

    #[test]
    fn a_national_team_s_career_finds_nobody() {
        let files = extras();
        let mut state = state();
        state.scalars.is_national_selector = 1;
        let before = state.clone();
        replace(&files, &mut state, (5, Game::Career)).expect("none");
        assert_eq!(state, before);
    }

    #[test]
    fn roles_are_cpurefill_s_groups() {
        let roles: Vec<Role> = (0..8)
            .map(|position| role(&player("X", position, 0)))
            .collect();
        assert_eq!(
            roles,
            [
                Role::Keeper,
                Role::Defender,
                Role::Defender,
                Role::Defender,
                Role::Midfielder,
                Role::Midfielder,
                Role::Midfielder,
                Role::Forward,
            ]
        );
    }
}
