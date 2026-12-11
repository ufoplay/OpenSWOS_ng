//! A world's squads of 30 in the career (docs/PLAN.md M8 #6d1; upstream src/squad_extras.c,
//! ported from the SWOS 96/97 Mod's tools/xtra.py, xbrowse.py and xleft.py, Copyright (c) 2026
//! Davide Lorigliola, MIT licence: "Permission is hereby granted, free of charge, to any person
//! obtaining a copy of this software and associated documentation files (the "Software"), to
//! deal in the Software without restriction, including without limitation the rights to use,
//! copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and
//! to permit persons to whom the Software is furnished to do so, subject to the following
//! conditions: The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT
//! WARRANTY OF ANY KIND.").
//!
//! A world's team files carry each club's players 17..30 ([`TeamExtras`]). With them the club
//! taken on starts with its own in its places 17.. instead of the game's invented reserves
//! (paid as reserves while they are its); the national market offers other clubs' players 17..
//! as well, and one bought joins with no replacement for his club; a player 17.. who leaves his
//! club is listed ([`Departed`](super::Departed)) and never offered or brought back again. A
//! world without them (its team files hold 16) plays as the game did: every club has none.
//!
//! A few clubs' players 17.. are read once and kept, round robin ([`ExtrasCache`]: upstream's
//! `s_cache`, the session's and not saved): a purchase's trialist mark and a long bench's
//! write-backs land in the kept copy only, lost when it is read again, as upstream's.
//!
//! Upstream's `SquadExtras_Checksum` is the online team check's, `SquadExtras_SelfTest` and
//! `SquadExtras_TestRequests` its tests' hooks: not ported.

use openswos_rng::Rng;

use super::{Name, SquadsState, copy_name, name_field, same_name};
use crate::career::params::CareerParams;
use crate::career::roster::{ExtraPlayer, WorldSquad};
use crate::career::state::{CareerState, HeldTeam};
use crate::career::team_file::{PlayerRef, TeamFiles, TeamReader, player_record};
use crate::career::transfer::TransferError;
use crate::career::wages::WageFacts;
use crate::sim::{CAREER_LINE_UP, PLAYER_LEN, PLAYERS};

mod b_team;
mod replacement;

pub use b_team::{BTeamError, BTeamWorld, CallUpKind, CallUpRefused, ReturnContext};

/// A club's players past its 16 a world's team file holds, at most (`SQX_MAX`: 16 and 14, the
/// game's squad of 30).
pub const EXTRAS_MAX: usize = 14;

/// The clubs' players past their 16 the session keeps (`NCACHE`: xtra.py's xcache).
const CACHE_BLOCKS: usize = 8;

/// The index of a club's first player past its 16 (the 17th).
const FIRST_EXTRA: u16 = 16;

/// The squad the club's players past its 16 join up to (`16 + SQX_MAX`).
const SQUAD_MOST: u16 = 30;

/// The offset of a team record's first player (`sizeof(TeamFile)`, `PF_OFF`).
const FIRST_PLAYER: usize = 76;

/// A player record's name (`playerName[23]`).
const NAME_AT: std::ops::Range<usize> = 3..26;

/// A player record's price step (`price`).
const PRICE_AT: usize = 32;

/// A player record's position and face (`positionAndFace`).
const FACE_AT: usize = 26;

/// A player record's form (`form`).
const FORM_AT: usize = 37;

/// A trialist's form byte (`PLAYER_FORM_TRIALIST`), a reserve's (`PLAYER_FORM_RESERVE`): their
/// wage's share is decided before a club's own player past its 16 is looked for.
const SHARED_FORMS: [u8; 2] = [0x9B, 0x9A];

/// The bits of the second generator's draw the market's pick takes (`Rand2() & 0xFF`).
const DRAW_BITS: u16 = 0xFF;

/// A call-up's kind for the next match only (`BTeam_CalledKind` 1): no wage.
const MATCH_CALL_UP: u8 = 1;

/// A world's clubs' players from place 17 on, as its team files hold them.
pub trait TeamExtras {
    /// Team file `number`'s team of ordinal `ordinal`'s players from place 17 on, their records,
    /// in order (`DataJson_LoadTeamExtras`): none for a team of none, or none of the number.
    fn extras(&self, number: u8, ordinal: u8) -> Vec<[u8; PLAYER_LEN]>;

    /// Team file `number`'s team of ordinal `ordinal`'s players' years of birth
    /// (`DataJson_LoadTeamBorn`): its 16's, then its players' from place 17 on, at most 30; 0
    /// for a year the game does not take. None for a team of none, or none of the number.
    fn born(&self, number: u8, ordinal: u8) -> Vec<u16>;
}

/// A club's players past its 16, as the session keeps them (upstream `Block`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Block {
    /// The club (`file << 8 | ordinal`).
    team: u16,
    /// The departures' generation `gone` was worked out for.
    generation: u32,
    /// Bit `i`: its player `i` is no longer there.
    gone: u16,
    /// Its players (the gone ones counted: the places stay), at most [`EXTRAS_MAX`].
    players: Vec<[u8; PLAYER_LEN]>,
}

impl Block {
    /// Whether its player `at` is gone.
    fn is_gone(&self, at: usize) -> bool {
        (self.gone >> at) & 1 != 0
    }

    /// Where the departed list's `name`, of place `index`, is: by place and name, else by name
    /// (a newer package may have moved him), none if nowhere (upstream `left_index`).
    fn left_index(&self, index: u8, name: &Name) -> Option<usize> {
        let at = usize::from(index).checked_sub(usize::from(FIRST_EXTRA));
        if let Some(at) = at
            && self
                .players
                .get(at)
                .is_some_and(|player| same_name(&name_of(player), name))
        {
            return Some(at);
        }
        self.players
            .iter()
            .position(|player| same_name(&name_of(player), name))
    }

    /// Its players gone worked out (`work_out_gone`), for the departures' generation
    /// `generation`: the departed list's of the club, the ones of no name, the B team's
    /// call-ups of it, the computer clubs' replacements of it.
    fn work_out_gone(&mut self, squads: &SquadsState, generation: u32) {
        let mut gone = 0_u16;
        for entry in squads.departed.left() {
            if entry.team == self.team
                && let Some(at) = self.left_index(entry.index, &entry.name)
            {
                gone |= 1 << at;
            }
        }
        for (at, player) in (0_u16..).zip(&self.players) {
            if player[NAME_AT.start] == 0 || squads.b_team.holds(self.team, FIRST_EXTRA + at) {
                gone |= 1 << at;
            }
        }
        for used in squads.replacements.used() {
            if used.team == self.team {
                gone |= used.mask;
            }
        }
        self.gone = gone;
        self.generation = generation;
    }
}

/// The name of the player record `player`.
fn name_of(player: &[u8; PLAYER_LEN]) -> Name {
    player[NAME_AT].try_into().expect("a name's bytes")
}

/// The clubs' players past their 16 a session keeps, and its departures' generation (upstream
/// `s_cache`, `s_rr`, `s_gen`, `s_added`): a world's, not saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtrasCache {
    /// The clubs' kept players, none in a block not yet read.
    blocks: [Option<Block>; CACHE_BLOCKS],
    /// The block the next club read takes.
    next: usize,
    /// The departures' generation, bumped by every departure or load, never 0.
    generation: u32,
    /// The club just loaded got its players past its 16 (xtra.py's xadded).
    added: bool,
    /// What `GetPlayer` reads of a player who is not there (`s_blank`).
    blank: [u8; PLAYER_LEN],
}

impl Default for ExtrasCache {
    fn default() -> Self {
        Self {
            blocks: Default::default(),
            next: 0,
            generation: 1,
            added: false,
            blank: [0; PLAYER_LEN],
        }
    }
}

impl ExtrasCache {
    /// The departures changed, or their list was loaded (`SquadExtras_Changed`): what the
    /// market sees is worked out again.
    pub fn changed(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.generation = 1;
        }
    }

    /// Whether the club just loaded got its players past its 16, once (`SquadExtras_TakeAdded`:
    /// the season's start's new club's reserves).
    pub fn take_added(&mut self) -> bool {
        std::mem::take(&mut self.added)
    }
}

/// The squads of 30 of a world's career: its team files' players past the 16, the session's
/// kept copies.
#[derive(Debug)]
pub struct WorldSquads<'a, X> {
    /// The world's team files' players past the 16.
    extras: &'a X,
    /// The session's kept copies.
    cache: &'a mut ExtrasCache,
}

impl<'a, X: TeamExtras> WorldSquads<'a, X> {
    /// The squads of 30 of `extras`, kept in `cache`.
    pub fn new(extras: &'a X, cache: &'a mut ExtrasCache) -> Self {
        Self { extras, cache }
    }

    /// Team `team`'s kept players past its 16 (`block`): read from its team file into the next
    /// block when none holds them; their gone worked out again when the departures changed.
    fn block(&mut self, squads: &SquadsState, team: u16) -> &mut Block {
        let cache = &mut *self.cache;
        let kept = cache
            .blocks
            .iter()
            .position(|block| block.as_ref().is_some_and(|block| block.team == team));
        let at = kept.unwrap_or_else(|| {
            let at = cache.next;
            cache.next = (cache.next + 1) % CACHE_BLOCKS;
            let [number, ordinal] = team.to_be_bytes();
            let mut players = self.extras.extras(number, ordinal);
            players.truncate(EXTRAS_MAX);
            cache.blocks[at] = Some(Block {
                team,
                generation: 0,
                gone: 0,
                players,
            });
            at
        });
        let generation = cache.generation;
        let block = cache.blocks[at].as_mut().expect("a block kept or read");
        if kept.is_none() || block.generation != generation {
            block.work_out_gone(squads, generation);
        }
        block
    }

    /// Team `team`'s players past its 16 (`SquadExtras_Count`, the gone ones counted): none
    /// for the career club, or outside a club's career.
    pub fn count(&mut self, state: &CareerState, team: u16) -> usize {
        if !on(state) || team == state.scalars.sel_team_number {
            return 0;
        }
        self.block(&state.world.squads, team).players.len()
    }

    /// Team `team`'s player `index` (16..) past its 16 (`SquadExtras_Player`): none when he is
    /// gone or it has none of the index, for the career club, or outside a club's career.
    pub fn player(
        &mut self,
        state: &CareerState,
        team: u16,
        index: u16,
    ) -> Option<&mut [u8; PLAYER_LEN]> {
        if !on(state)
            || !(FIRST_EXTRA..SQUAD_MOST).contains(&index)
            || team == state.scalars.sel_team_number
        {
            return None;
        }
        let at = usize::from(index - FIRST_EXTRA);
        let block = self.block(&state.world.squads, team);
        if block.is_gone(at) {
            return None;
        }
        block.players.get_mut(at)
    }

    /// `GetPlayer`'s view of team `team`'s player `index` past its 16
    /// (`SquadExtras_GetPlayer`): [`Self::player`], else an empty record; none below 16 or
    /// outside a club's career.
    pub fn get_player(
        &mut self,
        state: &CareerState,
        team: u16,
        index: u16,
    ) -> Option<&mut [u8; PLAYER_LEN]> {
        if !on(state) || index < FIRST_EXTRA {
            return None;
        }
        if self.player(state, team, index).is_none() {
            self.cache.blank = [0; PLAYER_LEN];
            return Some(&mut self.cache.blank);
        }
        self.player(state, team, index)
    }

    /// The index (16..) of team `team`'s `n`-th player past its 16 still there
    /// (`SquadExtras_Nth`: a club's second page); none past them, for the career club, or
    /// outside a club's career.
    pub fn nth(&mut self, state: &CareerState, team: u16, n: i32) -> Option<u16> {
        if !on(state) || team == state.scalars.sel_team_number {
            return None;
        }
        let block = self.block(&state.world.squads, team);
        (0_u16..)
            .zip(&block.players)
            .map(|(at, _)| at)
            .filter(|&at| !block.is_gone(usize::from(at)))
            .zip(0_i32..)
            .find(|&(_, counted)| counted == n)
            .map(|(at, _)| FIRST_EXTRA + at)
    }

    /// The `n`-th of team `team`'s players past its 16 a long bench brings to a match
    /// (`SquadExtras_BenchPlayer`), his index (16..) and his record: the ones of no name left
    /// out, in a club's career (`career`) the gone ones too; none past them. `squads` is the
    /// career's still held, if any (upstream's are the session's).
    pub fn bench_player(
        &mut self,
        squads: &SquadsState,
        career: bool,
        (team, n): (u16, i32),
    ) -> Option<(u16, &mut [u8; PLAYER_LEN])> {
        if n < 0 {
            return None;
        }
        let block = self.block(squads, team);
        let gone = block.gone;
        (0_u16..)
            .zip(&mut block.players)
            .filter(|(at, player)| player[NAME_AT.start] != 0 && !(career && (gone >> at) & 1 != 0))
            .zip(0_i32..)
            .find(|&(_, counted)| counted == n)
            .map(|((at, player), _)| (FIRST_EXTRA + at, player))
    }

    /// Team `team`'s player `index` (16..) past its 16 as a long bench's write-backs reach him
    /// (`SquadExtras_BenchRecord`): none of no name or past its players. `squads` as
    /// [`Self::bench_player`]'s.
    pub fn bench_record(
        &mut self,
        squads: &SquadsState,
        team: u16,
        index: u16,
    ) -> Option<&mut [u8; PLAYER_LEN]> {
        if !(FIRST_EXTRA..SQUAD_MOST).contains(&index) {
            return None;
        }
        let at = usize::from(index - FIRST_EXTRA);
        self.block(squads, team)
            .players
            .get_mut(at)
            .filter(|player| player[NAME_AT.start] != 0)
    }

    /// Team `team`'s player `index` (16..), named `name` (its field's bytes), gone from it
    /// (`SquadExtras_Left`): listed unless he is already, and the departures changed; none
    /// listed below 16 or past the squad's 30.
    pub fn left(&mut self, squads: &mut SquadsState, team: u16, index: u16, name: &[u8]) {
        if !(FIRST_EXTRA..SQUAD_MOST).contains(&index) {
            return;
        }
        let name = name_field(name);
        let [index, _] = index.to_le_bytes();
        if squads.departed.holds(team, index, &name) {
            return;
        }
        squads.departed.add(super::DepartedPlayer {
            team,
            index,
            name: copy_name(&name),
        });
        self.cache.changed();
    }

    /// The departures changed, or their list was loaded (`SquadExtras_Changed`).
    pub fn changed(&mut self) {
        self.cache.changed();
    }

    /// A new career, or a save without the list (`SquadExtras_Reset`): nobody gone.
    pub fn reset(&mut self, squads: &mut SquadsState) {
        squads.departed.clear();
        self.cache.changed();
    }

    /// Whether the club's player `player` is one of its own past its 16 (`SquadExtras_IsOwnExtra`,
    /// by name): paid as a reserve.
    pub fn is_own_extra(&mut self, state: &CareerState, player: &[u8; PLAYER_LEN]) -> bool {
        if !on(state) || player[NAME_AT.start] == 0 {
            return false;
        }
        self.own_index(state, &name_of(player)).is_some()
    }

    /// Where the club's own players past its 16 have `name` (`own_index`), its index (16..).
    fn own_index(&mut self, state: &CareerState, name: &Name) -> Option<u16> {
        let club = state.scalars.sel_team_number;
        let block = self.block(&state.world.squads, club);
        (0_u16..)
            .zip(&block.players)
            .find(|(_, player)| same_name(&name_of(player), name))
            .map(|(at, _)| FIRST_EXTRA + at)
    }

    /// The club's player named `name` listed as gone from its own past its 16 when he is one.
    fn own_left(&mut self, state: &mut CareerState, name: &Name) {
        if let Some(at) = self.own_index(state, name) {
            let club = state.scalars.sel_team_number;
            self.left(&mut state.world.squads, club, at, name);
        }
    }
}

/// Whether the squads of 30 play (`SquadExtras_On`): a club's career, not a national team's.
/// (Upstream's other conditions are the world's data: a world whose team files hold 16 has no
/// players past them.)
fn on(state: &CareerState) -> bool {
    state.scalars.is_national_selector == 0
}

/// The club's player of record `slot` where upstream's `GetPlayer(_selTeamNumber, …)` reaches
/// him; none past the club's 32.
fn club_record(state: &CareerState, slot: usize) -> Option<&[u8; PLAYER_LEN]> {
    let team = if state.club_players_in_current() {
        HeldTeam::Current
    } else {
        HeldTeam::Club
    };
    player_record(state, PlayerRef { team, record: slot })
}

impl<X: TeamExtras> WorldSquad for WorldSquads<'_, X> {
    /// `SquadExtras_OwnLeaving`: one of the club's own players past its 16, by his name, listed
    /// as gone.
    fn own_leaving(&mut self, state: &mut CareerState, slot: usize) {
        if !on(state) || slot >= CAREER_LINE_UP {
            return;
        }
        let Some(player) = club_record(state, slot) else {
            return;
        };
        let name = name_of(player);
        if name[0] != 0 {
            self.own_left(state, &name);
        }
    }

    /// One of the club's own players past its 16 (unless a trialist or a reserve, whose share
    /// is decided first: `Career_UpdatePlayerWeeklyWageCache`); called up for one match.
    fn wage_facts(&mut self, state: &CareerState, slot: usize) -> WageFacts {
        let Some(player) = club_record(state, slot) else {
            return WageFacts::default();
        };
        let player = *player;
        let own_extra =
            !SHARED_FORMS.contains(&player[FORM_AT]) && self.is_own_extra(state, &player);
        WageFacts {
            own_extra,
            match_call_up: state.world.squads.b_team.called_kind(&name_of(&player))
                == MATCH_CALL_UP,
        }
    }

    /// `SquadExtras_MarketPick`: for another club with players past its 16, one more draw of
    /// the second generator, its 16 and those equally likely; the game's own `pick` for its 16
    /// or a gone one.
    fn market_pick(&mut self, state: &CareerState, team: u16, pick: u16, rng: &mut Rng) -> u16 {
        if !on(state) || team == state.scalars.sel_team_number {
            return pick;
        }
        let block = self.block(&state.world.squads, team);
        let players = u16::try_from(block.players.len()).expect("at most 14");
        if players == 0 {
            return pick;
        }
        let drawn = (rng.rand2() & DRAW_BITS) % (FIRST_EXTRA + players);
        match drawn.checked_sub(FIRST_EXTRA) {
            Some(at) if !block.is_gone(usize::from(at)) => drawn,
            Some(_) | None => pick,
        }
    }

    fn extra_player(&mut self, state: &CareerState, team: u16, pick: u16) -> Option<ExtraPlayer> {
        self.player(state, team, pick).map(|player| ExtraPlayer {
            price: player[PRICE_AT],
            position_and_face: player[FACE_AT],
        })
    }

    /// `GetPlayer`'s players past another team's 16: [`WorldSquads::get_player`], else a long
    /// bench's record ([`WorldSquads::bench_record`]).
    fn extra_record(
        &mut self,
        state: &CareerState,
        team: u16,
        index: u16,
    ) -> Option<&mut [u8; PLAYER_LEN]> {
        if self.get_player(state, team, index).is_some() {
            return self.get_player(state, team, index);
        }
        self.bench_record(&state.world.squads, team, index)
    }

    /// `BTeam_CalledKind`: the club's player of record `slot` is called up, of any kind.
    fn called_up(&self, state: &CareerState, slot: usize) -> bool {
        club_record(state, slot)
            .is_some_and(|player| state.world.squads.b_team.called_kind(&name_of(player)) != 0)
    }

    fn extra_left(&mut self, state: &mut CareerState, team: u16, index: u16, name: &[u8]) {
        self.left(&mut state.world.squads, team, index, name);
    }

    /// `CpuRepl_AfterSale`: one of the team's own players past its 16 in the hole, with FROM
    /// SQUAD ([`replacement`]).
    fn after_sale<F: TeamFiles>(
        &mut self,
        state: &mut CareerState,
        market: (&TeamReader<'_, F>, &CareerParams),
        player: (u16, u16),
    ) -> Result<(), TransferError> {
        self.replace_sold(state, market, player)
    }

    fn take_added(&mut self, _: &mut CareerState) -> bool {
        self.cache.take_added()
    }

    /// `SquadExtras_ClubLoaded`: the club's own players past its 16 into its places 17.., up to
    /// its 30: not the gone ones nor a name already in its record's 16; each fielded in his
    /// place, one more player.
    fn club_loaded(&mut self, state: &mut CareerState) {
        self.cache.added = false;
        if !on(state) {
            return;
        }
        let club = state.scalars.sel_team_number;
        let block = self.block(&state.world.squads, club);
        let mut added = false;
        for (at, player) in block.players.iter().enumerate() {
            if state.scalars.career_num_players >= SQUAD_MOST {
                break;
            }
            if block.is_gone(at) {
                continue;
            }
            let name = name_of(player);
            let taken = (0..PLAYERS).any(|record| {
                let start = FIRST_PLAYER + record * PLAYER_LEN + NAME_AT.start;
                let held: Name = state.club[start..start + NAME_AT.len()]
                    .try_into()
                    .expect("a name's bytes");
                same_name(&held, &name)
            });
            if taken {
                continue;
            }
            let slot = state.scalars.career_num_players;
            let start = FIRST_PLAYER + usize::from(slot) * PLAYER_LEN;
            state.club[start..start + PLAYER_LEN].copy_from_slice(player);
            if let Some(place) = state
                .scalars
                .current_match_players
                .get_mut(usize::from(slot))
            {
                *place = u8::try_from(slot).expect("below 30");
            }
            state.scalars.career_num_players = slot + 1;
            added = true;
        }
        self.cache.added = added;
    }

    /// `SquadExtras_JobChange`: each of the first 16 the club fields (in the record now) who is
    /// one of its own past its 16 listed as gone, never back as such.
    fn job_change(&mut self, state: &mut CareerState) {
        if !on(state) {
            return;
        }
        let fielded = usize::from(state.scalars.career_num_players).min(PLAYERS);
        for place in 0..fielded {
            let Some(&record) = state.club_order().get(place) else {
                continue;
            };
            let Some(player) = club_record(state, usize::from(record)) else {
                continue;
            };
            let name = name_of(player);
            if name[0] != 0 {
                self.own_left(state, &name);
            }
        }
    }

    /// `SquadExtras_Reset`, `BTeam_Reset`: nobody gone, nobody called up.
    fn career_started(&mut self, state: &mut CareerState) {
        self.reset(&mut state.world.squads);
        self.reset_call_ups(&mut state.world.squads);
    }

    /// `BTeam_ReturnAll` ([`WorldSquads::return_all`]).
    fn season_ended(
        &mut self,
        state: &mut CareerState,
        context: ReturnContext<'_>,
        rng: &mut Rng,
    ) -> Result<(), BTeamError> {
        self.return_all(state, context, rng)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::BTreeMap;

    use super::*;
    use crate::career::roster::tests::{CLUB, career, fixed};
    use crate::career::squads::{
        BTeamCall, BTeamCalls, Departed, DepartedPlayer, Replacements, UsedSquad,
    };

    /// Another club of the world.
    const OTHER: u16 = 0x0A02;

    /// A reserve's form byte.
    const RESERVE: u8 = 0x9A;

    /// A world's players past the 16, counting its reads.
    #[derive(Default)]
    struct Files {
        /// Each club's.
        extras: BTreeMap<u16, Vec<[u8; PLAYER_LEN]>>,
        /// The reads.
        reads: Cell<usize>,
    }

    impl TeamExtras for Files {
        fn extras(&self, number: u8, ordinal: u8) -> Vec<[u8; PLAYER_LEN]> {
            self.reads.set(self.reads.get() + 1);
            let team = u16::from_be_bytes([number, ordinal]);
            self.extras.get(&team).cloned().unwrap_or_default()
        }

        fn born(&self, _: u8, _: u8) -> Vec<u16> {
            Vec::new()
        }
    }

    /// A player record named `name`, of price step `price`.
    fn player(name: &str, price: u8) -> [u8; PLAYER_LEN] {
        let mut record = [0; PLAYER_LEN];
        record[NAME_AT][..name.len()].copy_from_slice(name.as_bytes());
        record[PRICE_AT] = price;
        record[FACE_AT] = price.wrapping_mul(2);
        record
    }

    /// A name's field.
    fn name(text: &str) -> Name {
        name_field(text.as_bytes())
    }

    /// The world: the club's players past its 16 `X0`, `X1`, `C3` (a name in its 16) and `X3`,
    /// the other club's `Y0` to `Y3` and one of no name.
    fn files() -> Files {
        let mut extras = BTreeMap::new();
        extras.insert(
            CLUB,
            ["X0", "X1", "C3", "X3"]
                .iter()
                .map(|text| player(text, 1))
                .collect(),
        );
        extras.insert(
            OTHER,
            ["Y0", "Y1", "", "Y3", "Y4"]
                .iter()
                .zip(1..)
                .map(|(text, price)| player(text, price))
                .collect(),
        );
        Files {
            extras,
            reads: Cell::new(0),
        }
    }

    /// The club's career, its 16 players named `C0` to `C15`, fielded in order.
    fn state() -> CareerState {
        let mut state = career();
        state.scalars.career_num_players = 16;
        for slot in 0..CAREER_LINE_UP {
            let start = FIRST_PLAYER + slot * PLAYER_LEN;
            state.club[start..start + PLAYER_LEN].copy_from_slice(&player(&format!("C{slot}"), 0));
        }
        state
    }

    /// The club's record `slot`'s name.
    fn club_name(state: &CareerState, slot: usize) -> Name {
        name_of(club_record(state, slot).expect("a record"))
    }

    #[test]
    fn a_club_taken_on_gets_its_own_players_past_16_not_gone_nor_held() {
        let files = files();
        let mut cache = ExtrasCache::default();
        let mut state = state();
        state.world.squads.departed = Departed::new(
            0,
            vec![DepartedPlayer {
                team: CLUB,
                index: 17,
                name: name("X1"),
            }],
        );
        let mut squads = WorldSquads::new(&files, &mut cache);
        squads.club_loaded(&mut state);
        assert_eq!(state.scalars.career_num_players, 18);
        assert_eq!(club_name(&state, 16), name("X0"));
        assert_eq!(club_name(&state, 17), name("X3"));
        assert_eq!(state.scalars.current_match_players[17], 17);
        assert!(squads.take_added(&mut state));
        assert!(!squads.take_added(&mut state), "once");
    }

    #[test]
    fn a_club_taken_on_stops_at_30_players() {
        let files = files();
        let mut cache = ExtrasCache::default();
        let mut state = state();
        state.scalars.career_num_players = SQUAD_MOST - 1;
        let mut squads = WorldSquads::new(&files, &mut cache);
        squads.club_loaded(&mut state);
        assert_eq!(state.scalars.career_num_players, SQUAD_MOST);
        assert_eq!(club_name(&state, 29), name("X0"));
        assert!(squads.take_added(&mut state));
        squads.club_loaded(&mut state);
        assert!(!squads.take_added(&mut state), "none added: none taken");
    }

    #[test]
    fn a_national_team_s_career_has_no_squads_of_30() {
        let files = files();
        let mut cache = ExtrasCache::default();
        let mut state = state();
        state.scalars.is_national_selector = 1;
        let mut squads = WorldSquads::new(&files, &mut cache);
        cache_added(&mut squads);
        squads.club_loaded(&mut state);
        assert_eq!(state.scalars.career_num_players, 16);
        assert!(!squads.take_added(&mut state), "cleared all the same");
        assert_eq!(squads.count(&state, OTHER), 0);
        assert_eq!(squads.player(&state, OTHER, 16), None);
        assert_eq!(squads.get_player(&state, OTHER, 16), None);
        assert_eq!(squads.nth(&state, OTHER, 0), None);
        assert_eq!(squads.market_pick(&state, OTHER, 3, &mut fixed(17)), 3);
        assert_eq!(files.reads.get(), 0, "nothing read");
    }

    /// The club just loaded as having got its players past its 16.
    fn cache_added(squads: &mut WorldSquads<'_, Files>) {
        squads.cache.added = true;
    }

    #[test]
    fn another_club_s_players_past_16_are_its_own_not_gone() {
        let files = files();
        let mut cache = ExtrasCache::default();
        let mut state = state();
        state.world.squads.replacements = Replacements::new(
            true,
            vec![UsedSquad {
                team: OTHER,
                mask: 0b1_0000,
            }],
        );
        let mut squads = WorldSquads::new(&files, &mut cache);
        assert_eq!(squads.count(&state, OTHER), 5);
        assert_eq!(squads.count(&state, CLUB), 0, "not the club's");
        assert_eq!(squads.player(&state, OTHER, 15), None);
        assert_eq!(
            squads.player(&state, OTHER, 16).map(|p| name_of(p)),
            Some(name("Y0"))
        );
        assert_eq!(squads.player(&state, OTHER, 18), None, "no name");
        assert_eq!(
            squads.player(&state, OTHER, 20),
            None,
            "used by a replacement"
        );
        assert_eq!(squads.player(&state, OTHER, 21), None, "past its players");
        assert_eq!(squads.player(&state, OTHER, SQUAD_MOST), None);
        assert_eq!(squads.player(&state, CLUB, 16), None);
        assert_eq!(squads.get_player(&state, OTHER, 15), None);
        assert_eq!(
            squads.get_player(&state, OTHER, 18),
            Some(&mut [0; PLAYER_LEN])
        );
        assert_eq!(
            squads.get_player(&state, OTHER, 17).map(|p| p[PRICE_AT]),
            Some(2)
        );
        assert_eq!(squads.nth(&state, OTHER, 0), Some(16));
        assert_eq!(squads.nth(&state, OTHER, 1), Some(17));
        assert_eq!(squads.nth(&state, OTHER, 2), Some(19));
        assert_eq!(squads.nth(&state, OTHER, 3), None);
        assert_eq!(squads.nth(&state, OTHER, -1), None);
        assert_eq!(squads.nth(&state, CLUB, 0), None);
        assert_eq!(
            squads.extra_player(&state, OTHER, 19),
            Some(ExtraPlayer {
                price: 4,
                position_and_face: 8
            })
        );
        assert_eq!(files.reads.get(), 1, "read once");
    }

    #[test]
    fn the_market_draws_once_more_for_a_club_with_players_past_16() {
        let files = files();
        let mut cache = ExtrasCache::default();
        let mut state = state();
        state.world.squads.b_team = BTeamCalls::new(vec![BTeamCall {
            kind: 1,
            index: 17,
            team: OTHER,
            name: name("Y1"),
        }]);
        let mut squads = WorldSquads::new(&files, &mut cache);
        // 16 % 21 the 17th; the 18th called up; 15 one of the 16; the 20th.
        assert_eq!(squads.market_pick(&state, OTHER, 3, &mut fixed(0x10)), 16);
        assert_eq!(squads.market_pick(&state, OTHER, 3, &mut fixed(17)), 3);
        assert_eq!(squads.market_pick(&state, OTHER, 3, &mut fixed(15)), 3);
        assert_eq!(squads.market_pick(&state, OTHER, 3, &mut fixed(19)), 19);
        assert_eq!(
            squads.market_pick(&state, OTHER, 3, &mut fixed(18)),
            3,
            "no name"
        );
        assert_eq!(
            squads.market_pick(&state, OTHER, 3, &mut fixed(37)),
            16,
            "modulo 21"
        );
        assert_eq!(squads.market_pick(&state, CLUB, 3, &mut fixed(16)), 3);
        let mut rng = Rng::default();
        let before = rng.clone();
        assert_eq!(squads.market_pick(&state, 0x0A03, 3, &mut rng), 3);
        assert_eq!(rng, before, "no draw for a club of none");
        let mut drawn = rng.clone();
        let draw = (drawn.rand2() & DRAW_BITS) % 21;
        let picked = squads.market_pick(&state, OTHER, 3, &mut rng);
        assert_eq!(rng, drawn, "one for a club of some");
        assert_eq!(
            picked,
            if draw >= 16 && draw != 17 && draw != 18 {
                draw
            } else {
                3
            }
        );
    }

    #[test]
    fn a_player_gone_is_listed_once_and_the_market_sees_it() {
        let files = files();
        let mut cache = ExtrasCache::default();
        let mut state = state();
        let mut squads = WorldSquads::new(&files, &mut cache);
        assert!(squads.player(&state, OTHER, 17).is_some());
        squads.extra_left(&mut state, OTHER, 17, b"Y1");
        squads.extra_left(&mut state, OTHER, 17, b"Y1");
        squads.extra_left(&mut state, OTHER, 15, b"C15");
        squads.extra_left(&mut state, OTHER, SQUAD_MOST, b"Z");
        assert_eq!(
            state.world.squads.departed.left(),
            [DepartedPlayer {
                team: OTHER,
                index: 17,
                name: name("Y1"),
            }]
        );
        assert_eq!(squads.player(&state, OTHER, 17), None, "worked out again");
        assert_eq!(squads.nth(&state, OTHER, 1), Some(19));
        squads.reset(&mut state.world.squads);
        assert!(state.world.squads.departed.left().is_empty());
        assert!(squads.player(&state, OTHER, 17).is_some(), "back");
        assert_eq!(files.reads.get(), 1);
    }

    #[test]
    fn a_departed_player_moved_is_found_by_name() {
        let files = files();
        let mut cache = ExtrasCache::default();
        let mut state = state();
        state.world.squads.departed = Departed::new(
            0,
            vec![
                DepartedPlayer {
                    team: OTHER,
                    index: 16,
                    name: name("Y3"),
                },
                DepartedPlayer {
                    team: OTHER,
                    index: 3,
                    name: name("Y4"),
                },
                DepartedPlayer {
                    team: CLUB,
                    index: 16,
                    name: name("Y0"),
                },
            ],
        );
        let mut squads = WorldSquads::new(&files, &mut cache);
        assert!(squads.player(&state, OTHER, 16).is_some(), "another club's");
        assert_eq!(squads.player(&state, OTHER, 19), None);
        assert_eq!(squads.player(&state, OTHER, 20), None);
    }

    #[test]
    fn eight_clubs_are_kept_round_robin_with_what_was_written() {
        let mut files = files();
        for ordinal in 3..=10 {
            files
                .extras
                .insert(u16::from_be_bytes([0x0A, ordinal]), vec![player("Z", 1)]);
        }
        let mut cache = ExtrasCache::default();
        let state = state();
        let mut squads = WorldSquads::new(&files, &mut cache);
        squads.extra_record(&state, OTHER, 16).expect("a record")[PRICE_AT] = 9;
        for ordinal in 3..=9 {
            squads.count(&state, u16::from_be_bytes([0x0A, ordinal]));
        }
        assert_eq!(
            squads.player(&state, OTHER, 16).map(|p| p[PRICE_AT]),
            Some(9),
            "kept"
        );
        assert_eq!(files.reads.get(), 8);
        squads.count(&state, 0x0A0A);
        assert_eq!(files.reads.get(), 9);
        assert_eq!(
            squads.player(&state, OTHER, 16).map(|p| p[PRICE_AT]),
            Some(1),
            "read again"
        );
        assert_eq!(files.reads.get(), 10);
        squads.count(&state, 0x0A03);
        assert_eq!(files.reads.get(), 11, "its block taken by the other club");
    }

    #[test]
    fn a_long_bench_brings_the_named_and_in_a_career_not_the_gone() {
        let files = files();
        let mut cache = ExtrasCache::default();
        let squads_state = SquadsState {
            departed: Departed::new(
                0,
                vec![DepartedPlayer {
                    team: OTHER,
                    index: 16,
                    name: name("Y0"),
                }],
            ),
            replacements: Replacements::default(),
            b_team: BTeamCalls::default(),
        };
        let mut squads = WorldSquads::new(&files, &mut cache);
        let bench = |squads: &mut WorldSquads<'_, Files>, career, n| {
            squads
                .bench_player(&squads_state, career, (OTHER, n))
                .map(|(index, player)| (index, name_of(player)))
        };
        assert_eq!(bench(&mut squads, false, 0), Some((16, name("Y0"))));
        assert_eq!(
            bench(&mut squads, false, 2),
            Some((19, name("Y3"))),
            "no name skipped"
        );
        assert_eq!(bench(&mut squads, true, 0), Some((17, name("Y1"))));
        assert_eq!(bench(&mut squads, true, 2), Some((20, name("Y4"))));
        assert_eq!(bench(&mut squads, true, 3), None);
        assert_eq!(bench(&mut squads, true, -1), None);
        let record = |squads: &mut WorldSquads<'_, Files>, index| {
            squads
                .bench_record(&squads_state, OTHER, index)
                .map(|player| name_of(player))
        };
        assert_eq!(record(&mut squads, 16), Some(name("Y0")), "gone or not");
        assert_eq!(record(&mut squads, 18), None, "no name");
        assert_eq!(record(&mut squads, 21), None);
        assert_eq!(record(&mut squads, 15), None);
        assert_eq!(record(&mut squads, SQUAD_MOST), None);
    }

    #[test]
    fn another_club_s_record_past_16_is_a_long_bench_s_outside_a_club_s_career() {
        let files = files();
        let mut cache = ExtrasCache::default();
        let mut state = state();
        state.world.squads.departed = Departed::new(
            0,
            vec![DepartedPlayer {
                team: OTHER,
                index: 16,
                name: name("Y0"),
            }],
        );
        let mut squads = WorldSquads::new(&files, &mut cache);
        assert_eq!(
            squads.extra_record(&state, OTHER, 16),
            Some(&mut [0; PLAYER_LEN])
        );
        state.scalars.is_national_selector = 1;
        assert_eq!(
            squads.extra_record(&state, OTHER, 16).map(|p| name_of(p)),
            Some(name("Y0"))
        );
        assert_eq!(squads.extra_record(&state, OTHER, 18), None);
    }

    #[test]
    fn the_club_s_own_players_past_16_are_paid_as_reserves_and_listed_when_they_leave() {
        let files = files();
        let mut cache = ExtrasCache::default();
        let mut state = state();
        let mut squads = WorldSquads::new(&files, &mut cache);
        let start = FIRST_PLAYER + 20 * PLAYER_LEN;
        state.club[start..start + PLAYER_LEN].copy_from_slice(&player("X3", 1));
        let mut reserve = player("X3", 1);
        reserve[FORM_AT] = RESERVE;
        let start = FIRST_PLAYER + 21 * PLAYER_LEN;
        state.club[start..start + PLAYER_LEN].copy_from_slice(&reserve);
        assert!(
            !squads.wage_facts(&state, 21).own_extra,
            "a reserve's share first"
        );
        assert_eq!(files.reads.get(), 0, "nothing read for a reserve");
        assert!(squads.wage_facts(&state, 20).own_extra);
        assert!(!squads.wage_facts(&state, 4).own_extra);
        assert!(squads.wage_facts(&state, 3).own_extra, "C3 by name");
        assert_eq!(
            squads.wage_facts(&state, CAREER_LINE_UP),
            WageFacts::default()
        );
        squads.own_leaving(&mut state, 4);
        assert!(state.world.squads.departed.left().is_empty());
        squads.own_leaving(&mut state, 20);
        assert_eq!(
            state.world.squads.departed.left(),
            [DepartedPlayer {
                team: CLUB,
                index: 19,
                name: name("X3"),
            }]
        );
        squads.own_leaving(&mut state, CAREER_LINE_UP);
        assert_eq!(state.world.squads.departed.left().len(), 1);
    }

    #[test]
    fn a_call_up_for_a_match_is_paid_nothing() {
        let files = files();
        let mut cache = ExtrasCache::default();
        let mut state = state();
        state.world.squads.b_team = BTeamCalls::new(vec![
            BTeamCall {
                kind: 1,
                index: 3,
                team: OTHER,
                name: name("C4"),
            },
            BTeamCall {
                kind: 2,
                index: 4,
                team: OTHER,
                name: name("C5"),
            },
        ]);
        let mut squads = WorldSquads::new(&files, &mut cache);
        assert!(squads.wage_facts(&state, 4).match_call_up);
        assert!(!squads.wage_facts(&state, 5).match_call_up);
        assert!(squads.called_up(&state, 4));
        assert!(squads.called_up(&state, 5));
        assert!(!squads.called_up(&state, 6));
        assert!(!squads.called_up(&state, CAREER_LINE_UP));
    }

    #[test]
    fn a_job_change_lists_the_club_s_own_players_past_16_in_its_first_16() {
        let files = files();
        let mut cache = ExtrasCache::default();
        let mut state = state();
        let start = FIRST_PLAYER + 20 * PLAYER_LEN;
        state.club[start..start + PLAYER_LEN].copy_from_slice(&player("X0", 1));
        state.scalars.current_match_players.swap(2, 20);
        let mut squads = WorldSquads::new(&files, &mut cache);
        squads.job_change(&mut state);
        assert_eq!(
            state.world.squads.departed.left(),
            [
                DepartedPlayer {
                    team: CLUB,
                    index: 16,
                    name: name("X0"),
                },
                DepartedPlayer {
                    team: CLUB,
                    index: 18,
                    name: name("C3"),
                }
            ]
        );
        state.scalars.is_national_selector = 1;
        state.world.squads.departed = Departed::default();
        squads.job_change(&mut state);
        assert!(state.world.squads.departed.left().is_empty());
    }

    #[test]
    fn the_generation_skips_zero() {
        let mut cache = ExtrasCache::default();
        assert_eq!(cache.generation, 1);
        cache.generation = u32::MAX;
        cache.changed();
        assert_eq!(cache.generation, 1);
        cache.changed();
        assert_eq!(cache.generation, 2);
    }
}
