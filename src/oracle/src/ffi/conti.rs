//! src/world_conti.c: the engine's globals written from a test's state, its calls made, the
//! state read back after each. Its statics (the generator, the rounds' entrants, the last draw,
//! the clubs placed) zeroed first, as a process starts; `CT_SPEC` and `CT_LP` point at the
//! test's bytes for the calls only.

use std::ffi::c_void;

use super::bindings::world_conti_c as conti;
use crate::conti::{
    CUPS, ContiCall, ContiClub, ContiEdition, ContiOut, ContiReply, ContiSegment, ContiState,
    GROUP_LIST, LEAGUE_PLACES, LIST_ROOM, RECORD, TOP_RECORDS,
};

unsafe extern "C" {
    /// The address of `rng`.
    #[link_name = "oracle_static_world_conti_rng"]
    fn rng() -> *mut c_void;
    /// The address of `E`.
    #[link_name = "oracle_static_world_conti_E"]
    fn entrants() -> *mut c_void;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_world_conti_E"]
    fn entrants_size() -> usize;
    /// The address of `EV`.
    #[link_name = "oracle_static_world_conti_EV"]
    fn vias() -> *mut c_void;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_world_conti_EV"]
    fn vias_size() -> usize;
    /// The address of `EK`.
    #[link_name = "oracle_static_world_conti_EK"]
    fn sides() -> *mut c_void;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_world_conti_EK"]
    fn sides_size() -> usize;
    /// The address of `EN`.
    #[link_name = "oracle_static_world_conti_EN"]
    fn counts() -> *mut c_void;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_world_conti_EN"]
    fn counts_size() -> usize;
    /// The address of `taken`.
    #[link_name = "oracle_static_world_conti_taken"]
    fn taken() -> *mut c_void;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_world_conti_taken"]
    fn taken_size() -> usize;
    /// The address of `D`.
    #[link_name = "oracle_static_world_conti_D"]
    fn drawn() -> *mut c_void;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_world_conti_D"]
    fn drawn_size() -> usize;
    /// The address of `DV`.
    #[link_name = "oracle_static_world_conti_DV"]
    fn drawn_vias() -> *mut c_void;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_world_conti_DV"]
    fn drawn_vias_size() -> usize;
    /// The address of `DK`.
    #[link_name = "oracle_static_world_conti_DK"]
    fn drawn_sides() -> *mut c_void;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_world_conti_DK"]
    fn drawn_sides_size() -> usize;
    /// The address of `g_uefa` (`u16`).
    #[link_name = "oracle_static_world_conti_g_uefa"]
    fn uefa() -> *mut c_void;
    /// The address of `TAB` (`u16[32]`).
    #[link_name = "oracle_static_world_conti_TAB"]
    fn table() -> *mut c_void;
    /// The address of `ntab` (`u8`).
    #[link_name = "oracle_static_world_conti_ntab"]
    fn table_count() -> *mut c_void;
    /// The address of `kWorld2627ContiSpec`.
    #[link_name = "oracle_static_world_data_kWorld2627ContiSpec"]
    fn baked_spec() -> *mut c_void;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_world_data_kWorld2627ContiSpec"]
    fn baked_spec_size() -> usize;
}

/// No segment (`CT_SEG.kind`).
const NO_SEGMENT: u8 = 0xFF;

/// A group end's list's empty place (`s_list`'s `0xFF`).
const NO_ROW: u8 = 0xFF;

/// The engine's globals and statics as a process starts: zero, no spec, no lists.
pub(crate) fn reset() {
    // SAFETY: plain writes of globals and statics the lock's holder owns, each of its own
    // size; the structs are plain integers.
    unsafe {
        conti::CT_SPEC = std::ptr::null();
        conti::CT_LP = [std::ptr::null_mut(); CUPS];
        conti::CT_IN = std::mem::zeroed();
        conti::CT_ST = std::mem::zeroed();
        conti::CT_OUT = std::mem::zeroed();
        conti::CT_ED = std::mem::zeroed();
        conti::CT_SEG = std::mem::zeroed();
        rng().cast::<u32>().write(0);
        uefa().cast::<u16>().write(0);
        table()
            .cast::<[u16; LEAGUE_PLACES]>()
            .write([0; LEAGUE_PLACES]);
        table_count().cast::<u8>().write(0);
        for (address, size) in [
            (entrants(), entrants_size()),
            (vias(), vias_size()),
            (sides(), sides_size()),
            (counts(), counts_size()),
            (taken(), taken_size()),
            (drawn(), drawn_size()),
            (drawn_vias(), drawn_vias_size()),
            (drawn_sides(), drawn_sides_size()),
        ] {
            address.cast::<u8>().write_bytes(0, size);
        }
    }
}

/// See [`crate::Oracle::conti_spec`].
pub(crate) fn spec() -> Vec<u8> {
    // SAFETY: the accessors give the static array's address and size.
    unsafe { std::slice::from_raw_parts(baked_spec().cast::<u8>(), baked_spec_size()).to_vec() }
}

/// A club as upstream's.
fn club_of(club: &ContiClub, slot: &mut conti::ct_in__bindgen_ty_1) {
    slot.id = club.id;
    slot.assoc = club.assoc;
    slot.str_ = club.strength;
    slot.pts = club.points;
}

/// See [`crate::Oracle::conti`].
pub(crate) fn run(spec: &[u8], state: &ContiState, calls: &[ContiCall]) -> Vec<ContiState> {
    let mut lists: Vec<Option<Box<[u16; LIST_ROOM]>>> =
        state.lists.iter().map(|list| list.map(Box::new)).collect();
    let pointers: Vec<*mut u16> = lists
        .iter_mut()
        .map(|list| {
            list.as_mut()
                .map_or(std::ptr::null_mut(), |list| list.as_mut_ptr())
        })
        .collect();
    // SAFETY: the spec's and the lists' bytes outlive the calls (their pointers nulled after
    // them).
    unsafe { write(spec, state, &pointers) };
    let mut states = Vec::with_capacity(calls.len());
    for call in calls {
        let reply = make(call);
        let mut state = read();
        state.reply = reply;
        states.push(state);
    }
    clear();
    states
}

/// The spec and the lists' pointers nulled after a run.
pub(super) fn clear() {
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        conti::CT_SPEC = std::ptr::null();
        conti::CT_LP = [std::ptr::null_mut(); CUPS];
    }
}

/// The engine's globals and statics as a process starts, then `state` written over them (no
/// segment), `spec` its spec, `lists` its lists (`CT_LP`).
///
/// # Safety
///
/// The lock's holder owns the globals; `spec` and each non-null list (32 words) outlive their
/// use, until [`clear`].
pub(super) unsafe fn write(spec: &[u8], state: &ContiState, lists: &[*mut u16]) {
    reset();
    // SAFETY: plain writes of globals and statics the lock's holder owns; the caller's.
    unsafe {
        let input = (&raw mut conti::CT_IN).as_mut().expect("a global");
        input.seed = state.seed;
        input.nclub = state.nclub;
        input.manager = state.manager;
        for (row, league) in input.league.iter_mut().zip(&state.league) {
            *row = *league;
        }
        input.cup.copy_from_slice(&state.cup);
        input.ap.copy_from_slice(&state.ap);
        input.cl.copy_from_slice(&state.cl);
        for (slot, club) in input.club.iter_mut().zip(&state.clubs) {
            club_of(club, slot);
        }
        write_holders(state);
        write_edition(&state.edition);
        conti::CT_SEG.kind = NO_SEGMENT;
        uefa().cast::<u16>().write(state.uefa);
        let mut words = [0; LEAGUE_PLACES];
        words[..state.table.len()].copy_from_slice(&state.table);
        table().cast::<[u16; LEAGUE_PLACES]>().write(words);
        table_count()
            .cast::<u8>()
            .write(u8::try_from(state.table.len()).expect("32 places"));
        let pointers = (&raw mut conti::CT_LP).as_mut().expect("a global");
        for (pointer, &list) in pointers.iter_mut().zip(lists) {
            *pointer = list;
        }
        conti::CT_SPEC = spec.as_ptr();
    }
}

/// The call `call` made, its answer.
pub(super) fn make(call: &ContiCall) -> ContiReply {
    let mut reply = ContiReply::default();
    // SAFETY: upstream's calls over the globals the lock's holder set; each buffer is of the
    // size the call reads or writes.
    unsafe {
        match call {
            ContiCall::Season => conti::ct_season(),
            ContiCall::Finish => conti::ct_finish(),
            ContiCall::Result(value) => conti::ct_result(*value),
            ContiCall::Resume => conti::ct_resume(),
            ContiCall::Begin => conti::ct_begin(),
            ContiCall::TableWords(words) => {
                conti::ct_table_words(words.as_ptr(), i32::try_from(words.len()).expect("a table"))
            }
            ContiCall::Country {
                standing,
                cup_winner,
            } => {
                assert_eq!(standing.len(), TOP_RECORDS * RECORD, "the top records");
                assert_eq!(cup_winner.len(), RECORD, "a record");
                conti::ct_country(standing.as_ptr(), cup_winner.as_ptr());
            }
            ContiCall::Go {
                manager,
                seed,
                uefa,
            } => conti::ct_go(*manager, *seed, *uefa),
            ContiCall::GameIn { id, next, won } => reply.value = conti::ct_gamein(*id, *next, *won),
            ContiCall::GroupPlace {
                cup,
                shape: (groups, size),
                words,
                played,
            } => {
                assert!(
                    words.len() >= GROUP_LIST && played.len() >= GROUP_LIST,
                    "64 rows"
                );
                reply.value =
                    conti::ct_gplace(*cup, *groups, *size, words.as_ptr(), played.as_ptr());
            }
            ContiCall::GroupEnd {
                cup,
                shape: (groups, size),
                rows,
                words,
                points,
            } => {
                assert!(
                    rows.len() >= GROUP_LIST
                        && words.len() >= GROUP_LIST
                        && points.len() >= GROUP_LIST,
                    "64 rows"
                );
                reply.rows.clone_from(rows);
                reply.list = vec![NO_ROW; GROUP_LIST];
                reply.value = conti::ct_gend(
                    *cup,
                    *groups,
                    *size,
                    reply.rows.as_mut_ptr(),
                    words.as_ptr(),
                    points.as_ptr(),
                    reply.list.as_mut_ptr(),
                );
            }
            ContiCall::ContestId(cup) => reply.value = conti::ct_contest_id(*cup),
        }
    }
    reply
}

/// `state`'s holders as upstream's `CT_ST`.
///
/// # Safety
///
/// The lock's holder owns `CT_ST`.
pub(super) unsafe fn write_holders(state: &ContiState) {
    // SAFETY: a plain write of a global the lock's holder owns.
    let holders = unsafe { (&raw mut conti::CT_ST).as_mut() }.expect("a global");
    holders.mark = state.holders_mark;
    holders.season = state.season;
    for (slot, club) in holders.hold.iter_mut().zip(&state.hold) {
        slot.id = club.id;
        slot.assoc = club.assoc;
        slot.str_ = club.strength;
        slot.pts = club.points;
    }
}

/// `edition` as upstream's `CT_ED`.
///
/// # Safety
///
/// The lock's holder owns `CT_ED`.
pub(super) unsafe fn write_edition(edition: &ContiEdition) {
    // SAFETY: a plain write of a global the lock's holder owns.
    let kept = unsafe { (&raw mut conti::CT_ED).as_mut() }.expect("a global");
    kept.mark = edition.mark;
    kept.ne = u16::try_from(edition.e.len()).expect("440 entrants");
    kept.seed = edition.seed;
    kept.mgr = edition.mgr;
    kept.nf = edition.nf;
    kept.pad = edition.pad;
    for (slot, &[cup, round, value]) in kept.f.iter_mut().zip(&edition.f) {
        slot.c = cup;
        slot.r = round;
        slot.v = value;
    }
    for (slot, &(id, place, strength)) in kept.e.iter_mut().zip(&edition.e) {
        [slot.id0, slot.id1] = id.to_le_bytes();
        slot.cr = place;
        [slot.s0, slot.s1] = strength.to_le_bytes();
    }
}

/// The engine's state read back, its lists those `CT_LP` points at.
pub(super) fn read() -> ContiState {
    // SAFETY: plain reads of globals and statics the lock's holder owns; each list pointer is
    // null or a list of 32 words (`write`'s).
    let (input, holders, out, edition, segment, generator, uefa_holder, (words, count), lists) = unsafe {
        (
            (&raw const conti::CT_IN).as_ref().expect("a global"),
            (&raw const conti::CT_ST).as_ref().expect("a global"),
            (&raw const conti::CT_OUT).as_ref().expect("a global"),
            (&raw const conti::CT_ED).as_ref().expect("a global"),
            (&raw const conti::CT_SEG).as_ref().expect("a global"),
            rng().cast::<u32>().read(),
            uefa().cast::<u16>().read(),
            (
                table().cast::<[u16; LEAGUE_PLACES]>().read(),
                table_count().cast::<u8>().read(),
            ),
            conti::CT_LP.map(|list| {
                (!list.is_null()).then(|| list.cast::<[u16; LIST_ROOM]>().read_unaligned())
            }),
        )
    };
    let club = |id, assoc, strength, points| ContiClub {
        id,
        assoc,
        strength,
        points,
    };
    ContiState {
        seed: input.seed,
        nclub: input.nclub,
        manager: input.manager,
        league: input.league.to_vec(),
        cup: input.cup.to_vec(),
        ap: input.ap.to_vec(),
        cl: input.cl.to_vec(),
        clubs: input
            .club
            .iter()
            .map(|slot| club(slot.id, slot.assoc, slot.str_, slot.pts))
            .collect(),
        holders_mark: holders.mark,
        season: holders.season,
        hold: holders
            .hold
            .iter()
            .map(|slot| club(slot.id, slot.assoc, slot.str_, slot.pts))
            .collect(),
        out: ContiOut {
            ncup: out.ncup,
            winner: out.winner.to_vec(),
            second: out.second.to_vec(),
            last: out.last.to_vec(),
            out_of: out.out_of.to_vec(),
            nent: out.nent.to_vec(),
            ent: out.ent.iter().flatten().flatten().copied().collect(),
            res: out.res.iter().flatten().flatten().copied().collect(),
        },
        edition: ContiEdition {
            mark: edition.mark,
            seed: edition.seed,
            mgr: edition.mgr,
            nf: edition.nf,
            pad: edition.pad,
            f: std::array::from_fn(|index| {
                let result = &edition.f[index];
                [result.c, result.r, result.v]
            }),
            e: edition
                .e
                .iter()
                .take(usize::from(edition.ne))
                .map(|entrant| {
                    (
                        u16::from_le_bytes([entrant.id0, entrant.id1]),
                        entrant.cr,
                        u16::from_le_bytes([entrant.s0, entrant.s1]),
                    )
                })
                .collect(),
        },
        segment: (segment.kind != NO_SEGMENT).then(|| ContiSegment {
            cup: segment.cup,
            round: segment.round,
            kind: segment.kind,
            legs: segment.legs,
            level: segment.level,
            month: segment.month,
            pos: segment.pos,
            clubs: segment.club[..usize::from(segment.n).min(segment.club.len())].to_vec(),
        }),
        lists: lists.to_vec(),
        uefa: uefa_holder,
        rng: generator,
        table: words[..usize::from(count).min(LEAGUE_PLACES)].to_vec(),
        reply: ContiReply::default(),
    }
}
