//! The tournaments the game's loader appends to the career index (upstream save_format_json.c
//! `DataJson_InstallCompetitionGraph`'s dynamic tournaments: those no compiled record shares an
//! id with, the Copa Libertadores), installed as it installs them: each record loaded from
//! upstream's `bin/data_json/competitions/tournaments.json` (`DataJson_LoadCompetitionTournament`),
//! appended with a copy of its own (`Comp_AppendCareerContest`), registered by its id
//! (`Comp_Register`). Once, at the oracle's first lock: World 1996-97's career index, as the game
//! runs it.

use std::ffi::c_void;
use std::sync::Once;

use super::bindings::save_format_json_c::{
    CompetitionTournament, DataJson_LoadCompetitionTournament,
};

unsafe extern "C" {
    /// src/competition_data.c: a contest appended to the career index.
    fn Comp_AppendCareerContest(template: *mut c_void, copy: *mut c_void, size: u16) -> i32;
    /// src/competition_data.c: a record registered by its id.
    fn Comp_Register(competition: *mut c_void);
}

/// The ids of the tournaments upstream's SDL build compiles no record of (include/comp_identity.h
/// `COMPID_copaLibertadores`; the Amiga's competition_data_copa_baked.c).
const APPENDED: [i64; 1] = [162];

/// Upstream's data folder, under its checkout (`data_json/` the loader reads, its countries'
/// file among them).
const DATA: &str = "bin";

/// Upstream's tournaments' file, in its data folder.
const TOURNAMENTS: &str = "data_json/competitions/tournaments.json";

/// The bytes of a record's names' pool (`DJ_NAMEPOOL`'s room).
const NAME_POOL: usize = 256;

/// The install's once.
static INSTALLED: Once = Once::new();

/// The appended tournaments installed, once.
///
/// # Panics
///
/// When upstream's file is missing or not its records, or a record does not load.
pub(crate) fn install() {
    INSTALLED.call_once(|| {
        let data = std::path::Path::new(env!("OPENSWOS_UPSTREAM_CHECKOUT")).join(DATA);
        let text = std::fs::read_to_string(data.join(TOURNAMENTS)).expect("upstream's tournaments");
        // The loader reads its countries' defines from the data folder, as the game's does.
        *super::career::DATA_FOLDER.lock().expect("the data folder") = Some(data);
        let file: serde_json::Value = serde_json::from_str(&text).expect("its records");
        let records = file["competitions"].as_array().expect("its competitions");
        for comp_id in APPENDED {
            let Some(record) = records
                .iter()
                .find(|record| record["comp"]["comp_id"].as_i64() == Some(comp_id))
            else {
                continue;
            };
            let object = serde_json::to_string(record).expect("a record's text");
            // Upstream keeps each heap record for good: so do these.
            let template = Box::leak(Box::new(
                std::mem::MaybeUninit::<CompetitionTournament>::zeroed(),
            ));
            let copy = Box::leak(Box::new(
                std::mem::MaybeUninit::<CompetitionTournament>::zeroed(),
            ));
            let pool = Box::leak(Box::new([0u8; NAME_POOL]));
            let size = u16::try_from(size_of::<CompetitionTournament>()).expect("a record's size");
            // SAFETY: upstream's loader writes the record and its names within the buffers given
            // their sizes; the career index's append and the registry keep their pointers, which
            // live for good.
            unsafe {
                let loaded = DataJson_LoadCompetitionTournament(
                    object.as_ptr().cast(),
                    i32::try_from(object.len()).expect("a record's length"),
                    template.as_mut_ptr().cast(),
                    pool.as_mut_ptr().cast(),
                    i32::try_from(NAME_POOL).expect("a pool's size"),
                );
                assert_eq!(loaded, 0, "the record {comp_id} loads");
                let appended = Comp_AppendCareerContest(
                    template.as_mut_ptr().cast(),
                    copy.as_mut_ptr().cast(),
                    size,
                );
                assert_eq!(appended, 0, "the career index has room");
                Comp_Register(template.as_mut_ptr().cast());
            }
        }
        *super::career::DATA_FOLDER.lock().expect("the data folder") = None;
    });
}
