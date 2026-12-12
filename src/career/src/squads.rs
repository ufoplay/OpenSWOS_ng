//! A world's squads beyond the 16 (docs/PLAN.md M8 #6d; upstream include/squad_extras.h,
//! include/cpu_repl.h, include/bteam.h: the SWOS 96/97 Mod's tools/xtra.py, xleft.py,
//! cpurefill.py and bteam.py, Davide Lorigliola's, MIT): what a career keeps of them, saved
//! with it (the departed list `g_sqx`, the computer clubs' replacements from their squads
//! `g_cpuRepl`, the B team's call-ups `g_bteam`), and the club's squads of 30 ([`extras`]).
//!
//! A club's players are numbered as upstream's `GetPlayer` takes them: 0..15 its record's,
//! 16.. its players past them (the 17th player is index 16).

use openswos_team_resource::PLAYER_NAME_LEN;

pub mod extras;

pub use extras::{
    BTeamError, BTeamWorld, CallUpKind, CallUpRefused, EXTRAS_MAX, ExtrasCache, ReturnContext,
    TeamExtras, WorldSquads,
};

/// A player's name as upstream's fields hold it: its bytes to its 0, the rest 0.
pub type Name = [u8; PLAYER_NAME_LEN];

/// The departed list's entries at most (`SQX_LEFT_MAX`: the Mod's XS 128 and XL; the oldest
/// dropped once full).
pub const DEPARTED_MAX: usize = 256;

/// The clubs whose players past their 16 the computer clubs' replacements used, at most
/// (`CPU_REPL_CLUBS`: the oldest dropped).
pub const REPLACEMENT_CLUBS: usize = 64;

/// The B team's call-ups held at most (`BTEAM_MAX`: 4 for a match and 2 windows of 3).
pub const CALL_UPS_MAX: usize = 10;

/// The bits of a call-up's kind its kind is (`kind & 3`: 1 the next match, 2 the season).
const CALL_KIND: u8 = 3;

/// What a career keeps of a world's squads, saved with it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SquadsState {
    /// The world's clubs' players past their 16 gone from them (`g_sqx`).
    pub departed: Departed,
    /// The computer clubs' replacements from their squads (`g_cpuRepl`).
    pub replacements: Replacements,
    /// The career club's B team's call-ups (`g_bteam`).
    pub b_team: BTeamCalls,
}

/// The players past their clubs' 16 gone from them (upstream `SqxState`, the Mod's lists XS and
/// XL: the career save's `squad_extras`): bought from their club, gone from the career club,
/// or written into its record at a job change; never offered or brought back again.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Departed {
    /// The entry the next overwrites once the list is full (`ring`).
    ring: u8,
    /// The entries (`left[n]`), at most [`DEPARTED_MAX`].
    left: Vec<DepartedPlayer>,
}

/// A player past his club's 16 gone from it (upstream `SqxLeft`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DepartedPlayer {
    /// His club (`file << 8 | ordinal`, as the game packs it).
    pub team: u16,
    /// His place - 1 (16..).
    pub index: u8,
    /// His name (his place is checked against it).
    pub name: Name,
}

impl Departed {
    /// The list as a save holds it: the entry the next overwrites `ring` modulo the list's
    /// most, its first [`DEPARTED_MAX`] entries (upstream's loader).
    #[must_use]
    pub fn new(ring: u16, mut left: Vec<DepartedPlayer>) -> Self {
        left.truncate(DEPARTED_MAX);
        let [ring, ..] = (usize::from(ring) % DEPARTED_MAX).to_le_bytes();
        Self { ring, left }
    }

    /// The entry the next overwrites once the list is full.
    #[must_use]
    pub fn ring(&self) -> u16 {
        u16::from(self.ring)
    }

    /// The entries, the oldest first until the list is full.
    #[must_use]
    pub fn left(&self) -> &[DepartedPlayer] {
        &self.left
    }

    /// Whether the list holds team `team`'s player `index` named `name`.
    fn holds(&self, team: u16, index: u8, name: &Name) -> bool {
        self.left
            .iter()
            .any(|entry| entry.team == team && entry.index == index && same_name(&entry.name, name))
    }

    /// `entry` listed: a new entry, or once full the one [`Self::ring`] names overwritten and
    /// the ring moved on.
    fn add(&mut self, entry: DepartedPlayer) {
        if self.left.len() < DEPARTED_MAX {
            self.left.push(entry);
        } else {
            self.left[usize::from(self.ring)] = entry;
            self.ring = self.ring.wrapping_add(1);
        }
    }

    /// The list emptied (`SquadExtras_Reset`'s `n = ring = 0`).
    fn clear(&mut self) {
        self.ring = 0;
        self.left.clear();
    }
}

/// The computer clubs' replacements from their squads (upstream `CpuReplState`, the career
/// save's `cpu_replacements`): whether a computer club fills the hole a sale leaves with one of
/// its own players past its 16 (`fromSquad`: CPU REPL.: FROM SQUAD), and which of each club's
/// were used.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Replacements {
    /// FROM SQUAD rather than INVENTED.
    pub from_squad: bool,
    /// The clubs whose players past their 16 were used (`used[n]`), at most
    /// [`REPLACEMENT_CLUBS`].
    used: Vec<UsedSquad>,
}

/// A club's players past its 16 a replacement used (upstream `CpuReplState.used[]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsedSquad {
    /// The club (`file << 8 | ordinal`).
    pub team: u16,
    /// Its players past its 16 used (bit 0: the 17th).
    pub mask: u16,
}

impl Replacements {
    /// The replacements as a save holds them: its first [`REPLACEMENT_CLUBS`] clubs (upstream's
    /// loader).
    #[must_use]
    pub fn new(from_squad: bool, mut used: Vec<UsedSquad>) -> Self {
        used.truncate(REPLACEMENT_CLUBS);
        Self { from_squad, used }
    }

    /// A new career's (upstream `CpuRepl_NewCareer`): FROM SQUAD as the world's setting says
    /// (`cpu_replacements`), nobody used. A save without them is the default's (INVENTED,
    /// nobody used: `CpuRepl_LoadedWithout`).
    #[must_use]
    pub fn new_career(from_squad: bool) -> Self {
        Self::new(from_squad, Vec::new())
    }

    /// The clubs whose players past their 16 were used.
    #[must_use]
    pub fn used(&self) -> &[UsedSquad] {
        &self.used
    }

    /// Team `team`'s players past its 16 used (`used_mask(team, 0)`): none when it has no
    /// record.
    #[must_use]
    pub fn used_of(&self, team: u16) -> u16 {
        self.used
            .iter()
            .find(|used| used.team == team)
            .map_or(0, |used| used.mask)
    }

    /// Team `team`'s player `at` past its 16 used (`used_mask(team, 1)`, bit `at`: none past
    /// the mask's, as upstream's word): its record made when it has none, the oldest club's
    /// dropped once [`REPLACEMENT_CLUBS`] are held.
    pub(crate) fn mark_used(&mut self, team: u16, at: u8) {
        let bit = 1_u16.checked_shl(u32::from(at)).unwrap_or(0);
        if let Some(used) = self.used.iter_mut().find(|used| used.team == team) {
            used.mask |= bit;
            return;
        }
        if self.used.len() >= REPLACEMENT_CLUBS {
            self.used.remove(0);
        }
        self.used.push(UsedSquad { team, mask: bit });
    }
}

/// The career club's B team's call-ups (upstream `BTeamState`, the career save's `b_team`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BTeamCalls {
    /// The call-ups (`call[n]`), at most [`CALL_UPS_MAX`].
    called: Vec<BTeamCall>,
}

/// A player called up from the career club's B team (upstream `BTeamCall`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BTeamCall {
    /// Bits 0-1 the kind (1 the next match, 2 the season), bit 3 over age, bits 4-5 a season
    /// call-up's window.
    pub kind: u8,
    /// His place in the B team: 0..15 its record's, 16.. its players past them.
    pub index: u8,
    /// The B team (`file << 8 | ordinal`).
    pub team: u16,
    /// His name (his slot in the career club's squad is found by it).
    pub name: Name,
}

impl BTeamCalls {
    /// The call-ups as a save holds them: its first [`CALL_UPS_MAX`] (upstream's loader).
    #[must_use]
    pub fn new(mut called: Vec<BTeamCall>) -> Self {
        called.truncate(CALL_UPS_MAX);
        Self { called }
    }

    /// The call-ups.
    #[must_use]
    pub fn called(&self) -> &[BTeamCall] {
        &self.called
    }

    /// A call-up listed last (`BTeam_Add`'s; its checks keep the list within
    /// [`CALL_UPS_MAX`]).
    pub(crate) fn push(&mut self, call: BTeamCall) {
        self.called.push(call);
    }

    /// The call-up `at` of the list off it, the later ones moved down (`back`'s).
    ///
    /// # Panics
    ///
    /// Past the list's call-ups.
    pub(crate) fn remove(&mut self, at: usize) -> BTeamCall {
        self.called.remove(at)
    }

    /// Whether team `team`'s player `index` is called up (`BTeam_Holds`).
    #[must_use]
    pub fn holds(&self, team: u16, index: u16) -> bool {
        self.called
            .iter()
            .any(|call| call.team == team && u16::from(call.index) == index)
    }

    /// The kind of the call-up of the player named `name` (`BTeam_CalledKind`): the first
    /// call-up of his name's, 1 the next match, 2 the season; 0 none (or no name).
    #[must_use]
    pub fn called_kind(&self, name: &Name) -> u8 {
        if name[0] == 0 {
            return 0;
        }
        self.called
            .iter()
            .find(|call| same_name(&call.name, name))
            .map_or(0, |call| call.kind & CALL_KIND)
    }
}

/// Whether two names are the same (upstream's `same_name`): their bytes alike to the first 0,
/// or all [`PLAYER_NAME_LEN`].
fn same_name(a: &Name, b: &Name) -> bool {
    for (x, y) in a.iter().zip(b) {
        if x != y {
            return false;
        }
        if *x == 0 {
            return true;
        }
    }
    true
}

/// The name `name`'s bytes give (upstream's `copy_name`): at most its first 22 to a 0, the
/// rest 0.
fn copy_name(name: &[u8]) -> Name {
    let mut copied = [0; PLAYER_NAME_LEN];
    for (to, &from) in copied[..PLAYER_NAME_LEN - 1]
        .iter_mut()
        .zip(name.iter().take_while(|&&byte| byte != 0))
    {
        *to = from;
    }
    copied
}

/// The name field `name`'s bytes make (its bytes, then 0s; past [`PLAYER_NAME_LEN`] none read).
fn name_field(name: &[u8]) -> Name {
    let mut field = [0; PLAYER_NAME_LEN];
    for (to, &from) in field.iter_mut().zip(name) {
        *to = from;
    }
    field
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name's field.
    fn name(text: &str) -> Name {
        name_field(text.as_bytes())
    }

    #[test]
    fn names_are_the_same_to_their_first_zero_or_all_their_bytes() {
        assert!(same_name(&name("ROSSI"), &name("ROSSI")));
        assert!(!same_name(&name("ROSSI"), &name("ROSSO")));
        assert!(!same_name(&name("ROSSI"), &name("ROSSIX")));
        let mut a = name("ROSSI");
        let mut b = name("ROSSI");
        a[10] = b'A';
        b[10] = b'B';
        assert!(same_name(&a, &b), "past the 0 nothing is read");
        let full = [b'A'; PLAYER_NAME_LEN];
        assert!(same_name(&full, &full));
        let mut other = full;
        other[PLAYER_NAME_LEN - 1] = b'B';
        assert!(!same_name(&full, &other));
    }

    #[test]
    fn a_copied_name_keeps_22_bytes_to_its_zero() {
        assert_eq!(copy_name(b"ROSSI"), name("ROSSI"));
        let copied = copy_name(&[b'A'; PLAYER_NAME_LEN]);
        assert_eq!(copied[..PLAYER_NAME_LEN - 1], [b'A'; PLAYER_NAME_LEN - 1]);
        assert_eq!(copied[PLAYER_NAME_LEN - 1], 0);
        assert_eq!(copy_name(b"AB\0CD"), name("AB"));
    }

    #[test]
    fn a_club_s_replacements_used_are_marked_the_oldest_club_dropped_once_full() {
        let mut replacements = Replacements::new_career(true);
        assert!(replacements.from_squad);
        assert_eq!(replacements.used_of(7), 0, "no record");
        replacements.mark_used(7, 2);
        replacements.mark_used(7, 15);
        assert_eq!(replacements.used_of(7), 0x8004);
        replacements.mark_used(7, 16);
        assert_eq!(replacements.used_of(7), 0x8004, "past the word's bits none");
        let clubs = u16::try_from(REPLACEMENT_CLUBS).expect("a word");
        for team in 8..7 + clubs {
            replacements.mark_used(team, 0);
        }
        assert_eq!(replacements.used().len(), REPLACEMENT_CLUBS);
        replacements.mark_used(7 + clubs, 3);
        assert_eq!(replacements.used().len(), REPLACEMENT_CLUBS);
        assert_eq!(replacements.used_of(7), 0, "the oldest dropped");
        assert_eq!(replacements.used()[0].team, 8);
        assert_eq!(replacements.used_of(7 + clubs), 0x0008);
    }

    #[test]
    fn a_full_departed_list_overwrites_its_oldest_entry() {
        let entry = |index: u8| DepartedPlayer {
            team: 1,
            index,
            name: name("X"),
        };
        let mut list = Departed::default();
        for index in 0..=u8::MAX {
            list.add(entry(index));
        }
        assert_eq!(list.left().len(), DEPARTED_MAX);
        assert_eq!(list.ring(), 0);
        list.add(entry(7));
        assert_eq!(list.left()[0].index, 7);
        assert_eq!(list.ring(), 1);
        assert!(list.holds(1, 7, &name("X")));
        assert!(!list.holds(1, 0, &name("X")), "the oldest is gone");
        assert!(!list.holds(2, 7, &name("X")));
        list.clear();
        assert_eq!(list, Departed::default());
    }

    #[test]
    fn a_saved_list_is_kept_to_its_most() {
        let entry = DepartedPlayer {
            team: 1,
            index: 16,
            name: name("X"),
        };
        let list = Departed::new(300, vec![entry; DEPARTED_MAX + 1]);
        assert_eq!(list.ring(), 300 - 256);
        assert_eq!(list.left().len(), DEPARTED_MAX);
        let used = UsedSquad { team: 1, mask: 1 };
        let replacements = Replacements::new(true, vec![used; REPLACEMENT_CLUBS + 1]);
        assert_eq!(replacements.used().len(), REPLACEMENT_CLUBS);
        let call = BTeamCall {
            kind: 1,
            index: 3,
            team: 1,
            name: name("X"),
        };
        assert_eq!(BTeamCalls::new(vec![call; 11]).called().len(), CALL_UPS_MAX);
    }

    #[test]
    fn a_call_up_is_held_by_its_team_and_place_and_its_kind_found_by_name() {
        let calls = BTeamCalls::new(vec![
            BTeamCall {
                kind: 0x19,
                index: 17,
                team: 0x0102,
                name: name("BIANCHI"),
            },
            BTeamCall {
                kind: 2,
                index: 3,
                team: 0x0102,
                name: name("BIANCHI"),
            },
        ]);
        assert!(calls.holds(0x0102, 17));
        assert!(calls.holds(0x0102, 3));
        assert!(!calls.holds(0x0102, 4));
        assert!(!calls.holds(0x0103, 17));
        assert_eq!(
            calls.called_kind(&name("BIANCHI")),
            1,
            "the first's, its low bits"
        );
        assert_eq!(calls.called_kind(&name("VERDI")), 0);
        assert_eq!(calls.called_kind(&[0; PLAYER_NAME_LEN]), 0);
        assert_eq!(BTeamCalls::default().called_kind(&name("BIANCHI")), 0);
    }
}
