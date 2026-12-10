//! src/uefa_access.c: the qualifying rounds over the input and the state a test sets. `UQ_IN`
//! and `UQ_CUPONLY_FILE` are written from the setup, `UQ_S` points at a state written from the
//! test's; the outputs (`UQ_OUT`, `UQ_R`, `UQ_CP`) zeroed before a call and read after it,
//! `UQ_S` null again.

use super::bindings::uefa_access_c as access;
use super::stubs;
use super::tables;
use crate::uefa_access::{
    BRACKET, CLUB_SLOTS, PHASE_CLUBS, QualOut, QualResolved, QualSeason, QualSetup, QualState,
};

/// `state` as upstream's.
pub(super) fn write_state(state: &QualState) -> Box<access::uq_state> {
    // SAFETY: `uq_state` is plain integers: all zeros is a value of it.
    let mut s: Box<access::uq_state> = Box::new(unsafe { std::mem::zeroed() });
    s.mark = state.mark;
    s.m = state.m;
    s.s = state.s;
    s.sc = state.sc;
    s.k = state.k;
    s.res = state.res;
    s.gn = state.gn;
    s.gl = state.gl;
    s.nbr = u16::try_from(state.br.len().min(BRACKET)).expect("320 ties");
    for (slot, &(r, aw, a, b)) in s.br.iter_mut().zip(&state.br) {
        slot.r = r;
        slot.aw = aw;
        slot.a = a;
        slot.b = b;
    }
    s
}

/// Upstream's state read.
pub(super) fn read_state(s: &access::uq_state) -> QualState {
    QualState {
        mark: s.mark,
        m: s.m,
        s: s.s,
        sc: s.sc,
        k: s.k,
        res: s.res,
        gn: s.gn,
        gl: s.gl,
        br: s
            .br
            .iter()
            .take(usize::from(s.nbr))
            .map(|tie| (tie.r, tie.aw, tie.a, tie.b))
            .collect(),
    }
}

/// The outputs zeroed and `UQ_S` pointed at `state`.
///
/// # Safety
///
/// `state` outlives the call that reads `UQ_S`, which is nulled after it.
unsafe fn prepare(state: &mut access::uq_state) {
    // SAFETY: plain writes of globals the lock's holder owns; the structs are plain integers.
    unsafe {
        access::UQ_OUT = std::mem::zeroed();
        access::UQ_R = std::mem::zeroed();
        access::UQ_NCP = 0;
        access::UQ_S = std::ptr::from_mut(state);
    }
}

/// `UQ_R` read as `uq_resolve` leaves it.
fn resolved() -> QualResolved {
    // SAFETY: a plain read of a global the lock's holder owns.
    let r = unsafe { (&raw const access::UQ_R).as_ref() }.expect("a global");
    if r.done == 0 {
        QualResolved::Next(r.r, r.opp)
    } else {
        QualResolved::Done(r.dest, Box::new(r.gl))
    }
}

/// See [`crate::Oracle::uq_season`].
pub(crate) fn season(setup: &QualSetup, state: &QualState) -> QualSeason {
    let specs: Vec<(usize, Vec<u8>)> = setup.eplay.clone();
    let mut s = write_state(state);
    let nclub = setup.clubs.len().min(CLUB_SLOTS);
    // SAFETY: plain writes of globals the lock's holder owns; the specs' bytes outlive the call
    // (their pointers nulled after it); the input's clubs fit `NC`.
    unsafe {
        let input = (&raw mut access::UQ_IN).as_mut().expect("a global");
        *input = std::mem::zeroed();
        input.seed = setup.seed;
        input.present = setup.present;
        input.eps = setup.eps;
        input.hold = setup.hold;
        input.nclub = u16::try_from(nclub).expect("600 clubs");
        input.league = setup.league;
        input.cup = setup.cup;
        for (slot, club) in input.club.iter_mut().zip(&setup.clubs) {
            slot.id = club.id;
            slot.rank = club.rank;
            slot.coef = club.coef;
            slot.str_ = club.strength;
        }
        input.manager = setup.manager;
        input.force = setup.force;
        input.lcup = setup.lcup;
        for (rank, spec) in &specs {
            input.eplay[*rank] = spec.as_ptr();
        }
        access::UQ_CUPONLY_FILE = [setup.cup_only_file, 0, 0, 0];
        prepare(&mut s);
        access::uq_season();
        access::UQ_S = std::ptr::null_mut();
        input.eplay = [std::ptr::null(); crate::uefa_access::RANK_SLOTS];
    }
    // SAFETY: plain reads of globals the lock's holder owns.
    let (out, r) = unsafe {
        (
            (&raw const access::UQ_OUT).as_ref().expect("a global"),
            (&raw const access::UQ_R).as_ref().expect("a global"),
        )
    };
    let list = |lists: &[[u16; crate::uefa_access::LIST_ROOM]; 3], counts: [u8; 3]| {
        std::array::from_fn(|cup| lists[cup][..usize::from(counts[cup]).min(PHASE_CLUBS)].to_vec())
    };
    let ties = usize::from(out.mt_n);
    QualSeason {
        out: QualOut {
            ls: list(&out.ls, out.n),
            status: out.status,
            nent: out.nent,
            round_of: out.round_of[..nclub].to_vec(),
            last: out.last[..nclub].to_vec(),
            manager_ties: (0..ties)
                .map(|tie| (out.mt_round[tie], out.mt_opp[tie], out.mt_win[tie]))
                .collect(),
            standin: out.standin,
            gl: list(&out.gl, out.gn),
            hkeep: out.hkeep,
        },
        pot: r.pot[..usize::from(r.npot)].to_vec(),
        state: read_state(&s),
    }
}

/// See [`crate::Oracle::uq_resolve`].
pub(crate) fn resolve(state: &QualState) -> QualResolved {
    let mut s = write_state(state);
    // SAFETY: `UQ_S` points at the state for the call only.
    unsafe {
        prepare(&mut s);
        access::uq_resolve();
        access::UQ_S = std::ptr::null_mut();
    }
    resolved()
}

/// See [`crate::Oracle::uq_coef`].
pub(crate) fn coef(state: &QualState) -> (Vec<(u16, u8, u8)>, QualState) {
    let mut s = write_state(state);
    // SAFETY: `UQ_S` points at the state for the call only.
    unsafe {
        prepare(&mut s);
        access::upstream_uq_coef();
        access::UQ_S = std::ptr::null_mut();
    }
    // SAFETY: plain reads of globals the lock's holder owns; the count is at most `UQ_CP`'s.
    let points = unsafe {
        let all = (&raw const access::UQ_CP).as_ref().expect("a global");
        all.iter()
            .take(usize::try_from(access::UQ_NCP).expect("640 points"))
            .map(|point| (point.team, point.units, point.count))
            .collect()
    };
    (points, read_state(&s))
}

/// See [`crate::Oracle::uefa_place_colours`].
pub(crate) fn place_colours(rank: i32, places: usize) -> (i32, Vec<u8>) {
    let mut colours = vec![0xFF; places];
    let count = i32::try_from(places).expect("a few places");
    // SAFETY: the buffer holds `count` bytes.
    let found = unsafe { access::UefaAccess_PlaceColours(rank, colours.as_mut_ptr(), count) };
    (found, colours)
}

/// See [`crate::Oracle::world_2627_playoff_specs`].
pub(crate) fn playoff_specs() -> Vec<(u8, Vec<u8>)> {
    // SAFETY: a plain read and write of a global the lock's holder owns, put back after.
    let world = unsafe { stubs::WORLD };
    // SAFETY: as above.
    unsafe { stubs::WORLD = stubs::WORLD_2627 };
    let leagues = tables::league_playoffs();
    // SAFETY: the world it had put back.
    unsafe { stubs::WORLD = world };
    leagues
        .into_iter()
        .filter_map(|league| league.spec.map(|spec| (league.country, spec)))
        .collect()
}
