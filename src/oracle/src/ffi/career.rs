//! The career's globals by upstream's save's scalar table (src/save_format_json.c
//! `s_career_scalars`, through the oracle's accessor of it: `units.toml`'s `statics`): each field
//! set and read where the table says it lies, as its type says.

use std::ffi::{CStr, c_void};

use super::bindings::career_finances_c as finances;
use super::bindings::career_params_c as params;
use super::bindings::career_status_c as status;
use super::bindings::career_team_buffers_c as buffers;
use super::bindings::save_format_json_c as save;
use super::bindings::swos_amiga_data_imports_c as imports;
use super::bindings::swos_data_bulk_imports_c as bulk;
use super::bindings::teams_c as teams;
use super::bindings::world_finance_c;
use crate::career::{
    BidOrdinals, BoardFn, CLUB_RECORD, CareerFn, FillCall, JobOfferCall, MarketFn, NationalJobs,
    OfferCall, POOL_PLAYER_LEN, POOL_TEAM_LEN, PoolCall, ReviewCall, RosterCall, RosterOutcome,
    ScalarField, ScalarKind, ScalarValue, SeasonTotals, SquadFn, StatsSides, TeamLookup,
    TransferCall, TransferOutcome,
};

unsafe extern "C" {
    /// The address of `s_career_scalars` (`FieldDesc[]`, ended by `FLD_END`).
    #[link_name = "oracle_static_save_format_json_s_career_scalars"]
    fn career_scalars_table() -> *const c_void;
    /// The address of `findTeamInTmdBuffer` (`TeamFileEx *(uint16_t)`, static).
    #[link_name = "oracle_static_career_teams_findTeamInTmdBuffer"]
    fn tmd_lookup() -> *const c_void;
    /// The address of `lacksCareerChanges` (`int32_t(const TeamFileEx *)`, static).
    #[link_name = "oracle_static_career_teams_lacksCareerChanges"]
    fn lacks_changes() -> *const c_void;
    /// The address of `kPlayerAgeToFormDivisorTable` (`uint8_t[50]`).
    #[link_name = "oracle_static_career_status_kPlayerAgeToFormDivisorTable"]
    fn form_divisors_table() -> *const u8;
}

/// The table's entries, in its order, to its end.
fn entries() -> Vec<save::FieldDesc> {
    let mut entries = Vec::new();
    // SAFETY: the table is upstream's static array, ended by an entry of type `FLD_END`; each
    // entry is read by value.
    unsafe {
        let table = career_scalars_table().cast::<save::FieldDesc>();
        let mut at = 0;
        loop {
            let entry = table.add(at).read();
            if entry.type_ == save::FieldType_FLD_END {
                return entries;
            }
            entries.push(entry);
            at += 1;
        }
    }
}

/// `entry`'s kind, none for a type the career's table does not use.
fn kind(entry: &save::FieldDesc) -> Option<ScalarKind> {
    Some(match entry.type_ {
        save::FieldType_FLD_U8 => ScalarKind::U8,
        save::FieldType_FLD_S8 => ScalarKind::S8,
        save::FieldType_FLD_U16 => ScalarKind::U16,
        save::FieldType_FLD_S16 => ScalarKind::S16,
        save::FieldType_FLD_U32 => ScalarKind::U32,
        save::FieldType_FLD_S32 => ScalarKind::S32,
        save::FieldType_FLD_STR => ScalarKind::Text,
        save::FieldType_FLD_BYTES => ScalarKind::Bytes,
        save::FieldType_FLD_U16_ARRAY => ScalarKind::Words16,
        save::FieldType_FLD_U32_ARRAY => ScalarKind::Words32,
        _ => return None,
    })
}

/// `entry`'s name.
fn name(entry: &save::FieldDesc) -> String {
    // SAFETY: the table's names are string literals.
    unsafe { CStr::from_ptr(entry.name) }
        .to_string_lossy()
        .into_owned()
}

/// The table's fields.
pub(crate) fn fields() -> Vec<ScalarField> {
    entries()
        .iter()
        .filter_map(|entry| {
            Some(ScalarField {
                name: name(entry),
                kind: kind(entry)?,
                size: usize::try_from(entry.size).expect("a field's size"),
            })
        })
        .collect()
}

/// Each named field of `values` set, in the table's order as upstream's loader sets them (a
/// string, a buffer or an array its bytes past the value's none).
///
/// # Errors
///
/// A name the table does not hold, or a value not of its field's kind or past its size.
pub(crate) fn set(values: &[(String, ScalarValue)]) -> Result<(), String> {
    let entries = entries();
    if let Some((field, _)) = values
        .iter()
        .find(|(field, _)| !entries.iter().any(|entry| name(entry) == *field))
    {
        return Err(format!("no career scalar {field}"));
    }
    for entry in &entries {
        let field = name(entry);
        let Some((_, value)) = values.iter().find(|(name, _)| *name == field) else {
            continue;
        };
        let kind = kind(entry).ok_or_else(|| format!("{field}: a type of no scalar"))?;
        let size = usize::try_from(entry.size).expect("a field's size");
        // SAFETY: the address is the global's the table names, of its type's width or `size`
        // bytes; the lock's holder owns it.
        unsafe { write(entry.addr, (kind, size), value) }
            .map_err(|error| format!("{field}: {error}"))?;
    }
    super::match_day::repoint_slot_names();
    Ok(())
}

/// `value` written at `addr`, a field of `kind` and `size` bytes.
///
/// # Safety
///
/// `addr` holds such a field.
unsafe fn write(
    addr: *mut c_void,
    (kind, size): (ScalarKind, usize),
    value: &ScalarValue,
) -> Result<(), String> {
    // SAFETY: the caller's.
    unsafe {
        match (kind, value) {
            (ScalarKind::U8 | ScalarKind::S8, ScalarValue::Number(number)) => {
                addr.cast::<u8>().write(number.to_le_bytes()[0]);
            }
            (ScalarKind::U16 | ScalarKind::S16, ScalarValue::Number(number)) => {
                let [low, high, ..] = number.to_le_bytes();
                addr.cast::<u16>()
                    .write_unaligned(u16::from_le_bytes([low, high]));
            }
            (ScalarKind::U32 | ScalarKind::S32, ScalarValue::Number(number)) => {
                let [a, b, c, d, ..] = number.to_le_bytes();
                addr.cast::<u32>()
                    .write_unaligned(u32::from_le_bytes([a, b, c, d]));
            }
            (ScalarKind::Text, ScalarValue::Bytes(bytes)) => {
                // As upstream's `load_string_field`: the slot zeroed, at most its bytes but one.
                let kept = bytes.len().min(size.saturating_sub(1));
                addr.cast::<u8>().write_bytes(0, size);
                addr.cast::<u8>()
                    .copy_from_nonoverlapping(bytes.as_ptr(), kept);
            }
            (ScalarKind::Bytes, ScalarValue::Bytes(bytes)) => {
                if bytes.len() > size {
                    return Err(format!("{} bytes in {size}", bytes.len()));
                }
                addr.cast::<u8>().write_bytes(0, size);
                addr.cast::<u8>()
                    .copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            }
            (ScalarKind::Words16, ScalarValue::Words(words)) => {
                if words.len() * 2 > size {
                    return Err(format!("{} words in {size} bytes", words.len()));
                }
                addr.cast::<u8>().write_bytes(0, size);
                for (at, &word) in words.iter().enumerate() {
                    let word = u16::try_from(word).map_err(|_| format!("{word} past a word"))?;
                    addr.cast::<u16>().add(at).write_unaligned(word);
                }
            }
            (ScalarKind::Words32, ScalarValue::Words(words)) => {
                if words.len() * 4 > size {
                    return Err(format!("{} words in {size} bytes", words.len()));
                }
                addr.cast::<u8>().write_bytes(0, size);
                for (at, &word) in words.iter().enumerate() {
                    addr.cast::<u32>().add(at).write_unaligned(word);
                }
            }
            _ => return Err("a value of another kind".into()),
        }
    }
    Ok(())
}

/// Each field's value as upstream has it: a string to its end, a buffer and an array whole.
pub(crate) fn get() -> Vec<(String, ScalarValue)> {
    entries()
        .iter()
        .filter_map(|entry| {
            let kind = kind(entry)?;
            let size = usize::try_from(entry.size).expect("a field's size");
            // SAFETY: the address is the global's the table names, of its type's width or
            // `size` bytes; the lock's holder owns it.
            let value = unsafe { read(entry.addr, (kind, size)) };
            Some((name(entry), value))
        })
        .collect()
}

/// The value at `addr`, a field of `kind` and `size` bytes.
///
/// # Safety
///
/// `addr` holds such a field.
unsafe fn read(addr: *mut c_void, (kind, size): (ScalarKind, usize)) -> ScalarValue {
    // SAFETY: the caller's.
    unsafe {
        match kind {
            ScalarKind::U8 => ScalarValue::Number(i64::from(addr.cast::<u8>().read())),
            ScalarKind::S8 => ScalarValue::Number(i64::from(addr.cast::<i8>().read())),
            ScalarKind::U16 => ScalarValue::Number(i64::from(addr.cast::<u16>().read_unaligned())),
            ScalarKind::S16 => ScalarValue::Number(i64::from(addr.cast::<i16>().read_unaligned())),
            ScalarKind::U32 => ScalarValue::Number(i64::from(addr.cast::<u32>().read_unaligned())),
            ScalarKind::S32 => ScalarValue::Number(i64::from(addr.cast::<i32>().read_unaligned())),
            ScalarKind::Text => {
                let bytes = std::slice::from_raw_parts(addr.cast::<u8>(), size);
                let end = bytes.iter().position(|&byte| byte == 0).unwrap_or(size);
                ScalarValue::Bytes(bytes[..end].to_vec())
            }
            ScalarKind::Bytes => {
                ScalarValue::Bytes(std::slice::from_raw_parts(addr.cast::<u8>(), size).to_vec())
            }
            ScalarKind::Words16 => ScalarValue::Words(
                (0..size / 2)
                    .map(|at| u32::from(addr.cast::<u16>().add(at).read_unaligned()))
                    .collect(),
            ),
            ScalarKind::Words32 => ScalarValue::Words(
                (0..size / 4)
                    .map(|at| addr.cast::<u32>().add(at).read_unaligned())
                    .collect(),
            ),
        }
    }
}

/// The career club's record set to `club` (`_careerTeam`).
pub(crate) fn set_club(club: &[u8; CLUB_RECORD]) {
    // SAFETY: a plain write of the club's buffer, a global the lock's holder owns, of its size.
    unsafe {
        (&raw mut buffers::_careerTeam)
            .cast::<u8>()
            .copy_from_nonoverlapping(club.as_ptr(), CLUB_RECORD);
    }
}

/// The career club's record as upstream has it.
pub(crate) fn club() -> [u8; CLUB_RECORD] {
    let mut club = [0; CLUB_RECORD];
    // SAFETY: a plain read of the club's buffer, a global the lock's holder owns, of its size.
    unsafe {
        (&raw const buffers::_careerTeam)
            .cast::<u8>()
            .copy_to_nonoverlapping(club.as_mut_ptr(), CLUB_RECORD);
    }
    club
}

/// Upstream's compiled career params, kept at the first load (each load starts from them).
static COMPILED_PARAMS: std::sync::OnceLock<params::CareerParams> = std::sync::OnceLock::new();

/// The folder the data's files are found in, while a load reads them.
pub(crate) static DATA_FOLDER: std::sync::Mutex<Option<std::path::PathBuf>> =
    std::sync::Mutex::new(None);

/// A data file's path (src/swos_io.c `swos_data_path`): `rel` in the folder a load reads from,
/// written into `buf` (`buf_sz` bytes, its end with them, cut to fit).
///
/// # Safety
///
/// `rel` a string, `buf` of `buf_sz` bytes.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn swos_data_path(
    rel: *const std::ffi::c_char,
    buf: *mut std::ffi::c_char,
    buf_sz: u32,
) -> *const std::ffi::c_char {
    let folder = DATA_FOLDER
        .lock()
        .expect("the data folder")
        .clone()
        .unwrap_or_default();
    // SAFETY: the caller's.
    unsafe {
        let rel = CStr::from_ptr(rel).to_string_lossy().into_owned();
        let path = folder.join(rel);
        let bytes = path.to_string_lossy().into_owned().into_bytes();
        let size = usize::try_from(buf_sz).expect("a buffer's size");
        let kept = bytes.len().min(size.saturating_sub(1));
        buf.cast::<u8>()
            .copy_from_nonoverlapping(bytes.as_ptr(), kept);
        buf.cast::<u8>().add(kept).write(0);
        buf
    }
}

/// Upstream's career params loaded from `text` (`DataJson_LoadCareerParams`, over its compiled
/// defaults), a file the load reads in the process's own folder under `folder` (tests run as
/// processes at once, nextest's, never read one another's): each field, in the struct's order.
pub(crate) fn load_params(folder: &std::path::Path, text: &[u8]) -> Vec<(&'static str, i64)> {
    /// The file the loader reads, in the data folder.
    const FILE: &str = "data_json/career_params.json";
    let folder = folder.join(format!("process-{}", std::process::id()));
    let file = folder.join(FILE);
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("the data folder made");
    std::fs::write(&file, text).expect("the params' file written");
    // SAFETY: plain reads and writes of globals the lock's holder owns, then upstream's load.
    unsafe {
        let compiled = *COMPILED_PARAMS.get_or_init(|| params::_careerParams);
        params::_careerParams = compiled;
        *DATA_FOLDER.lock().expect("the data folder") = Some(folder);
        save::DataJson_LoadCareerParams();
        *DATA_FOLDER.lock().expect("the data folder") = None;
        let loaded = params::_careerParams;
        params_fields(&loaded)
    }
}

/// The career's seasons (`_careerParams.num_seasons`).
pub(crate) fn career_years() -> u16 {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { params::_careerParams.num_seasons }
}

/// Sets the career's seasons (`_careerParams.num_seasons`) to `years`.
pub(crate) fn set_career_years(years: u16) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { params::_careerParams.num_seasons = years };
}

/// `params`' fields by name, in the struct's order.
fn params_fields(params: &params::CareerParams) -> Vec<(&'static str, i64)> {
    let mut fields = vec![
        (
            "start_balance_value_mult",
            i64::from(params.start_balance_value_mult),
        ),
        (
            "start_balance_pct_min",
            i64::from(params.start_balance_pct_min),
        ),
        (
            "start_balance_pct_range",
            i64::from(params.start_balance_pct_range),
        ),
        ("start_balance_scale", i64::from(params.start_balance_scale)),
        ("gate_value_divisor", i64::from(params.gate_value_divisor)),
        (
            "gate_league_mult_home",
            i64::from(params.gate_league_mult_home),
        ),
        (
            "gate_league_mult_away",
            i64::from(params.gate_league_mult_away),
        ),
        ("gate_cup_mult", i64::from(params.gate_cup_mult)),
        ("wage_trialist_pct", i64::from(params.wage_trialist_pct)),
        ("wage_reserve_pct", i64::from(params.wage_reserve_pct)),
        ("wage_scale", i64::from(params.wage_scale)),
        ("board_ratio_ok", i64::from(params.board_ratio_ok)),
        ("board_ratio_good", i64::from(params.board_ratio_good)),
        ("board_ratio_poor", i64::from(params.board_ratio_poor)),
        (
            "board_ratio_terrible",
            i64::from(params.board_ratio_terrible),
        ),
        (
            "board_percentile_low",
            i64::from(params.board_percentile_low),
        ),
        (
            "board_percentile_high",
            i64::from(params.board_percentile_high),
        ),
        (
            "board_secondary_top2_bonus",
            i64::from(params.board_secondary_top2_bonus),
        ),
        (
            "board_tertiary_top2_bonus",
            i64::from(params.board_tertiary_top2_bonus),
        ),
        (
            "board_euro_top2_bonus",
            i64::from(params.board_euro_top2_bonus),
        ),
        ("wage_pct", i64::from(params.wage_pct)),
        ("team_value_wage_pct", i64::from(params.team_value_wage_pct)),
        ("running_cost_mode", i64::from(params.running_cost_mode)),
        ("running_cost_pct", i64::from(params.running_cost_pct)),
        ("league_gate_mult", i64::from(params.league_gate_mult)),
        ("sponsorship_mode", i64::from(params.sponsorship_mode)),
    ];
    for (division, &weeks) in params.sponsorship_weeks.iter().enumerate() {
        fields.push((SPONSORSHIP_WEEKS[division], i64::from(weeks)));
    }
    for (division, &weeks) in params.league_distribution_weeks.iter().enumerate() {
        fields.push((DISTRIBUTION_WEEKS[division], i64::from(weeks)));
    }
    fields.extend([
        (
            "profit_loss_sponsorship",
            i64::from(params.profit_loss_sponsorship),
        ),
        ("transfer_quota_mode", i64::from(params.transfer_quota_mode)),
        ("transfer_quota", i64::from(params.transfer_quota)),
        ("foreign_refill_mult", i64::from(params.foreign_refill_mult)),
        ("listed_bid_chance", i64::from(params.listed_bid_chance)),
        ("foreign_bid_chance", i64::from(params.foreign_bid_chance)),
        ("domestic_buyer_mode", i64::from(params.domestic_buyer_mode)),
        ("job_offer_expiry", i64::from(params.job_offer_expiry)),
        (
            "job_offer_first_week",
            i64::from(params.job_offer_first_week),
        ),
        ("job_offer_waves", i64::from(params.job_offer_waves)),
        (
            "job_offer_stop_season7",
            i64::from(params.job_offer_stop_season7),
        ),
        (
            "job_offer_phase_gate",
            i64::from(params.job_offer_phase_gate),
        ),
        (
            "job_offer_own_national",
            i64::from(params.job_offer_own_national),
        ),
        ("job_offer_pass", i64::from(params.job_offer_pass)),
        (
            "job_offer_rep_high_pct",
            i64::from(params.job_offer_rep_high_pct),
        ),
        (
            "job_offer_rep_low_pct",
            i64::from(params.job_offer_rep_low_pct),
        ),
        (
            "job_offer_selector_clubs",
            i64::from(params.job_offer_selector_clubs),
        ),
        (
            "job_offer_national_chance",
            i64::from(params.job_offer_national_chance),
        ),
        (
            "job_offer_abroad_chance",
            i64::from(params.job_offer_abroad_chance),
        ),
        ("num_seasons", i64::from(params.num_seasons)),
        (
            "foreign_pool_capacity",
            i64::from(params.foreign_pool_capacity),
        ),
        (
            "foreign_listing_capacity",
            i64::from(params.foreign_listing_capacity),
        ),
        (
            "transfer_list_capacity",
            i64::from(params.transfer_list_capacity),
        ),
        ("job_offers_capacity", i64::from(params.job_offers_capacity)),
        ("trialist_count_mode", i64::from(params.trialist_count_mode)),
    ]);
    fields
}

/// The sponsorship's weeks' fields, by division.
const SPONSORSHIP_WEEKS: [&str; 4] = [
    "sponsorship_weeks[0]",
    "sponsorship_weeks[1]",
    "sponsorship_weeks[2]",
    "sponsorship_weeks[3]",
];

/// The league distribution's weeks' fields, by division.
const DISTRIBUTION_WEEKS: [&str; 4] = [
    "league_distribution_weeks[0]",
    "league_distribution_weeks[1]",
    "league_distribution_weeks[2]",
    "league_distribution_weeks[3]",
];

/// What the stub of a world's weekly income credits the balance each time (`WorldFinance_Charge`).
static mut CHARGE_CREDIT: i32 = 0;

/// The times the weekly income was charged since the call began.
static mut CHARGES: u32 = 0;

/// A world's weekly income (src/world_finance.c `WorldFinance_Charge`): the test's credit added
/// to the balance (wrapping), the charge counted.
///
/// # Safety
///
/// Called by upstream's deductions, while the lock's holder runs them.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn WorldFinance_Charge() {
    if super::stubs::world_8485(|| true, false) {
        // SAFETY: upstream's on the career's globals (Europe 1984-85's money).
        unsafe { world_finance_c::upstream_WorldFinance_Charge() };
        return;
    }
    // SAFETY: plain reads and writes of globals the lock's holder owns.
    unsafe {
        finances::_newBalance = finances::_newBalance.wrapping_add(CHARGE_CREDIT);
        CHARGES += 1;
    }
}

/// A world's period begun (src/world_finance.c `WorldFinance_PeriodStart`, as the season's
/// totals are committed): the test's credit added to the balance (wrapping), counted as a
/// charge.
///
/// # Safety
///
/// Called by upstream's commit of the totals, while the lock's holder runs it.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn WorldFinance_PeriodStart() {
    if super::stubs::world_8485(|| true, false) {
        // SAFETY: upstream's on its own state (Europe 1984-85's money).
        unsafe { world_finance_c::upstream_WorldFinance_PeriodStart() };
        return;
    }
    // SAFETY: as `WorldFinance_Charge`'s.
    unsafe { WorldFinance_Charge() }
}

/// The season's totals set (the globals the save leaves).
pub(crate) fn set_season(totals: SeasonTotals) {
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        imports::_seasonWeeksDeducted = [totals.weeks_deducted];
        imports::_seasonRunningCostsAccum = [totals.running_costs.cast_unsigned()];
        imports::_seasonRunningCostsAccum2 = [totals.running_costs_again.cast_unsigned()];
        imports::_seasonWagesAccum = [totals.wages.cast_unsigned()];
        imports::_seasonGateReceiptsAccum = [totals.gate_receipts.cast_unsigned()];
        imports::_seasonGateReceiptsAccum2 = [totals.gate_receipts_again.cast_unsigned()];
        imports::_seasonMatchReceiptsCount = [totals.match_receipts];
    }
}

/// The season's totals as upstream has them.
pub(crate) fn season() -> SeasonTotals {
    // SAFETY: plain reads of globals the lock's holder owns.
    unsafe {
        let [weeks_deducted] = imports::_seasonWeeksDeducted;
        let [running_costs] = imports::_seasonRunningCostsAccum;
        let [running_costs_again] = imports::_seasonRunningCostsAccum2;
        let [wages] = imports::_seasonWagesAccum;
        let [gate_receipts] = imports::_seasonGateReceiptsAccum;
        let [gate_receipts_again] = imports::_seasonGateReceiptsAccum2;
        let [match_receipts] = imports::_seasonMatchReceiptsCount;
        SeasonTotals {
            weeks_deducted,
            running_costs: running_costs.cast_signed(),
            running_costs_again: running_costs_again.cast_signed(),
            wages: wages.cast_signed(),
            gate_receipts: gate_receipts.cast_signed(),
            gate_receipts_again: gate_receipts_again.cast_signed(),
            match_receipts,
        }
    }
}

/// Upstream's `function` on the career's globals: the times a world's weekly income was charged.
pub(crate) fn call(function: CareerFn) -> u32 {
    // SAFETY: plain writes of globals the lock's holder owns, then upstream's function.
    unsafe {
        CHARGES = 0;
        match function {
            CareerFn::ClampBalance => status::ClampNewBalanceAndUpdateClubStatus(),
            CareerFn::ClearOverdraft => status::ClearOverdraftStateIfRecovered(),
            CareerFn::DeductWeeks { credit } => {
                CHARGE_CREDIT = credit;
                status::ApplyWeeklyFinancialDeductions();
            }
            CareerFn::UpdateWage { slot } => status::Career_UpdatePlayerWeeklyWageCache(slot),
            CareerFn::RemoveWage { slot } => {
                status::Career_RemovePlayerWeeklyWageAndRecalcWeeklyWages(slot);
            }
            CareerFn::CommitBalance { credit } => {
                CHARGE_CREDIT = credit;
                super::bindings::transfer_market_c::Career_CommitNewBalanceAndResetFinanceTotals();
            }
        }
        CHARGES
    }
}

/// The club records' wage facts a test sets: whether each is a world club's own extra, the B
/// team's call-up's kind (`SquadExtras_IsOwnExtra`, `BTeam_CalledKind`).
static mut WAGE_FACTS: [(bool, u8); WAGE_RECORDS] = [(false, 0); WAGE_RECORDS];

/// The club's records the wages' facts cover.
const WAGE_RECORDS: usize = 32;

/// The club's record a player's (`PlayerFile *`) is, if one of the club's or of the menus'
/// current team's copy of it.
fn club_record(player: *const c_void) -> Option<usize> {
    /// A team record's header's bytes (`sizeof(TeamFile)`).
    const HEADER: usize = 76;
    /// A player's record's bytes.
    const PLAYER: usize = 38;
    let record_in = |buffer: usize| {
        let offset = player.addr().checked_sub(buffer + HEADER)?;
        (offset % PLAYER == 0)
            .then_some(offset / PLAYER)
            .filter(|&record| record < WAGE_RECORDS)
    };
    record_in((&raw const buffers::_careerTeam).addr())
        .or_else(|| record_in((&raw const buffers::_currentTeam).addr()))
}

/// Whether a player is one of a world club's own extras (src/squad_extras.c): the test's.
///
/// # Safety
///
/// Called by upstream's wages, while the lock's holder runs them.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn SquadExtras_IsOwnExtra(player: *const c_void) -> i32 {
    if super::squad_extras::live() {
        // SAFETY: the caller's record, upstream's squads set.
        return unsafe { super::squad_extras::is_own_extra(player) };
    }
    // SAFETY: a plain read of a global the lock's holder owns.
    let facts = unsafe { WAGE_FACTS };
    club_record(player).map_or(0, |record| i32::from(facts[record].0))
}

/// A player's B team call-up's kind (src/bteam.c): the test's.
///
/// # Safety
///
/// Called by upstream's wages, while the lock's holder runs them.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn BTeam_CalledKind(player: *const c_void) -> i32 {
    if super::squad_extras::live() {
        // SAFETY: the caller's record, upstream's call-ups set.
        return unsafe { super::b_team::called_kind(player) };
    }
    // SAFETY: a plain read of a global the lock's holder owns.
    let facts = unsafe { WAGE_FACTS };
    club_record(player).map_or(0, |record| i32::from(facts[record].1))
}

/// The club records' wage facts set.
pub(crate) fn set_wage_facts(facts: [(bool, u8); WAGE_RECORDS]) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { WAGE_FACTS = facts };
}

/// Upstream's reckoning of the club's player of record `slot`: his age-adjusted form, his
/// displayed value, his value's base (`GetAgeAdjustedPlayerFormFactor`,
/// `GetDisplayedPlayerValue`, `GetAvgTeamValueBaseForCurrentPlayer`).
pub(crate) fn player_value(slot: u16) -> (i16, u16, u16) {
    /// A player's record's bytes.
    const PLAYER: usize = 38;
    // SAFETY: the club's player's record, within the club's buffer for a slot of its 32, then
    // upstream's functions on it.
    unsafe {
        let club = (&raw mut buffers::_careerTeam).cast::<u8>();
        let player = club.wrapping_add(usize::from(slot) * PLAYER);
        let form = status::GetAgeAdjustedPlayerFormFactor(player);
        let value = teams::GetDisplayedPlayerValue(player);
        let base = status::GetAvgTeamValueBaseForCurrentPlayer(super::stubs::_selTeamNumber, slot);
        (form, value, base)
    }
}

/// Upstream's career tables: the price steps' value indices, the value bases, the form
/// divisors.
pub(crate) fn tables() -> (Vec<i8>, Vec<u16>, Vec<u8>, Vec<u8>) {
    /// The form divisors' entries.
    const DIVISORS: usize = 50;
    // SAFETY: plain reads of upstream's tables, the divisors' its 50 bytes.
    unsafe {
        let divisors = std::slice::from_raw_parts(form_divisors_table(), DIVISORS).to_vec();
        let indices = bulk::_avgTeamValues;
        let bases = imports::_avgTeamValueBases;
        let deltas = bulk::_playerFormDeltaRandomTable;
        (indices.to_vec(), bases.to_vec(), divisors, deltas.to_vec())
    }
}

/// A word's bytes: the test's buffers are of words, aligned as upstream's records.
const WORD: usize = 8;

/// The other side's record of a match (a team's, `sizeof(TeamFileEx)` and more, in words).
type OtherSide = [u64; TEAM_LEN.div_ceil(WORD)];

/// `team`'s number and controls written into `record` (its first bytes and its fifth).
fn other_side(record: &mut OtherSide, (number, controls): (u16, u8)) -> *mut c_void {
    /// A team record's controls' offset (`teamControls`).
    const CONTROLS_AT: usize = 4;
    let bytes = record.as_mut_ptr().cast::<u8>();
    let [country, ordinal] = number.to_be_bytes();
    // SAFETY: within the record's words.
    unsafe {
        bytes.write(country);
        bytes.add(1).write(ordinal);
        bytes.add(CONTROLS_AT).write(controls);
    }
    bytes.cast()
}

/// Upstream's club's form after a match by its score (`UpdateCareerPlayersFormAfterMatch`, the
/// renamed upstream's) on the career's globals: the competition `competition` the working one
/// (`_diyCompetitionStart`) or another, the club the first side or the second, the sides'
/// `goals` and goals by player record, a training game or not.
pub(crate) fn form_after_match(
    (competition, working): (&[u8], bool),
    club_first: bool,
    (goals, scorers): ([u16; 2], [[u8; 32]; 2]),
    training: bool,
) {
    use super::bindings::diy_competition_c as diy;
    assert_eq!(competition.len(), COMPETITION_LEN, "a competition's bytes");
    let mut other_competition = Box::new([0u64; COMPETITION_LEN / WORD]);
    let mut other: Box<OtherSide> = Box::new([0; TEAM_LEN.div_ceil(WORD)]);
    // SAFETY: the lock's holder's globals set (the images their sizes, checked), then upstream's
    // function on them and the test's buffers.
    unsafe {
        let target = if working {
            (&raw mut diy::_diyCompetitionStart).cast::<u8>()
        } else {
            other_competition.as_mut_ptr().cast::<u8>()
        };
        target.copy_from_nonoverlapping(competition.as_ptr(), COMPETITION_LEN);
        let [first, second] = scorers;
        bulk::_team1GoalCounterByPlayer = first;
        // (the second's array upstream's 64 bytes: the club's 32 records' its first)
        bulk::_team2GoalCounterByPlayer[..second.len()].copy_from_slice(&second);
        imports::_trainingGame = [u16::from(training)];
        let club = (&raw mut buffers::_careerTeam).cast::<c_void>();
        let opponent = other_side(&mut other, (0, 0));
        let (team1, team2) = if club_first {
            (club, opponent)
        } else {
            (opponent, club)
        };
        let [goals1, goals2] = goals;
        status::upstream_UpdateCareerPlayersFormAfterMatch(
            target.cast(),
            team1.cast(),
            team2.cast(),
            goals1,
            goals2,
        );
        imports::_trainingGame = [0];
    }
}

/// Upstream's career's statistics after a match (`Career_UpdateStatsAfterMatch`, the renamed
/// upstream's) on the career's globals: the working competition `working` (its name a tour's,
/// `_aEuropeanTour`, or none), the sides, the competition's type, the packed score, aggregate,
/// shoot-out and flags, a season's game or a career's.
pub(crate) fn stats_after_match(
    (working, tour): (&[u8], bool),
    sides: StatsSides,
    (kind, played): (u16, [u16; 4]),
    season: bool,
) {
    use super::bindings::diy_competition_c as diy;
    use super::bindings::swos_amiga_strings_c as strings;
    /// The name pointer's offset in a competition's image.
    const NAME_POINTER_AT: usize = 40;
    /// The games: a season's, a career's (`GAME_TYPE_SEASON`, `GAME_TYPE_CAREER`).
    const GAMES: (u16, u16) = (3, 4);
    assert_eq!(working.len(), COMPETITION_LEN, "a competition's bytes");
    let mut first: Box<OtherSide> = Box::new([0; TEAM_LEN.div_ceil(WORD)]);
    let mut second: Box<OtherSide> = Box::new([0; TEAM_LEN.div_ceil(WORD)]);
    // SAFETY: the lock's holder's globals set (the image its size, checked; its name pointer an
    // address of upstream's strings or none), then upstream's function.
    unsafe {
        let target = (&raw mut diy::_diyCompetitionStart).cast::<u8>();
        target.copy_from_nonoverlapping(working.as_ptr(), COMPETITION_LEN);
        let name = if tour {
            (&raw mut strings::_aEuropeanTour).cast::<u8>()
        } else {
            std::ptr::null_mut()
        };
        target
            .add(NAME_POINTER_AT)
            .cast::<*mut u8>()
            .write_unaligned(name);
        let club = (&raw mut buffers::_careerTeam).cast::<c_void>();
        let (team1, team2) = match sides {
            StatsSides::ClubFirst(other) => (club, other_side(&mut second, other)),
            StatsSides::ClubSecond(other) => (other_side(&mut first, other), club),
            StatsSides::Neither([one, two]) => {
                (other_side(&mut first, one), other_side(&mut second, two))
            }
        };
        let (season_game, career_game) = GAMES;
        let game = super::stubs::_gameType;
        super::stubs::_gameType = if season { season_game } else { career_game };
        let [goals, aggregate, penalty, flags] = played;
        status::upstream_Career_UpdateStatsAfterMatch(
            team1.cast(),
            team2.cast(),
            kind,
            goals,
            aggregate,
            penalty,
            flags,
        );
        super::stubs::_gameType = game;
    }
}

/// Whether a world's gate saturates (`WorldFinance_On`, as the match's money asks it).
static mut WORLD_MONEY: bool = false;

/// The gates financial fair play counted (`Ffp_Gate`'s credits).
static GATES: std::sync::Mutex<Vec<i32>> = std::sync::Mutex::new(Vec::new());

/// Whether a world's club money is on (src/world_finance.c): upstream's while Europe 1984-85 is
/// the world played, else the test's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldFinance_On() -> i32 {
    // SAFETY: upstream's on the career's globals; a plain read of a global the lock's holder
    // owns.
    super::stubs::world_8485(
        || unsafe { world_finance_c::upstream_WorldFinance_On() },
        i32::from(unsafe { WORLD_MONEY }),
    )
}

/// A gate counted by a world's financial fair play (src/world_finance.c): upstream's while
/// Europe 1984-85 is the world played, else recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Ffp_Gate(credited: i32) {
    if super::stubs::world_8485(|| true, false) {
        // SAFETY: upstream's on its own state; a plain argument.
        unsafe { world_finance_c::upstream_Ffp_Gate(credited) };
        return;
    }
    GATES.lock().expect("the gates").push(credited);
}

/// The bytes of a competition's image (`sizeof(DIYCompetitionEx)`).
const COMPETITION_LEN: usize = 2640;

/// The bytes of a selected team's record (`sizeof(TeamFileEx)`).
pub(super) const TEAM_LEN: usize = 684;

/// The competition the match's money reads (`diyCompetitionStart`), as words for its alignment.
static mut COMPETITION: [u16; COMPETITION_LEN / 2] = [0; COMPETITION_LEN / 2];

/// The sides' records other than the career club's, as words.
static mut SIDES: [[u16; TEAM_LEN / 2]; 2] = [[0; TEAM_LEN / 2]; 2];

/// Upstream's money of a match (`UpdateCareerFinancesAfterMatch`) of `competition`, the
/// tournament's state `tournament` (`_diyFileBufferCopy`), the sides (none the career club's,
/// `&_careerTeam`), a world's gate saturating or not: its halt, the receipts' index and the
/// gate's factor after (`_ballSpeed`, `_gateReceiptsFactor`, each from `trace`), the gates
/// counted.
pub(crate) fn match_money(
    (competition, tournament): (&[u8; COMPETITION_LEN], &[u8]),
    sides: [Option<&[u8; TEAM_LEN]>; 2],
    saturates: bool,
    trace: (u16, u16),
) -> (Result<(), u16>, (u16, u16), Vec<i32>) {
    use super::bindings::swos_amiga_ptr_imports_c as pointers;
    use super::bindings::swos_data_typed_stubs_c as typed;
    // SAFETY: plain writes of globals the lock's holder owns, each image its record's size
    // (checked), then upstream's function on them.
    unsafe {
        let state = (&raw mut pointers::_diyFileBufferCopy).cast::<u8>();
        assert_eq!(
            tournament.len(),
            std::mem::size_of::<pointers::DIYTournamentState>(),
            "the tournament's state's bytes"
        );
        state.copy_from_nonoverlapping(tournament.as_ptr(), tournament.len());
        let image = (&raw mut COMPETITION).cast::<u8>();
        image.copy_from_nonoverlapping(competition.as_ptr(), COMPETITION_LEN);
        let club = (&raw mut buffers::_careerTeam).cast::<status::TeamFileEx>();
        let mut pointers = [club; 2];
        for (at, side) in sides.iter().enumerate() {
            if let Some(record) = side {
                let buffer = (&raw mut SIDES[at]).cast::<u8>();
                buffer.copy_from_nonoverlapping(record.as_ptr(), TEAM_LEN);
                pointers[at] = buffer.cast();
            }
        }
        WORLD_MONEY = saturates;
        GATES.lock().expect("the gates").clear();
        typed::_ballSpeed = trace.0;
        typed::_gateReceiptsFactor = trace.1;
        let [home, opponent] = pointers;
        let halt = super::halting(|| {
            status::UpdateCareerFinancesAfterMatch(image.cast(), home, opponent);
        });
        let gates = std::mem::take(&mut *GATES.lock().expect("the gates"));
        (halt, (typed::_ballSpeed, typed::_gateReceiptsFactor), gates)
    }
}

/// The bytes of a career's competition slot (`sizeof(CompetitionSlotBuffer)`).
const SLOT_LEN: usize = 3760;

/// A slot the searches read (not the career league's), as words for its alignment.
static mut SLOT: [u16; SLOT_LEN / 2] = [0; SLOT_LEN / 2];

/// The competition a team is searched in: a slot's image, or the working tournament's state
/// (`_diyFileBufferCopy`) and its current stage (`_diyCompetitionStart`).
pub(crate) enum SearchedBuffer<'a> {
    /// A slot's.
    Slot(&'a [u8]),
    /// The working tournament's.
    Working(&'a [u8], &'a [u8]),
}

/// The selected teams `teams` written in turn and assigned their numbers (the others cleared),
/// for the stubbed loader to give.
///
/// # Safety
///
/// The lock's holder's; the records their size (checked).
pub(super) unsafe fn set_selected(teams: &[([u8; 2], [u8; TEAM_LEN])]) {
    use super::bindings::diy_competition_c as diy;
    // SAFETY: the caller's.
    unsafe {
        let selected = (&raw mut diy::_selectedTeams).cast::<u8>();
        let count = std::mem::size_of::<diy::TeamFileEx>();
        assert_eq!(count, TEAM_LEN, "a selected team's record");
        assert!(
            teams.len() <= super::stubs::SELECTED_TEAMS,
            "the selected teams"
        );
        selected.write_bytes(0, super::stubs::SELECTED_TEAMS * TEAM_LEN);
        let mut assigned = [None; super::stubs::SELECTED_TEAMS];
        for (at, (number, record)) in teams.iter().enumerate() {
            selected
                .add(at * TEAM_LEN)
                .copy_from_nonoverlapping(record.as_ptr(), TEAM_LEN);
            assigned[at] = Some(u16::from_be_bytes(*number));
        }
        super::stubs::ASSIGNED = assigned;
    }
}

/// The selected teams `teams` written (`set_selected`), the competition `searched` set: the
/// address upstream's searches take.
///
/// # Safety
///
/// The lock's holder's; the images their records' sizes (checked).
unsafe fn set_search(
    searched: &SearchedBuffer<'_>,
    teams: &[([u8; 2], [u8; TEAM_LEN])],
) -> *mut c_void {
    use super::bindings::diy_competition_c as diy;
    // SAFETY: the caller's.
    unsafe {
        set_selected(teams);
        match searched {
            SearchedBuffer::Slot(image) => {
                assert_eq!(image.len(), SLOT_LEN, "a slot's image");
                let slot = (&raw mut SLOT).cast::<u8>();
                slot.copy_from_nonoverlapping(image.as_ptr(), SLOT_LEN);
                slot.cast()
            }
            SearchedBuffer::Working(state, stage) => {
                let working = (&raw mut diy::_diyFileBufferCopy).cast::<u8>();
                assert_eq!(state.len(), std::mem::size_of::<diy::DIYTournamentState>());
                working.copy_from_nonoverlapping(state.as_ptr(), state.len());
                let start = (&raw mut diy::_diyCompetitionStart).cast::<u8>();
                assert_eq!(stage.len(), COMPETITION_LEN, "a competition's image");
                start.copy_from_nonoverlapping(stage.as_ptr(), COMPETITION_LEN);
                working.cast()
            }
        }
    }
}

/// Upstream's place of `team` in `searched` (`FindTeamInDIY`), the selected teams `teams`, a
/// national team's manager or not, ranked (`_findTeamInDIY_SuppressSideEffectsFlag`) or not:
/// its place or its halt, then `_diyFoundTeamIndex` and `_diyCompHasGroupStage` after.
pub(crate) fn find_team(
    searched: &SearchedBuffer<'_>,
    team: u16,
    teams: &[([u8; 2], [u8; TEAM_LEN])],
    (national_selector, ranked): (bool, bool),
) -> (Result<u16, u16>, u16, u16) {
    use super::bindings::diy_competition_c as diy;
    // SAFETY: the lock's holder's globals set, then upstream's search.
    unsafe {
        let competition = set_search(searched, teams);
        super::stubs::_isNationalSelector = u16::from(national_selector);
        imports::_findTeamInDIY_SuppressSideEffectsFlag = [u16::from(ranked)];
        imports::_diyFoundTeamIndex = [0xAAAA];
        imports::_diyCompHasGroupStage = [0xAAAA];
        let mut place = 0;
        let halt = super::halting(|| {
            place = diy::FindTeamInDIY(team, competition.cast());
        });
        super::stubs::_isNationalSelector = 0;
        imports::_findTeamInDIY_SuppressSideEffectsFlag = [0];
        let [found] = imports::_diyFoundTeamIndex;
        let [group] = imports::_diyCompHasGroupStage;
        (halt.map(|()| place), found, group)
    }
}

/// Upstream's count of `searched`'s teams dearer than `team` (`GetMoreExpensiveTeamsCount`),
/// the selected teams `teams`: its count or its halt.
pub(crate) fn dearer_teams(
    searched: &SearchedBuffer<'_>,
    team: u16,
    teams: &[([u8; 2], [u8; TEAM_LEN])],
) -> Result<u16, u16> {
    use super::bindings::diy_competition_c as diy;
    // SAFETY: the lock's holder's globals set, then upstream's count.
    unsafe {
        let competition = set_search(searched, teams);
        let mut count = 0;
        super::halting(|| {
            count = diy::GetMoreExpensiveTeamsCount(team, competition.cast());
        })
        .map(|()| count)
    }
}

/// A competition record the slot pointers point at when in play (their records are not read).
static mut IN_PLAY: [u8; 2] = [0; 2];

/// Upstream's season's financials (`InitializeCareerSeasonFinancials`), the secondary, the
/// tertiary and the European slots in play or not, the selected teams `teams`: its halt, if any.
pub(crate) fn season_finances(
    in_play: [bool; 3],
    teams: &[([u8; 2], [u8; TEAM_LEN])],
) -> Result<(), u16> {
    use super::bindings::swos_data_typed_stubs_c as typed;
    // SAFETY: the lock's holder's globals set, then upstream's function.
    unsafe {
        set_selected(teams);
        let pointer = |on: bool| {
            if on {
                (&raw mut IN_PLAY).cast::<u8>()
            } else {
                std::ptr::null_mut()
            }
        };
        let [secondary, tertiary, european] = in_play;
        typed::_secondaryCompetitionPtr = pointer(secondary);
        typed::_tertiaryCompetitionPtr = pointer(tertiary);
        typed::_quaternaryCompetitionPtr = pointer(european);
        let halt = super::halting(|| status::InitializeCareerSeasonFinancials());
        typed::_secondaryCompetitionPtr = std::ptr::null_mut();
        typed::_tertiaryCompetitionPtr = std::ptr::null_mut();
        typed::_quaternaryCompetitionPtr = std::ptr::null_mut();
        halt
    }
}

/// Upstream's starting balance (`InitializeStartingBalanceForNewSeason`), the selected teams
/// `teams`: its halt, if any.
pub(crate) fn starting_balance(teams: &[([u8; 2], [u8; TEAM_LEN])]) -> Result<(), u16> {
    // SAFETY: the lock's holder's globals set, then upstream's function.
    unsafe {
        set_selected(teams);
        super::halting(|| status::InitializeStartingBalanceForNewSeason())
    }
}

/// Upstream's board's `function` (`GetBoardConfidenceScore`, `UpdateBoardConfidenceScore`,
/// `PushBoardConfidenceHistory`) on the career's globals, the selected teams `teams`: what it
/// returns, or its halt.
pub(crate) fn board(function: BoardFn, teams: &[([u8; 2], [u8; TEAM_LEN])]) -> Result<i16, u16> {
    // SAFETY: the lock's holder's globals set, then upstream's function.
    unsafe {
        set_selected(teams);
        let mut value = 0;
        super::halting(|| {
            value = match function {
                BoardFn::Score => status::GetBoardConfidenceScore(),
                BoardFn::UpdateScore => status::UpdateBoardConfidenceScore(),
                BoardFn::PushHistory => status::PushBoardConfidenceHistory(),
            };
        })
        .map(|()| value)
    }
}

/// The trophy tier a world's other confederation's tie gives (`Conti_TrophyTier`): the test's.
pub(super) static mut CONTI_TIER: i32 = -1;

/// The trophy tier of a cup of another confederation (src/conti_season.c): the test's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Conti_TrophyTier() -> i32 {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { CONTI_TIER }
}

/// The competition records the in-play pointers point at: each its id, its first byte.
static mut IN_PLAY_RECORDS: [[u8; 2]; 4] = [[0; 2]; 4];

/// Upstream's season's trophies (`UpdateBoardConfidenceModifiers`) or reputation
/// (`UpdateCareerReputationBonuses`) on the career's globals, the current, secondary, tertiary and
/// European competitions' ids (none: not in play), the other confederation's tier, the selected
/// teams `teams`: its halt, if any.
pub(crate) fn trophies(
    reputation: bool,
    (ids, tier): ([Option<u8>; 4], i32),
    teams: &[([u8; 2], [u8; TEAM_LEN])],
) -> Result<(), u16> {
    // SAFETY: the lock's holder's globals set, then upstream's function.
    unsafe {
        set_selected(teams);
        CONTI_TIER = tier;
        let halt = with_in_play(ids, || {
            if reputation {
                status::UpdateCareerReputationBonuses();
            } else {
                status::UpdateBoardConfidenceModifiers();
            }
        });
        CONTI_TIER = -1;
        halt
    }
}

/// `run` (upstream's function) with the current, secondary, tertiary and European competitions'
/// pointers at records of `ids` (none: not in play), then cleared: its halt, if any.
///
/// # Safety
///
/// The lock's holder's.
pub(super) unsafe fn with_in_play(ids: [Option<u8>; 4], run: impl FnOnce()) -> Result<(), u16> {
    use super::bindings::swos_data_typed_stubs_c as typed;
    // SAFETY: the caller's; each pointer at its record or none, then cleared.
    unsafe {
        let records = (&raw mut IN_PLAY_RECORDS).cast::<[u8; 2]>();
        let pointer = |at: usize| match ids[at] {
            Some(id) => {
                let record = records.add(at);
                (*record)[0] = id;
                record.cast::<u8>()
            }
            None => std::ptr::null_mut(),
        };
        typed::_currentCompetitionPtr = pointer(0);
        typed::_secondaryCompetitionPtr = pointer(1);
        typed::_tertiaryCompetitionPtr = pointer(2);
        typed::_quaternaryCompetitionPtr = pointer(3);
        let halt = super::halting(run);
        typed::_currentCompetitionPtr = std::ptr::null_mut();
        typed::_secondaryCompetitionPtr = std::ptr::null_mut();
        typed::_tertiaryCompetitionPtr = std::ptr::null_mut();
        typed::_quaternaryCompetitionPtr = std::ptr::null_mut();
        halt
    }
}

/// The stage titles a world's league in zones gives the club this season, a test's
/// (`WorldPlayoff_StageWins`).
static mut STAGE_WINS: i32 = 0;

/// The club's stage titles this season (src/world_playoff.c `WorldPlayoff_StageWins`): the
/// test's ([`STAGE_WINS`]).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_StageWins() -> i32 {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { STAGE_WINS }
}

/// Upstream's `call` on the season's review on the career's globals, the competitions in play of
/// `ids` (as [`with_in_play`]'s), `stage_wins` stage titles, the selected teams `teams`: what it
/// returns, if anything, and the chairman's messages shown; or its halt.
pub(crate) fn review(
    call: ReviewCall,
    (ids, stage_wins): ([Option<u8>; 4], i32),
    teams: &[([u8; 2], [u8; TEAM_LEN])],
) -> Result<(Option<u16>, Vec<u16>), u16> {
    use super::bindings::career_season_c as season;
    SHOWN.lock().expect("the messages").clear();
    // SAFETY: the lock's holder's globals set, then upstream's function, then reset.
    unsafe {
        set_selected(teams);
        STAGE_WINS = stage_wins;
        let mut answer = None;
        let halt = with_in_play(ids, || match call {
            ReviewCall::Review => season::SeasonFinished_ComputeSeasonReview(),
            ReviewCall::Opinion => season::ShowChairmanOpinionAboutTheSeason(),
            ReviewCall::NationalityCall => {
                answer = Some(season::Career_UpdateLastNationalityCall());
            }
        });
        STAGE_WINS = 0;
        let shown = std::mem::take(&mut *SHOWN.lock().expect("the messages"));
        halt.map(|()| {
            (
                answer,
                shown.into_iter().map(|(message, _)| message).collect(),
            )
        })
    }
}

/// The chairman's messages shown since the call began (`_currentMessage` at each, and the name
/// `_plNameForMessage` points at).
static SHOWN: std::sync::Mutex<Vec<(u16, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());

/// A player's name's bytes (`playerName[23]`).
const NAME_LEN: usize = 23;

/// The chairman's messages recorded cleared, no name for a message (`_plNameForMessage`: a
/// former call's left none).
pub(super) fn clear_shown() {
    SHOWN.lock().expect("the messages").clear();
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { imports::_plNameForMessage = [0] };
}

/// The chairman's messages recorded since they were cleared, taken.
pub(super) fn take_shown() -> Vec<(u16, Vec<u8>)> {
    std::mem::take(&mut *SHOWN.lock().expect("the messages"))
}

/// The chairman's message shown (src/menus.c `ShowChairmanMessage`, the view's): recorded, with
/// the name the message shows (to its 0, at most a player's name's bytes; none without one).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ShowChairmanMessage() {
    // SAFETY: plain reads of globals the lock's holder owns; the name's pointer is upstream's,
    // into a player's record of its globals, read within his name's bytes.
    let (message, name) = unsafe {
        let [message] = imports::_currentMessage;
        let [address] = imports::_plNameForMessage;
        let name: *const u8 = std::ptr::with_exposed_provenance(address);
        let name = if name.is_null() {
            Vec::new()
        } else {
            (0..NAME_LEN)
                .map(|at| name.add(at).read())
                .take_while(|&byte| byte != 0)
                .collect()
        };
        (message, name)
    };
    SHOWN.lock().expect("the messages").push((message, name));
}

/// A world's own squad numbers (src/world_baked.c `World_SquadNumbers`): the test's.
static mut SQUAD_NUMBERS: bool = false;

/// Whether the world numbers its clubs' players by their own squad numbers
/// (src/world_baked.c): the test's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_SquadNumbers() -> i32 {
    // SAFETY: a plain read of a global the lock's holder owns.
    i32::from(unsafe { SQUAD_NUMBERS })
}

/// The player of a club the career contest picks (src/squad_extras.c `SquadExtras_MarketPick`):
/// the draw of its 16 (no world's own players past them).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SquadExtras_MarketPick(_team: u16, pick: u16) -> u16 {
    pick
}

/// A world club's own player past its 16 (src/squad_extras.c `SquadExtras_Player`): none, but
/// upstream's while a test runs its computer clubs' replacements (`ffi::squad_extras`).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SquadExtras_Player(team: u16, index: u16) -> *mut c_void {
    super::squad_extras::player(team, index)
}

/// The files a test gives upstream's loads (`LoadFileEx`): each its name and its bytes.
static FILES: std::sync::Mutex<Vec<(String, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());

/// The files a test gives upstream's loads set (none: every load unreachable).
pub(crate) fn set_files(files: Vec<(String, Vec<u8>)>) {
    *FILES.lock().expect("the files") = files;
}

/// A file loaded (src/file.c `LoadFileEx`): one the test gives, its bytes into `dest`, its size
/// into `size`; no other is reached here (the tests' transfer pool set loaded).
///
/// # Safety
///
/// `name` a C string, `dest` room for the file's bytes, `size` a word: upstream's.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn LoadFileEx(
    name: *mut u8,
    dest: *mut u8,
    size: *mut u32,
) -> i16 {
    // SAFETY: the caller's.
    let name = unsafe { CStr::from_ptr(name.cast()) }
        .to_string_lossy()
        .into_owned();
    let files = FILES.lock().expect("the files");
    let (_, bytes) = files
        .iter()
        .find(|(file, _)| *file == name)
        .unwrap_or_else(|| unreachable!("a file {name} no test gives"));
    // SAFETY: the caller's room and word.
    unsafe {
        dest.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        size.write(u32::try_from(bytes.len()).expect("a file's size"));
    }
    0
}

/// Whether a data file exists (src/data_path.c `swos_data_exists`: a world's own transfer pool's
/// file, say): whether the test gives it ([`LoadFileEx`]'s files).
///
/// # Safety
///
/// `rel` is a C string: upstream's.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn swos_data_exists(rel: *const std::ffi::c_char) -> i32 {
    // SAFETY: the caller's.
    let rel = unsafe { CStr::from_ptr(rel) }.to_string_lossy();
    let files = FILES.lock().expect("the files");
    i32::from(files.iter().any(|(file, _)| *file == rel))
}

/// The current world's tag (src/world.c `World_Tag`): the world played's
/// ([`super::stubs::World_Current`]; its save writes it, its own files' paths name it).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_Tag() -> *const std::ffi::c_char {
    let world = usize::try_from(super::stubs::World_Current()).expect("a world's number");
    super::save::WORLD_TAGS
        .get(world)
        .expect("one of upstream's worlds")
        .as_ptr()
}

/// The records told left since the call began (`SquadExtras_OwnLeaving`).
static LEAVING: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());

/// One of the career club's players leaving it (src/squad_extras.c `SquadExtras_OwnLeaving`: a
/// world club's own players past its 16 listed as gone): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SquadExtras_OwnLeaving(slot: u16) {
    if super::squad_extras::live() {
        super::squad_extras::own_leaving(slot);
        return;
    }
    LEAVING.lock().expect("the records").push(slot);
}

/// Upstream's `call` moving the club's players on the career's globals, the world's own squad
/// numbers `squad_numbers`: the messages shown and the records told left, or its halt.
pub(crate) fn roster(call: RosterCall, squad_numbers: bool) -> Result<RosterOutcome, u16> {
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        SQUAD_NUMBERS = squad_numbers;
        imports::_plNameForMessage = [0];
    }
    SHOWN.lock().expect("the messages").clear();
    LEAVING.lock().expect("the records").clear();
    let mut answer = None;
    // SAFETY: upstream's functions on the career's globals the lock's holder owns; a team's
    // record by its place among the selected teams the test set.
    let halt = super::halting(|| unsafe {
        match call {
            RosterCall::LeavingComing => status::CheckPlayersLeavingComing(),
            RosterCall::AddTrialPlayer => {
                status::AddTrialPlayer();
            }
            RosterCall::AddTrialPlayerAt(position) => {
                status::TrainingMatch_AddTrialPlayerAtPosition(position);
            }
            RosterCall::Remove(slot) => teams::RemovePlayerFromTeam(slot),
            RosterCall::PickContestPlayer => {
                super::bindings::transfer_market_c::AddCareerTeamPlayer();
            }
            RosterCall::AddMatchTrialist(position) => {
                super::bindings::transfer_market_c::TrainingMatch_AddTrialPlayerToSelectedTeam(
                    position,
                );
            }
            RosterCall::Adjust {
                mode,
                bench,
                team,
                training,
            } => {
                use super::bindings::diy_competition_c as diy;
                let record = match team {
                    0 => (&raw mut buffers::_careerTeam).cast::<u8>(),
                    1 => (&raw mut buffers::_currentTeam).cast::<u8>(),
                    selected => (&raw mut diy::_selectedTeams)
                        .cast::<u8>()
                        .add(usize::from(selected - 2) * TEAM_LEN),
                };
                imports::_trainingGame = [u16::from(training)];
                super::bindings::transfer_market_c::TrainingMatch_AdjustSelectedTeamRosterForTrialists(
                    mode.cast_unsigned(),
                    bench,
                    record.cast(),
                );
                imports::_trainingGame = [0];
            }
            RosterCall::NewPlayerPlace => {
                answer = Some(super::bindings::transfer_market_c::Career_NewPlayerSquadPos());
            }
            RosterCall::TryAddTrialPlayerAt(position) => {
                super::bindings::training_match_c::TrainingMatch_TryAddTrialPlayerAtPosition(
                    position,
                );
            }
            RosterCall::UseMatchTeam => {
                super::bindings::training_match_c::TrainingMatch_ApplyUseMatchTeamAndSwapSubs();
            }
            RosterCall::SeasonTrialists => {
                super::bindings::training_match_c::TrainingMatch_AddTrialPlayersForNewSeason();
            }
            RosterCall::EmptyNationalSquad => {
                super::bindings::career_teams_c::Career_InitInternationalSquadAndLookupTablesForNewSeason(
                    std::ptr::null_mut(),
                );
            }
            RosterCall::SaveLastMatch => {
                super::bindings::training_match_c::TrainingMatch_SaveLastMatchState();
            }
            RosterCall::RestoreLastMatch => {
                super::bindings::training_match_c::TrainingMatch_RestoreLastMatchState();
            }
            RosterCall::RestoreTeamSelection => {
                super::bindings::training_match_c::TrainingMatch_RestoreSavedTeamSelectionState();
            }
            RosterCall::BuildTrainingTeam(training) => {
                imports::_trainingGame = [u16::from(training)];
                super::bindings::training_match_c::TrainingMatch_BuildCurrentTeamFromCareerTeam();
                imports::_trainingGame = [0];
            }
            RosterCall::PlayTraining => {
                super::bindings::training_match_c::PlayTrainingGame();
            }
            RosterCall::TeamChanged => {
                answer =
                    Some(super::bindings::training_match_c::CheckIfTeamIsChanged().cast_unsigned());
            }
        }
    });
    // SAFETY: as above.
    unsafe {
        SQUAD_NUMBERS = false;
        imports::_trainingGame = [0];
    }
    halt.map(|()| RosterOutcome {
        shown: std::mem::take(&mut *SHOWN.lock().expect("the messages")),
        leaving: std::mem::take(&mut *LEAVING.lock().expect("the records")),
        answer,
    })
}

/// Upstream's chairman (`MaybeSackManagerAfterSeasonReview` when `sack`, else
/// `UpdateCareerChairmanWarningsAfterMatch`) on the career's globals, the secondary and tertiary
/// slots in play or not, the game's tick, the selected teams `teams`: the messages shown, or its
/// halt.
pub(crate) fn chairman(
    sack: bool,
    (others, tick): ([bool; 2], u16),
    teams: &[([u8; 2], [u8; TEAM_LEN])],
) -> Result<Vec<u16>, u16> {
    let halt = in_play((others, tick), teams, || {
        // SAFETY: upstream's functions on the career's globals the lock's holder owns.
        unsafe {
            if sack {
                status::MaybeSackManagerAfterSeasonReview();
            } else {
                status::UpdateCareerChairmanWarningsAfterMatch();
            }
        }
    });
    halt.map(|outcome| {
        outcome
            .shown
            .into_iter()
            .map(|(message, _)| message)
            .collect()
    })
}

/// `run` (upstream's function) with the selected teams `teams` written (`set_selected`), the
/// secondary and tertiary slots in play or not (a career in lockstep: its own teams and
/// pointers, `match_day::pointers_kept`), the game's tick, no name for a message: the messages
/// shown and the records told left, or its halt.
fn in_play(
    (others, tick): ([bool; 2], u16),
    teams: &[([u8; 2], [u8; TEAM_LEN])],
    run: impl FnOnce(),
) -> Result<RosterOutcome, u16> {
    use super::bindings::swos_data_typed_stubs_c as typed;
    // A career in lockstep: its selected teams and competitions' pointers upstream's own.
    let live = super::match_day::pointers_kept();
    // SAFETY: the lock's holder's globals set, then upstream's function, then the pointers
    // cleared.
    unsafe {
        if !live {
            set_selected(teams);
            let records = (&raw mut IN_PLAY_RECORDS).cast::<[u8; 2]>();
            let [secondary, tertiary] = others;
            typed::_secondaryCompetitionPtr = if secondary {
                records.add(1).cast()
            } else {
                std::ptr::null_mut()
            };
            typed::_tertiaryCompetitionPtr = if tertiary {
                records.add(2).cast()
            } else {
                std::ptr::null_mut()
            };
        }
        imports::_currentGameTick = [tick];
        imports::_plNameForMessage = [0];
        SHOWN.lock().expect("the messages").clear();
        LEAVING.lock().expect("the records").clear();
        let halt = super::halting(run);
        if !live {
            typed::_secondaryCompetitionPtr = std::ptr::null_mut();
            typed::_tertiaryCompetitionPtr = std::ptr::null_mut();
        }
        halt.map(|()| RosterOutcome {
            shown: std::mem::take(&mut *SHOWN.lock().expect("the messages")),
            leaving: std::mem::take(&mut *LEAVING.lock().expect("the records")),
            answer: None,
        })
    }
}

/// Upstream's career after a match (`UpdateCareerAfterMatch`) on the career's globals, as
/// [`in_play`] sets them, the world's own squad numbers `squad_numbers`.
pub(crate) fn after_match(
    (others, tick): ([bool; 2], u16),
    teams: &[([u8; 2], [u8; TEAM_LEN])],
    squad_numbers: bool,
) -> Result<RosterOutcome, u16> {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { SQUAD_NUMBERS = squad_numbers };
    // SAFETY: upstream's function on the career's globals the lock's holder owns.
    let outcome = in_play((others, tick), teams, || unsafe {
        status::UpdateCareerAfterMatch();
    });
    // SAFETY: as above.
    unsafe { SQUAD_NUMBERS = false };
    outcome
}

/// Upstream's squad's `function` on the career's globals, the current and the secondary
/// competitions' ids (none: not in play), a simulated match's statuses applying (the oracle's
/// stub of `ShouldApplyRandomPlayerStatusAfterSim`): what it returns (a major tournament's slot:
/// 1 the league's, 2 the secondary, 0 none), or its halt.
pub(crate) fn squad(function: SquadFn, ids: [Option<u8>; 2], statuses: bool) -> Result<u32, u16> {
    use super::bindings::swos_competition_slots_c as slots;
    use super::bindings::swos_data_typed_stubs_c as typed;
    // SAFETY: the lock's holder's globals set, then upstream's function.
    unsafe {
        let records = (&raw mut IN_PLAY_RECORDS).cast::<[u8; 2]>();
        let pointer = |at: usize| match ids[at] {
            Some(id) => {
                let record = records.add(at);
                (*record)[0] = id;
                record.cast::<u8>()
            }
            None => std::ptr::null_mut(),
        };
        typed::_currentCompetitionPtr = pointer(0);
        typed::_secondaryCompetitionPtr = pointer(1);
        super::stubs::_gameType = CAREER_GAME;
        super::stubs::STATUSES_APPLY = statuses;
        let mut value = 0;
        let halt = super::halting(|| {
            value = match function {
                SquadFn::Major => {
                    let mut context: *mut u8 = std::ptr::null_mut();
                    let major = status::IsMajorInternationalTournament(&raw mut context);
                    let primary = (&raw mut slots::_primaryCompetitionBuf).cast::<u8>();
                    let secondary = (&raw mut slots::_competitionContextBuf).cast::<u8>();
                    match (major, context) {
                        (0, _) => 0,
                        (_, at) if at == primary => 1,
                        (_, at) if at == secondary => 2,
                        (_, _) => u32::MAX,
                    }
                }
                SquadFn::RandomStatus => u32::from(status::IsMajorTournamentAllowingRandomStatus()),
                SquadFn::SquadChanges => u32::from(status::IsMajorTournamentAllowingSquadChanges()),
                SquadFn::SquadChangesOutside => {
                    u32::from(status::IsTournamentAllowingSquadChangesIfNotCareer())
                }
                SquadFn::SetsUpPlayers => u32::from(status::ShouldSetupPlayers()),
                SquadFn::BuildUnavailable => {
                    status::BuildCareerTeamUnavailablePlayerList();
                    0
                }
                SquadFn::ClearBuckets => {
                    status::ClearCareerMatchPlayerStatusBucket();
                    0
                }
            };
        });
        typed::_currentCompetitionPtr = std::ptr::null_mut();
        typed::_secondaryCompetitionPtr = std::ptr::null_mut();
        super::stubs::_gameType = 0;
        super::stubs::STATUSES_APPLY = true;
        halt.map(|()| value)
    }
}

/// The career's game type (`GAME_TYPE_CAREER`).
pub(super) const CAREER_GAME: u16 = 4;

/// Upstream's form after a match on the career's globals: of the club's player of record `slot`
/// (`Career_UpdateSinglePlayerPostMatchStats`), or, `stand_ins` given, of its line-up's eleven
/// (`Career_ApplyPostMatchPlayerStatModsIfCareerTeam`, the club the team, or another team when
/// `club` is not); its halt, if any.
pub(crate) fn form(slot: u16, stand_ins: Option<[u8; 32]>, club: bool) -> Result<(), u16> {
    /// A player's record's bytes.
    const PLAYER: usize = 38;
    // SAFETY: the lock's holder's globals set, then upstream's function on the club's records.
    unsafe {
        super::stubs::CAREER_FORM = true;
        let team = (&raw mut buffers::_careerTeam).cast::<u8>();
        let halt = super::halting(|| match stand_ins {
            Some(mut stand_ins) => {
                let team = if club {
                    team
                } else {
                    (&raw mut SIDES[0]).cast::<u8>()
                };
                super::stubs::Career_ApplyPostMatchPlayerStatModsIfCareerTeam(
                    team,
                    stand_ins.as_mut_ptr(),
                );
            }
            None => {
                let player = team.wrapping_add(usize::from(slot) * PLAYER);
                super::stubs::Career_UpdateSinglePlayerPostMatchStats(player);
            }
        });
        super::stubs::CAREER_FORM = false;
        halt
    }
}

/// The career's markets' records, as the oracle sets and reads them.
pub(crate) type MarketRecords = (
    Vec<[u8; MARKET_LEN]>,
    [[u8; OFFER_LEN]; OFFERS],
    Vec<[u8; JOB_LEN]>,
    Vec<[u8; JOB_LEN]>,
    Vec<[u8; POOL_LEN]>,
);

/// A transfer pool's record's bytes (`sizeof(PoolPlayer)`), the pool's records
/// (`POOLPLAYER_COUNT`).
pub(crate) const POOL_LEN: usize = 58;

/// See [`POOL_LEN`].
pub(crate) const POOL_RECORDS: usize = 900;

/// A foreign market player's record's bytes.
pub(crate) const MARKET_LEN: usize = 42;

/// A transfer offer's record's bytes, and the offers.
pub(crate) const OFFER_LEN: usize = 14;

/// See [`OFFER_LEN`].
pub(crate) const OFFERS: usize = 5;

/// A job offer's record's bytes.
pub(crate) const JOB_LEN: usize = 26;

/// The foreign market's pool's records (`CAREER_MAX_FOREIGN_POOL`).
const POOL_CAPACITY: usize = 50_000;

/// A job offers' queue's records (`CAREER_MAX_JOB_OFFERS`).
const JOB_CAPACITY: usize = 20;

/// The lengths the last markets set: the pool's, the new job offers', the job offers'.
static MARKET_LENGTHS: std::sync::Mutex<(usize, usize, usize)> = std::sync::Mutex::new((0, 0, 0));

/// The career's markets set: the foreign market's pool's first records (the rest cleared), the
/// transfer offers, the job offers' queues' first records (the rest cleared).
pub(crate) fn set_markets(markets: &MarketRecords) {
    use super::bindings::career_foreign_market_c as foreign;
    use super::bindings::career_transfer_market_c as market;
    let (pool, offers, new_jobs, jobs, transfer_pool) = markets;
    set_transfer_pool(transfer_pool);
    assert!(pool.len() <= POOL_CAPACITY, "the pool's records");
    // SAFETY: plain writes of globals the lock's holder owns, each within its array (checked).
    unsafe {
        let pool_at = (&raw mut foreign::_careerForeignMarketPlayers).cast::<u8>();
        pool_at.write_bytes(0, POOL_CAPACITY * MARKET_LEN);
        for (at, record) in pool.iter().enumerate() {
            pool_at
                .add(at * MARKET_LEN)
                .copy_from_nonoverlapping(record.as_ptr(), MARKET_LEN);
        }
        let offers_at = (&raw mut market::_transferOfferTable).cast::<u8>();
        for (at, record) in offers.iter().enumerate() {
            offers_at
                .add(at * OFFER_LEN)
                .copy_from_nonoverlapping(record.as_ptr(), OFFER_LEN);
        }
        let queues = [
            ((&raw mut market::_newJobOffers).cast::<u8>(), new_jobs),
            ((&raw mut market::_jobOffers).cast::<u8>(), jobs),
        ];
        for (queue, records) in queues {
            assert!(
                records.len() <= JOB_CAPACITY,
                "a job offers' queue's records"
            );
            queue.write_bytes(0, JOB_CAPACITY * JOB_LEN);
            for (at, record) in records.iter().enumerate() {
                queue
                    .add(at * JOB_LEN)
                    .copy_from_nonoverlapping(record.as_ptr(), JOB_LEN);
            }
        }
    }
    *MARKET_LENGTHS.lock().expect("the lengths") = (pool.len(), new_jobs.len(), jobs.len());
}

/// The transfer pool set: none, not loaded (`_poolplyrLoaded` 0, its buffer the sound's left);
/// else its 900 records into its buffer (`_poolplyrDatBuffer`, `_sfxInsBankBacking`), loaded.
fn set_transfer_pool(records: &[[u8; POOL_LEN]]) {
    use super::bindings::swos_data_typed_stubs_c as typed;
    use super::bindings::swos_globals_c as globals;
    assert!(
        records.is_empty() || records.len() == POOL_RECORDS,
        "the transfer pool's records"
    );
    // SAFETY: plain writes of globals the lock's holder owns, the records within the buffer.
    unsafe {
        typed::_poolplyrLoaded = u16::from(!records.is_empty());
        let buffer = (&raw mut globals::_sfxInsBankBacking).cast::<u8>();
        for (at, record) in records.iter().enumerate() {
            buffer
                .add(at * POOL_LEN)
                .copy_from_nonoverlapping(record.as_ptr(), POOL_LEN);
        }
    }
}

/// Upstream's `call` filling or updating the career's markets, a season's game or a career's:
/// the pool's record found (`FindPool`, by its address), else none; or its halt.
pub(crate) fn market_fill(call: FillCall, season: bool) -> Result<Option<usize>, u16> {
    use super::bindings::swos_globals_c as globals;
    use super::bindings::transfer_market_c as market;
    /// The games: a season's, a career's (`GAME_TYPE_SEASON`, `GAME_TYPE_CAREER`).
    const GAMES: (u16, u16) = (3, 4);
    let (season_game, career_game) = GAMES;
    // SAFETY: the lock's holder's globals set, then upstream's function on them; the pool's
    // record's address read against its buffer's.
    unsafe {
        let game = super::stubs::_gameType;
        super::stubs::_gameType = if season { season_game } else { career_game };
        let mut found = None;
        let halt = super::halting(|| match call {
            FillCall::FillHome => market::FillCareerTeamPlayers(),
            FillCall::UpdateHome => market::UpdateHomeMarketPlayers(),
            FillCall::LoadPool => market::LoadPoolplyrDat(),
            FillCall::FindPool(team, player) => {
                let record = market::FindPoolplyrDatPlayer(team, u16::from(player));
                let buffer = (&raw const globals::_sfxInsBankBacking).addr();
                found = (!record.is_null()).then(|| (record.addr() - buffer) / POOL_LEN);
            }
            FillCall::AddForeign => market::AddRandomForeignMarketPlayer(),
            FillCall::FillForeign => market::FillForeignMarketPlayers(),
            FillCall::UpdateForeign => market::UpdateForeignMarketPlayers(),
        });
        super::stubs::_gameType = game;
        halt.map(|()| found)
    }
}

/// Upstream's `call` on the career pool, a season's game or a career's: the record patched, if
/// patched; or its halt.
pub(crate) fn pool(call: PoolCall, season: bool) -> Result<Option<Box<[u8; POOL_TEAM_LEN]>>, u16> {
    use super::bindings::transfer_market_c as market;
    /// The games: a season's, a career's (`GAME_TYPE_SEASON`, `GAME_TYPE_CAREER`).
    const GAMES: (u16, u16) = (3, 4);
    /// A team record's header's bytes (`sizeof(TeamFile)`): what a player's pointer is taken
    /// past (`&playerFile[2]`).
    const HEADER: usize = 76;
    let (season_game, career_game) = GAMES;
    // SAFETY: the lock's holder's globals set, then upstream's function on them; a player's
    // record read from its buffer past the header, a team's patched in its own; the static's
    // address is `lacksCareerChanges`' (`int32_t(const TeamFileEx *)`).
    unsafe {
        let game = super::stubs::_gameType;
        super::stubs::_gameType = if season { season_game } else { career_game };
        let mut patched = None;
        let halt = super::halting(|| match &call {
            PoolCall::Add(team, ordinal, player) => {
                let mut buffer = [0u8; HEADER + POOL_PLAYER_LEN];
                buffer[HEADER..].copy_from_slice(player);
                market::AddCareerPoolPlayer(*team, u16::from(*ordinal), buffer.as_mut_ptr().cast());
            }
            PoolCall::Patch(record) => {
                let mut record = record.clone();
                market::Career_PatchTeamWithForeignMarketPlayers(record.as_mut_ptr().cast());
                patched = Some(record);
            }
            PoolCall::Pooled(record) => {
                let lacks: unsafe extern "C" fn(*const u8) -> i32 =
                    std::mem::transmute(lacks_changes());
                let mut record = record.clone();
                if lacks(record.as_ptr()) != 0 {
                    market::Career_PatchTeamWithForeignMarketPlayers(record.as_mut_ptr().cast());
                }
                patched = Some(record);
            }
            PoolCall::ApplyAll => market::Career_ApplyForeignMarketPlayersToSelectedTeams(),
            PoolCall::ApplySettled => {
                market::Career_ApplyPendingForeignMarketPlayersToSelectedTeams();
            }
            PoolCall::ApplyPending(lo, hi) => market::DIY_AdvanceFixtureIndex(*lo, *hi),
        });
        super::stubs::_gameType = game;
        halt.map(|()| patched)
    }
}

/// Upstream's `call` on the clubs' offers or the transfer list (the career's held teams
/// upstream's `GetTeamPointer`'s, rule A's world or 96/97, a training game or not): what it
/// returns, if anything; or its halt.
pub(crate) fn offers(
    call: OfferCall,
    (rule_a, training): (bool, bool),
) -> Result<Option<i16>, u16> {
    use super::bindings::transfer_market_c as market;
    // SAFETY: the lock's holder's globals set, then upstream's function on them, then reset.
    unsafe {
        super::stubs::CAREER_TEAMS = true;
        super::stubs::WORLD = if rule_a {
            super::stubs::WORLD_2627
        } else {
            super::stubs::WORLD_9697
        };
        imports::_trainingGame = [u16::from(training)];
        let mut answer = None;
        let halt = super::halting(|| match call {
            OfferCall::CountDown => market::ProcessOfferExpiryCountdown(),
            OfferCall::Update => market::UpdateAndExpireTransferOffers(),
            OfferCall::Generate => market::GenerateRandomTransferOffers(),
            OfferCall::Create(slot) => market::CreateRandomTransferOfferForPlayer(slot),
            OfferCall::HasUnseen => answer = Some(market::CheckForTransferOffers()),
            OfferCall::FindListed(slot) => answer = Some(market::FindPlayerOnTransferMarket(slot)),
            OfferCall::AddListed(slot) => market::AddPlayerToTransferMarket(slot),
        });
        super::stubs::CAREER_TEAMS = false;
        super::stubs::WORLD = super::stubs::WORLD_9697;
        imports::_trainingGame = [0];
        halt.map(|()| answer)
    }
}

/// Upstream's weighing of the club's bid (`EvaluateTransferOfferNegotiation`) on the career's
/// globals and held teams: what the selling club says (none when the call leaves it), the
/// chairman's messages shown; or its halt.
pub(crate) fn bid(bid: BidOrdinals) -> Result<(Option<i16>, Vec<u16>), u16> {
    use super::bindings::swos_globals_c as globals;
    use super::bindings::transfer_market_c as market;
    /// What the verdict holds before the call: none of upstream's.
    const UNSET: u16 = 0x7FFF;
    let BidOrdinals {
        seller,
        primary,
        second,
        swap,
        extra,
        amount,
    } = bid;
    // SAFETY: the lock's holder's globals set, then upstream's function on them, then reset.
    unsafe {
        let ordinals = &raw mut globals::_offerOrdinals;
        (*ordinals).teamOffering = seller;
        (*ordinals).offerPrimaryPlayerOrdinal = primary;
        (*ordinals).numExtraPlayersWanted = second;
        (*ordinals).offerSwapPlayerOrdinal = swap;
        (*ordinals).offerExtraPlayerOrdinal = extra;
        (*ordinals).offerAmount = amount;
        imports::_teamWillingToSellOrExchange = [UNSET];
        super::stubs::CAREER_TEAMS = true;
        SHOWN.lock().expect("the messages").clear();
        let halt = super::halting(|| {
            market::EvaluateTransferOfferNegotiation();
        });
        super::stubs::CAREER_TEAMS = false;
        let [willing] = imports::_teamWillingToSellOrExchange;
        let shown = std::mem::take(&mut *SHOWN.lock().expect("the messages"));
        halt.map(|()| {
            (
                (willing != UNSET).then_some(willing.cast_signed()),
                shown.into_iter().map(|(message, _)| message).collect(),
            )
        })
    }
}

/// Whether upstream holds a club of `country` in division `league` outside its country's
/// league (`Team_IsOutsideLeague`, on a team record of them).
pub(crate) fn outside_league(country: u8, league: u8) -> bool {
    /// A team record's division's offset.
    const LEAGUE_AT: usize = 25;
    let mut record: Box<[u64; TEAM_LEN.div_ceil(WORD)]> = Box::new([0; TEAM_LEN.div_ceil(WORD)]);
    let bytes = record.as_mut_ptr().cast::<u8>();
    // SAFETY: writes within the record's words, then upstream's function reading it.
    unsafe {
        bytes.write(country);
        bytes.add(LEAGUE_AT).write(league);
        teams::Team_IsOutsideLeague(bytes.cast()) != 0
    }
}

/// The transfer pool as upstream holds it: its 900 records when loaded, else none.
fn transfer_pool() -> Vec<[u8; POOL_LEN]> {
    use super::bindings::swos_data_typed_stubs_c as typed;
    use super::bindings::swos_globals_c as globals;
    // SAFETY: plain reads of globals the lock's holder owns, within the buffer.
    unsafe {
        if typed::_poolplyrLoaded == 0 {
            return Vec::new();
        }
        let buffer = (&raw const globals::_sfxInsBankBacking).cast::<u8>();
        (0..POOL_RECORDS)
            .map(|at| {
                std::slice::from_raw_parts(buffer.add(at * POOL_LEN), POOL_LEN)
                    .try_into()
                    .expect("a record")
            })
            .collect()
    }
}

/// The career's markets as upstream has them, as many records as the last set.
pub(crate) fn markets() -> MarketRecords {
    use super::bindings::career_foreign_market_c as foreign;
    use super::bindings::career_transfer_market_c as market;
    let (pool_len, new_len, jobs_len) = *MARKET_LENGTHS.lock().expect("the lengths");
    // SAFETY: plain reads of globals the lock's holder owns, within their arrays.
    unsafe {
        let record = |base: *const u8, at: usize, len: usize| {
            std::slice::from_raw_parts(base.add(at * len), len)
        };
        let pool_at = (&raw const foreign::_careerForeignMarketPlayers).cast::<u8>();
        let pool = (0..pool_len)
            .map(|at| {
                record(pool_at, at, MARKET_LEN)
                    .try_into()
                    .expect("a record")
            })
            .collect();
        let offers_at = (&raw const market::_transferOfferTable).cast::<u8>();
        let offers = std::array::from_fn(|at| {
            record(offers_at, at, OFFER_LEN)
                .try_into()
                .expect("a record")
        });
        let new_at = (&raw const market::_newJobOffers).cast::<u8>();
        let jobs_at = (&raw const market::_jobOffers).cast::<u8>();
        let new_jobs = (0..new_len)
            .map(|at| record(new_at, at, JOB_LEN).try_into().expect("a record"))
            .collect();
        let jobs = (0..jobs_len)
            .map(|at| record(jobs_at, at, JOB_LEN).try_into().expect("a record"))
            .collect();
        (pool, offers, new_jobs, jobs, transfer_pool())
    }
}

/// Upstream's transfer market's list's `function` on the career's globals: what it returns, or its
/// halt.
pub(crate) fn market(function: MarketFn) -> Result<u32, u16> {
    use super::bindings::transfer_market_c as market;
    let mut value = 0;
    // SAFETY: upstream's function on the career's globals the lock's holder owns.
    super::halting(|| unsafe {
        value = match function {
            MarketFn::PoolSlots => u32::from(market::GetRemainingTransferPoolSlots()),
            MarketFn::SwapSlots => u32::from(market::GetRemainingOfferSwapSlots()),
            MarketFn::RemoveOffer(index) => {
                market::RemoveTransferOfferAtIndex(index);
                0
            }
            MarketFn::Prune => {
                market::PrunePlayerOffersAgainstRosterLimits();
                0
            }
            MarketFn::Find {
                contest,
                team,
                ordinal,
            } => {
                let index = if contest {
                    market::IsPlayerInCareerContest(team, ordinal)
                } else {
                    market::FindForeignMarketPlayer(team, ordinal)
                };
                u32::from(index.cast_unsigned())
            }
            MarketFn::Add {
                contest,
                team,
                ordinal,
            } => u32::from(if contest {
                market::AddPlayerToCareerContest(team, ordinal)
            } else {
                market::AddForeignMarketPlayer(team, ordinal)
            }),
            MarketFn::Remove {
                contest,
                team,
                ordinal,
            } => {
                if contest {
                    market::RemovePlayerFromCareerContest(team, ordinal);
                } else {
                    market::RemoveForeignMarketPlayer(team, ordinal);
                }
                0
            }
            MarketFn::InEither(team, ordinal) => {
                u32::from(market::FindPlayerInCareerOrForeignMarket(team, ordinal))
            }
            MarketFn::RemoveFromOffers(team, ordinal) => {
                market::RemovePlayerFromTransferOffers(team, ordinal);
                0
            }
        };
    })
    .map(|()| value)
}

/// The career's other teams' records, as the oracle sets and reads them: the selected teams, the
/// transfer market's, the current team, the team file loaded (its number and records; none when
/// none is, or it is marked stale).
pub(crate) type TeamRecords = (
    Vec<[u8; TEAM_LEN]>,
    Vec<[u8; TEAM_LEN]>,
    [u8; CLUB_RECORD],
    Option<(u8, Vec<[u8; TEAM_LEN]>)>,
);

/// No team file loaded's number (`_lastLoadedExtNumber`'s 255).
const NO_FILE_LOADED: u8 = 0xFF;

/// The team file loaded set (`_teamFileBuffer`'s count word and records, `_lastLoadedExtNumber`,
/// `_teamsLoaded`); none, none loaded.
fn set_file(file: Option<&(u8, Vec<[u8; TEAM_LEN]>)>) {
    use super::bindings::swos_data_typed_stubs_c as typed;
    use super::stubs::{COUNT_WORD, TEAM_FILE_TEAMS};
    // SAFETY: plain writes of globals the lock's holder owns, within the buffer (checked).
    unsafe {
        let buffer = (&raw mut super::stubs::_teamFileBuffer)
            .as_mut()
            .expect("a global");
        buffer.fill(0);
        match file {
            Some((number, records)) => {
                assert!(records.len() <= TEAM_FILE_TEAMS, "a file's records");
                let count = u16::try_from(records.len()).expect("a file's records");
                buffer[..COUNT_WORD].copy_from_slice(&count.to_ne_bytes());
                for (at, record) in records.iter().enumerate() {
                    let start = COUNT_WORD + at * TEAM_LEN;
                    buffer[start..start + TEAM_LEN].copy_from_slice(record);
                }
                typed::_lastLoadedExtNumber = *number;
                typed::_teamsLoaded = 1;
            }
            None => {
                typed::_lastLoadedExtNumber = NO_FILE_LOADED;
                typed::_teamsLoaded = 0;
            }
        }
    }
}

/// The team file loaded as upstream has it: none when none is or it is marked stale.
fn file() -> Option<(u8, Vec<[u8; TEAM_LEN]>)> {
    use super::bindings::swos_data_typed_stubs_c as typed;
    use super::stubs::{COUNT_WORD, TEAM_FILE_TEAMS};
    // SAFETY: plain reads of globals the lock's holder owns, within the buffer.
    unsafe {
        let number = typed::_lastLoadedExtNumber;
        if typed::_teamsLoaded == 0 || number == NO_FILE_LOADED {
            return None;
        }
        let buffer = (&raw const super::stubs::_teamFileBuffer)
            .as_ref()
            .expect("a global");
        let count = usize::from(u16::from_ne_bytes([buffer[0], buffer[1]]));
        let records = (0..count.min(TEAM_FILE_TEAMS))
            .map(|at| {
                let start = COUNT_WORD + at * TEAM_LEN;
                buffer[start..start + TEAM_LEN]
                    .try_into()
                    .expect("a record")
            })
            .collect();
        Some((number, records))
    }
}

/// The world's team files a test sets, and each file's first global number (by file number):
/// what upstream's loader reads (`DataJson_LoadTeamFileForCountry`, `World_GlobalBase`, the
/// oracle's stubs).
pub(crate) fn set_world_files(files: Vec<(u8, Vec<[u8; TEAM_LEN]>)>, bases: Vec<u16>) {
    *super::stubs::WORLD_FILES.lock().expect("the files") = files;
    *super::stubs::FILE_BASES.lock().expect("the bases") = bases;
}

/// The players past their team's 16 bought, the players sold to the club, as the stubs heard
/// them (`SquadExtras_Bought`, `CpuRepl_AfterSale`).
static WORLD_SALES: std::sync::Mutex<(Vec<TeamPlayer>, Vec<TeamPlayer>)> =
    std::sync::Mutex::new((Vec::new(), Vec::new()));

/// A team's number and one of its players.
type TeamPlayer = (u16, u16);

/// A team's players past its 16 (a world's own extras: none here).
const TEAM_PLAYERS: u16 = 16;

/// A player bought from team `team`'s record `index` (src/squad_extras.c `SquadExtras_Bought`, a
/// world without its squads): one past the team's 16 heard and taken for gone.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SquadExtras_Bought(team: u16, index: u16, _name: *const i8) -> i32 {
    if index < TEAM_PLAYERS {
        return 0;
    }
    WORLD_SALES.lock().expect("the sales").0.push((team, index));
    1
}

/// Team `team`'s player `slot` sold to the club (src/cpu_repl.c `CpuRepl_AfterSale`, a world
/// without its option): heard, none taken from its squad.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CpuRepl_AfterSale(team: u16, slot: u16) -> i32 {
    WORLD_SALES.lock().expect("the sales").1.push((team, slot));
    0
}

/// A player moved (src/mod_hooks.c `ModHooks_PlayerMoved`): no mod, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_PlayerMoved(
    _from: u16,
    _from_slot: u8,
    _to: u16,
    _to_slot: u8,
) {
}

/// Upstream's `call` buying or selling on the career's globals, its teams upstream's
/// `GetTeamPointer`'s, a season's game or a career's: the messages shown, the world's calls; or
/// its halt.
pub(crate) fn transfer(call: TransferCall, season: bool) -> Result<TransferOutcome, u16> {
    use super::bindings::swos_globals_c as globals;
    use super::bindings::transfer_market_c as market;
    /// The games: a season's, a career's (`GAME_TYPE_SEASON`, `GAME_TYPE_CAREER`).
    const GAMES: (u16, u16) = (3, 4);
    let (season_game, career_game) = GAMES;
    let set = |deal: BidOrdinals| {
        let BidOrdinals {
            seller,
            primary,
            second,
            swap,
            extra,
            amount,
        } = deal;
        // SAFETY: plain writes of a global the lock's holder owns.
        unsafe {
            let ordinals = &raw mut globals::_offerOrdinals;
            (*ordinals).teamOffering = seller;
            (*ordinals).offerPrimaryPlayerOrdinal = primary;
            (*ordinals).numExtraPlayersWanted = second;
            (*ordinals).offerSwapPlayerOrdinal = swap;
            (*ordinals).offerExtraPlayerOrdinal = extra;
            (*ordinals).offerAmount = amount;
        }
    };
    *WORLD_SALES.lock().expect("the sales") = (Vec::new(), Vec::new());
    SHOWN.lock().expect("the messages").clear();
    LEAVING.lock().expect("the records").clear();
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { imports::_plNameForMessage = [0] };
    // SAFETY: the lock's holder's globals set, then upstream's function on them, then reset.
    unsafe {
        let game = super::stubs::_gameType;
        super::stubs::_gameType = if season { season_game } else { career_game };
        super::stubs::CAREER_TEAMS = true;
        CHARGES = 0;
        let halt = super::halting(|| match call {
            TransferCall::RemoveFromTeam(team, player) => {
                market::Career_RemovePlayerFromTeamInternal(team, player);
            }
            TransferCall::Convert(team, record) => {
                market::Career_ConvertPlayerToTrialistFromName(team, record);
            }
            TransferCall::Buy(team, record) => {
                market::Career_RemovePlayerAndAddAsTrialist(team, record)
            }
            TransferCall::Sell(team, record) => {
                market::Career_TransferPlayerAndAddReplacedToMarketPool(team, record);
            }
            TransferCall::AcceptSale(deal, credit) => {
                set(deal);
                CHARGE_CREDIT = credit;
                market::Career_AcceptOffer_SellPlayer();
            }
            TransferCall::AcceptPurchase(deal, credit) => {
                set(deal);
                CHARGE_CREDIT = credit;
                market::Career_AcceptOffer_BuyPlayer();
            }
        });
        super::stubs::CAREER_TEAMS = false;
        super::stubs::_gameType = game;
        let (extras, sales) = std::mem::take(&mut *WORLD_SALES.lock().expect("the sales"));
        let shown = std::mem::take(&mut *SHOWN.lock().expect("the messages"));
        let leaving = std::mem::take(&mut *LEAVING.lock().expect("the records"));
        halt.map(|()| TransferOutcome {
            shown: shown.into_iter().map(|(message, _)| message).collect(),
            extras,
            sales,
            leaving,
        })
    }
}

/// Upstream's `call` on the job offers' queues, its teams upstream's `GetTeamPointer`'s, a
/// season's game or a career's: what it returns, if anything; or its halt.
pub(crate) fn job_offers(call: JobOfferCall, season: bool) -> Result<Option<i16>, u16> {
    use super::bindings::job_offers_c as jobs;
    /// The games: a season's, a career's (`GAME_TYPE_SEASON`, `GAME_TYPE_CAREER`).
    const GAMES: (u16, u16) = (3, 4);
    let (season_game, career_game) = GAMES;
    // SAFETY: the lock's holder's globals set, then upstream's function on them, then reset.
    unsafe {
        let game = super::stubs::_gameType;
        super::stubs::_gameType = if season { season_game } else { career_game };
        super::stubs::CAREER_TEAMS = true;
        let mut answer = None;
        let halt = super::halting(|| match call {
            JobOfferCall::Holds(new, team) => {
                answer = Some(if new {
                    jobs::IsNewJobOffer(team)
                } else {
                    jobs::IsOldJobOffer(team)
                });
            }
            JobOfferCall::Add(team, funds) => jobs::AddJobOffer(team, funds),
            JobOfferCall::Remove(new, team) => {
                if new {
                    jobs::RemoveJobOffer(team);
                } else {
                    jobs::JobOffers_RemoveOffer(team);
                }
            }
            JobOfferCall::MaybeWithdraw => jobs::JobOffers_MaybeExpireSomeNewOffers(),
            JobOfferCall::FillNames => jobs::JobOffers_FillMissingNewOfferTeamNames(),
            JobOfferCall::RemoveWithdrawn => jobs::JobOffers_RemoveExpiredOffers(),
            JobOfferCall::Show(team, funds) => jobs::JobOffers_ConvertNewOfferToOffer(team, funds),
        });
        super::stubs::CAREER_TEAMS = false;
        super::stubs::_gameType = game;
        halt.map(|()| answer)
    }
}

/// Upstream's job offer made now and then on the career's globals, the selected teams `teams`
/// written (`set_selected`), its teams upstream's `GetTeamPointer`'s, a season's game or a
/// career's; or its halt.
pub(crate) fn job_offer(teams: &[([u8; 2], [u8; TEAM_LEN])], season: bool) -> Result<(), u16> {
    use super::bindings::job_offers_c as jobs;
    /// The games: a season's, a career's (`GAME_TYPE_SEASON`, `GAME_TYPE_CAREER`).
    const GAMES: (u16, u16) = (3, 4);
    let (season_game, career_game) = GAMES;
    // SAFETY: the lock's holder's globals set, then upstream's function on them, then reset.
    unsafe {
        set_selected(teams);
        let game = super::stubs::_gameType;
        super::stubs::_gameType = if season { season_game } else { career_game };
        super::stubs::CAREER_TEAMS = true;
        let halt = super::halting(|| jobs::Career_MaybeGenerateJobOffer());
        super::stubs::CAREER_TEAMS = false;
        super::stubs::_gameType = game;
        halt
    }
}

/// The national teams upstream holds: each's number, nationality, clubs' team file and skill
/// (its record's bytes 0 and 1, 2, 3, its big-endian 4 and 5), the first drawn's count, the
/// seasons they hire in.
pub(crate) fn national_jobs() -> NationalJobs {
    use super::bindings::competition_data_c as data;
    /// A national team's record's bytes, its skill's offset.
    const RECORD: usize = 6;
    /// See [`RECORD`].
    const SKILL_AT: usize = 4;
    /// A national team's record's nationality's offset, its clubs' team file's.
    const NATIONALITY_AT: usize = 2;
    /// See [`NATIONALITY_AT`].
    const CLUB_FILE_AT: usize = 3;
    // SAFETY: plain reads of the tables the lock's holder owns.
    unsafe {
        let table = &raw const bulk::_nationalTeams;
        let (records, _) = (*table).as_chunks::<RECORD>();
        let records = records
            .iter()
            .map(|record| {
                (
                    u16::from_be_bytes([record[0], record[1]]),
                    record[NATIONALITY_AT],
                    record[CLUB_FILE_AT],
                    u16::from_be_bytes([record[SKILL_AT], record[SKILL_AT + 1]]),
                )
            })
            .collect();
        let [picks] = imports::_nat_teams_rand_limit1;
        let [counted] = imports::_numNationalTeams;
        (
            records,
            (picks, counted),
            (
                data::_nationalSelectorSeasonMaskA,
                data::_nationalSelectorSeasonMaskB,
            ),
        )
    }
}

/// The career's contests' copies' team lists set last: as many as the oracle reads back.
static CONTEST_LISTS: std::sync::Mutex<usize> = std::sync::Mutex::new(0);

/// The career contests' entries (`_careerContests`, up to its end).
fn contest_entries() -> Vec<super::bindings::competition_data_c::CompetitionCareer> {
    /// The table's end (`competition` all ones).
    const END: usize = 0xFFFF_FFFF;
    // SAFETY: a plain read of a global the lock's holder owns.
    let contests = unsafe { super::bindings::competition_data_c::_careerContests };
    contests
        .into_iter()
        .take_while(|contest| {
            contest.competition.addr() != END && !contest.competitionCopy.is_null()
        })
        .collect()
}

/// The bytes `range` of career contest `contest`'s copy.
pub(crate) fn copy_bytes(contest: usize, range: std::ops::Range<usize>) -> Vec<u8> {
    let entries = contest_entries();
    let entry = entries.get(contest).expect("a career contest");
    assert!(
        range.end <= usize::from(entry.templateSize),
        "within the copy's template"
    );
    // SAFETY: a plain read of the lock's holder's record, within its template's size.
    unsafe {
        std::slice::from_raw_parts(
            entry.competitionCopy.cast::<u8>().add(range.start),
            range.len(),
        )
        .to_vec()
    }
}

/// Where a contest's copy holds its team list (upstream `emit_comp_copy_teamlists`): past its
/// text pointers by its byte 7's distance, to its template's end; none when that lies before its
/// texts' end or past the record.
///
/// # Safety
///
/// The copy is a record of its template's size.
unsafe fn team_list_of(
    contest: &super::bindings::competition_data_c::CompetitionCareer,
) -> Option<std::ops::Range<usize>> {
    /// A record's name's offset byte, its list's distance byte, a pointer's growth past 32 bits.
    const NAME_OFFSET_AT: usize = 5;
    /// See [`NAME_OFFSET_AT`].
    const DISTANCE_AT: usize = 7;
    /// See [`NAME_OFFSET_AT`].
    const GROWTH: usize = 2 * (std::mem::size_of::<*const u8>() - std::mem::size_of::<u32>());
    /// The texts' pointers (`char *text[2]`).
    const TEXTS: usize = 2 * std::mem::size_of::<*const u8>();
    // SAFETY: the caller's.
    unsafe {
        let base = contest.competitionCopy.cast::<u8>();
        let name = base.add(NAME_OFFSET_AT).read().cast_signed();
        let text_end = if name == 0 {
            DISTANCE_AT
        } else {
            usize::try_from(i32::try_from(NAME_OFFSET_AT).expect("small") + i32::from(name))
                .unwrap_or_default()
                + TEXTS
        };
        let off = DISTANCE_AT + usize::from(base.add(DISTANCE_AT).read()) + GROWTH;
        let size = usize::from(contest.templateSize);
        (off >= text_end && off < size).then_some(off..size)
    }
}

/// The two copies whose byte 13 the career sets (World Cup qualifying group 8's, Oceania's
/// qualification's), that byte.
const DYNAMIC_AT: usize = 0xD;

/// The career's contests' copies set: when any team list is, every copy made from its template
/// first (as a career's start does), then each list over its copy's; the two copies' team
/// counts.
pub(crate) fn set_contests((lists, dynamic, picks): &crate::career::ContestRecords) {
    use super::bindings::career_comp_copies_c as copies;
    use super::bindings::swos_data_typed_stubs_c as typed;
    let entries = contest_entries();
    let pointers = picks.map(|id| pick_pointer(id, &entries));
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { typed::_careerCupPickList = pointers };
    // SAFETY: plain writes of the lock's holder's records, each within its template's size.
    unsafe {
        if !lists.is_empty() {
            for contest in &entries {
                contest
                    .competitionCopy
                    .cast::<u8>()
                    .copy_from_nonoverlapping(
                        contest.competition.cast::<u8>(),
                        usize::from(contest.templateSize),
                    );
            }
            for (contest, list) in entries.iter().zip(lists) {
                if let Some(range) = team_list_of(contest) {
                    let count = list.len().min(range.len());
                    contest
                        .competitionCopy
                        .cast::<u8>()
                        .add(range.start)
                        .copy_from_nonoverlapping(list.as_ptr(), count);
                }
            }
        }
        let [group8, oceania] = *dynamic;
        (&raw mut copies::_worldCupQualifyingGroup8Copy)
            .cast::<u8>()
            .add(DYNAMIC_AT)
            .write(group8);
        (&raw mut copies::_oceaniaWorldCupQualificationCopy)
            .cast::<u8>()
            .add(DYNAMIC_AT)
            .write(oceania);
    }
    *CONTEST_LISTS.lock().expect("the lists") = lists.len().min(entries.len());
}

/// The career's contests' copies as upstream has them: as many team lists as the last set (each
/// empty without one), the two copies' team counts.
pub(crate) fn contests() -> crate::career::ContestRecords {
    use super::bindings::career_comp_copies_c as copies;
    use super::bindings::swos_data_typed_stubs_c as typed;
    let count = *CONTEST_LISTS.lock().expect("the lists");
    let entries = contest_entries();
    // SAFETY: a plain read of a global the lock's holder owns.
    let picks = unsafe { typed::_careerCupPickList }.map(|pointer| pick_id(pointer, &entries));
    // SAFETY: plain reads of the lock's holder's records, each within its template's size.
    unsafe {
        let lists = contest_entries()
            .iter()
            .take(count)
            .map(|contest| {
                team_list_of(contest).map_or_else(Vec::new, |range| {
                    std::slice::from_raw_parts(
                        contest.competitionCopy.cast::<u8>().add(range.start),
                        range.len(),
                    )
                    .to_vec()
                })
            })
            .collect();
        let group8 = (&raw const copies::_worldCupQualifyingGroup8Copy)
            .cast::<u8>()
            .add(DYNAMIC_AT)
            .read();
        let oceania = (&raw const copies::_oceaniaWorldCupQualificationCopy)
            .cast::<u8>()
            .add(DYNAMIC_AT)
            .read();
        (lists, [group8, oceania], picks)
    }
}

/// A national coach's season's competitions' marks (`(void *)-1` the end, `-2` the division's)
/// and the save's ids of them, of none and of a pointer of no contest's copy (`cup_pick_id`).
const PICK_END: i32 = -1;

/// See [`PICK_END`].
const PICK_DIVISION: i32 = -2;

/// See [`PICK_END`].
const PICK_NONE: i32 = -3;

/// See [`PICK_END`].
const PICK_UNKNOWN: i32 = -4;

/// The pointer of a mark's id (`(void *)-1`, `(void *)-2`).
fn mark_pointer(id: i32) -> usize {
    usize::MAX - usize::try_from(-1 - id).expect("a mark")
}

/// The save's id of a season's competition's `pointer` (save_format_json.c `cup_pick_id`): a
/// contest's index by its copy, a mark's, none's, a pointer of no copy's.
fn pick_id<T>(
    pointer: *mut T,
    entries: &[super::bindings::competition_data_c::CompetitionCareer],
) -> i32 {
    let address = pointer.addr();
    if address == mark_pointer(PICK_END) {
        PICK_END
    } else if address == mark_pointer(PICK_DIVISION) {
        PICK_DIVISION
    } else if address == 0 {
        PICK_NONE
    } else {
        entries
            .iter()
            .position(|contest| contest.competitionCopy.addr() == address)
            .map_or(PICK_UNKNOWN, |index| {
                i32::try_from(index).expect("few contests")
            })
    }
}

/// The pointer of a season's competition's save `id` (`cup_pick_ptr`).
fn pick_pointer(
    id: i32,
    entries: &[super::bindings::competition_data_c::CompetitionCareer],
) -> *mut c_void {
    match id {
        PICK_END | PICK_DIVISION => std::ptr::without_provenance_mut(mark_pointer(id)),
        index => usize::try_from(index)
            .ok()
            .and_then(|index| entries.get(index))
            .map_or(std::ptr::null_mut(), |contest| {
                contest.competitionCopy.cast()
            }),
    }
}

/// The career contests' templates' records, each its template's size.
pub(crate) fn contest_templates() -> Vec<Vec<u8>> {
    contest_entries()
        .iter()
        .map(|contest| {
            // SAFETY: each template is a record of its size, the lock's holder's.
            unsafe {
                std::slice::from_raw_parts(
                    contest.competition.cast::<u8>(),
                    usize::from(contest.templateSize),
                )
            }
            .to_vec()
        })
        .collect()
}

/// Upstream's national coach's seasons' tables, as the save's ids of the career contests.
pub(crate) fn national_tables() -> crate::career::NationalTables {
    use super::bindings::competition_data_c as data;
    let entries = contest_entries();
    let ids = |table: [*mut data::Competition; 5]| table.map(|pointer| pick_id(pointer, &entries));
    let groups =
        |table: [*mut data::Competition; 8]| table.map(|pointer| pick_id(pointer, &entries));
    // SAFETY: plain reads of tables the lock's holder owns; a tour's name is a compiled string.
    unsafe {
        let picks = vec![
            ids(data::_cupPickListEuropeWorldCupFriendly),
            ids(data::_cupPickLisEuropeWorldCupInviteFriendly),
            ids(data::_cupPickLisEuropeEuroChampsFriendly),
            ids(data::_cupPickListEuropeEuroChampsInviteFriendly),
            ids(data::_cupPickListEuropeInviteTournamentFriendlyAlt),
            ids(data::_cupPickEuropeNoCupFriendlyAlt),
            ids(data::_cupPickListEuropeInviteTournamentFriendly),
            ids(data::_cupPickEuropeNoCupFriendly),
            ids(data::_cupPickSAmericaWorldCupFriendly),
            ids(data::_cupPickSAmericaWorldCupInvite),
            ids(data::_cupPickSAmericaCopaAmericaFinalist),
            ids(data::_cupPickSAmericaCopaAmericaNonFinalist),
            ids(data::_cupPickSAmericaCopaAmericaFriendly),
            ids(data::_cupPickSAmericaInviteFriendly),
            ids(data::_cupPickAfricaWorldCupFriendly),
            ids(data::_cupPickAfricaWorldCupInvite),
            ids(data::_cupPickAfricaAfricanCupFinalist),
            ids(data::_cupPickAfricaAfricanCupNonFinalist),
            ids(data::_cupPickAfricaAfricanCupFriendly),
            ids(data::_cupPickAfricaInviteFriendly),
            ids(data::_cupPickAsiaWorldCupFriendly),
            ids(data::_cupPickAsiaWorldCupInvite),
            ids(data::_cupPickAsiaAsianCupFinalist),
            ids(data::_cupPickAsiaAsianCupNonFinalist),
            ids(data::_cupPickAsiaAsianCupFriendly),
            ids(data::_cupPickAsiaInviteFriendly),
            ids(data::_cupPickNAmericaWorldCupFriendly),
            ids(data::_cupPickNAmericaWorldCupInvite),
            ids(data::_cupPickNAmericaNaCupFinalist),
            ids(data::_cupPickNAmericaNaCupNonFinalist),
            ids(data::_cupPickNAmericaNaCupFriendly),
            ids(data::_cupPickNAmericaInviteFriendly),
            ids(data::_cupPickOceaniaWorldCupFriendly),
            ids(data::_cupPickOceaniaWorldCupInvite),
            ids(data::_cupPickOceaniaOceaniaCupFinalist),
            ids(data::_cupPickOceaniaOceaniaCupNonFinalist),
            ids(data::_cupPickOceaniaOceaniaCupFriendly),
        let names = data::_tourStringTable;
        let tours = names.map(|name| CStr::from_ptr(name).to_string_lossy().into_owned());
            ids(data::_cupPickOceaniaInviteFriendly),
        ];
        let [drawn] = imports::_natTeamsRandLimit2;
        crate::career::NationalTables {
            picks,
            tours,
            world_groups: groups(data::_worldCupQualifyingGroupsTable),
            championship_groups: groups(data::_ecQualifyingGroupsTable),
            drawn,
        }
    }
}

/// Upstream's national coach's season set up (`Career_SetCupPickList_ForSelectedRegion`) on the
/// career's globals: the tour's copy's name's index among the tours' names, none for another.
pub(crate) fn national_season() -> Result<Option<usize>, u16> {
    use super::bindings::career_comp_copies_c as copies;
    use super::bindings::career_season_c as season;
    use super::bindings::competition_data_c as data;
    use super::bindings::world_data_c::CompetitionCup;
    // SAFETY: upstream's function on the lock's holder's globals (its list's argument unused),
    // then the tour's copy's name read where its record holds it, unaligned.
    unsafe {
        super::halting(|| season::Career_SetCupPickList_ForSelectedRegion(std::ptr::null_mut()))?;
        let name = (&raw const copies::_tourCopy)
            .cast::<u8>()
            .add(std::mem::offset_of!(CompetitionCup, name))
            .cast::<*mut std::os::raw::c_char>()
            .read_unaligned();
        let tours = data::_tourStringTable;
        Ok(tours.iter().position(|&tour| tour == name))
    }
}

unsafe extern "C" {
    /// The address of src/career_season.c's `s_cupPickNoDraw` (`int32_t`).
    #[link_name = "oracle_static_career_season_s_cupPickNoDraw"]
    fn pick_without_draw() -> *mut std::ffi::c_void;
}

/// Upstream's national coach's pick list restored without a draw
/// (`Career_RestoreCupPickListWithoutDraw`) on the career's globals; its mode cleared after, as
/// its return clears it (a halt leaves it set: upstream's ends the game).
pub(crate) fn restore_pick_list() -> Result<(), u16> {
    use super::bindings::career_season_c as season;
    // SAFETY: upstream's function on the lock's holder's globals, then its mode's static, an
    // `int32_t` the lock's holder owns, cleared.
    unsafe {
        let restored = super::halting(|| season::Career_RestoreCupPickListWithoutDraw());
        pick_without_draw().cast::<i32>().write(0);
        restored
    }
}

/// The team lists' lengths of the career's contests' copies made from their templates (none for a
/// copy without one).
pub(crate) fn contest_list_lengths() -> Vec<Option<usize>> {
    let entries = contest_entries();
    // SAFETY: each copy made from its template (as `set_contests` does), then measured.
    unsafe {
        for contest in &entries {
            contest
                .competitionCopy
                .cast::<u8>()
                .copy_from_nonoverlapping(
                    contest.competition.cast::<u8>(),
                    usize::from(contest.templateSize),
                );
        }
        entries
            .iter()
            .map(|contest| team_list_of(contest).map(|range| range.len()))
            .collect()
    }
}

/// The European cups' seed tables (`_euroCupQualGroupSeedLists_4_6_11`,
/// `…Reduced_4_6_11`, `…Buckets_15_18_22`): each's groups, to its end.
fn seed_tables() -> [Vec<super::bindings::swos_amiga_ptr_imports_c::SeedListGroupEntry>; 3] {
    use super::bindings::swos_amiga_ptr_imports_c as pointers;
    /// A table's end (`ptr` all ones).
    const END: usize = usize::MAX;
    // SAFETY: plain reads of tables the lock's holder owns.
    let tables = unsafe {
        [
            pointers::_euroCupQualGroupSeedLists_4_6_11,
            pointers::_euroCupQualGroupSeedListsReduced_4_6_11,
            pointers::_euroCupQualGroupSeedBuckets_15_18_22,
        ]
    };
    tables.map(|table| {
        table
            .into_iter()
            .take_while(|entry| entry.ptr.addr() != END)
            .collect()
    })
}

/// The European cups' seed groups as upstream has them: each cup's, each group's countries in
/// their order and how many are taken.
pub(crate) fn european_seeds() -> [Vec<(Vec<u8>, u16)>; 3] {
    seed_tables().map(|entries| {
        entries
            .iter()
            .map(|entry| {
                // SAFETY: each group points at its size's bytes, the lock's holder's.
                let countries = unsafe {
                    std::slice::from_raw_parts(entry.ptr.cast::<u8>(), usize::from(entry._size))
                }
                .to_vec();
                (countries, entry.count)
            })
            .collect()
    })
}

/// The season end's European entrants upstream holds: the qualified teams' records (the run from
/// `_primaryQualifiedTeamGrids` to `_uefaCupTitleHolderGrid`), the league's numbers, the cup's, the
/// tertiary's, the cups' title holders.
pub(crate) type EntrantRecords = (Vec<[u8; TEAM_LEN]>, [u16; 9], [u16; 3], u16, [u16; 3]);

/// The qualified teams' records of the run (the league's 9, the cup's 3, 2 unnamed, the
/// tertiary's, the 3 holders').
const GRIDS: usize = 16;

/// The season end's European entrants set: the records (the rest of the run cleared), the
/// numbers, the holders.
pub(crate) fn set_entrants((records, primary, secondary, tertiary, holders): &EntrantRecords) {
    use super::bindings::swos_globals_c as globals;
    assert!(records.len() <= GRIDS, "the qualified teams' records");
    let [champions, winners, uefa] = *holders;
    // SAFETY: plain writes of globals the lock's holder owns, the records within the run.
    unsafe {
        let grids = (&raw mut globals::_primaryQualifiedTeamGrids).cast::<u8>();
        grids.write_bytes(0, GRIDS * TEAM_LEN);
        for (at, record) in records.iter().enumerate() {
            grids
                .add(at * TEAM_LEN)
                .copy_from_nonoverlapping(record.as_ptr(), TEAM_LEN);
        }
        imports::_cachedPrimaryQualifiedTeamIds = *primary;
        imports::_cachedSecondaryQualifiedTeamIds = *secondary;
        imports::_cachedTertiaryQualifiedTeamId = [*tertiary];
        imports::_euroCupTitleHolderTeamId = [champions];
        imports::_cupWinnersCupTitleHolderTeamId = [winners];
        imports::_uefaCupTitleHolderTeamId = [uefa];
    }
}

/// The season end's European entrants as upstream has them.
pub(crate) fn entrants() -> EntrantRecords {
    use super::bindings::swos_globals_c as globals;
    // SAFETY: plain reads of globals the lock's holder owns, the records within the run.
    unsafe {
        let grids = (&raw const globals::_primaryQualifiedTeamGrids).cast::<u8>();
        let records = (0..GRIDS)
            .map(|at| {
                std::slice::from_raw_parts(grids.add(at * TEAM_LEN), TEAM_LEN)
                    .try_into()
                    .expect("a record")
            })
            .collect();
        let [tertiary] = imports::_cachedTertiaryQualifiedTeamId;
        let [champions] = imports::_euroCupTitleHolderTeamId;
        let [winners] = imports::_cupWinnersCupTitleHolderTeamId;
        let [uefa] = imports::_uefaCupTitleHolderTeamId;
        (
            records,
            imports::_cachedPrimaryQualifiedTeamIds,
            imports::_cachedSecondaryQualifiedTeamIds,
            tertiary,
            [champions, winners, uefa],
        )
    }
}

/// The eligible countries' lengths set last.
static ELIGIBLE_LENGTHS: std::sync::Mutex<[usize; 3]> = std::sync::Mutex::new([0; 3]);

/// The eligible countries' lists of the three cups (`_euroCupEligibleCompetitionIds`, …).
///
/// # Safety
///
/// The lock's holder's globals.
unsafe fn eligible_lists() -> [*mut u8; 3] {
    [
        (&raw mut bulk::_euroCupEligibleCompetitionIds).cast::<u8>(),
        (&raw mut bulk::_cupWinnersCupEligibleCompetitionIds).cast::<u8>(),
        (&raw mut bulk::_uefaCupEligibleCompetitionIds).cast::<u8>(),
    ]
}

/// The length of the array `array` points at.
fn array_len<T, const N: usize>(_array: *const [T; N]) -> usize {
    N
}

/// The eligible countries' lists' sizes.
fn eligible_sizes() -> [usize; 3] {
    [
        array_len(&raw const bulk::_euroCupEligibleCompetitionIds),
        array_len(&raw const bulk::_cupWinnersCupEligibleCompetitionIds),
        array_len(&raw const bulk::_uefaCupEligibleCompetitionIds),
    ]
}

/// The European cups' qualification under way set: each cup's eligible countries (a list's end
/// after them), its entrants' count, its list's place and its next entrant's in its copy
/// (`_euroCupTeamListPtr`, `_euroCupTeamListWritePtr`, …: the career contests' first three).
pub(crate) fn set_european_qualification((eligible, qualified): &([Vec<u8>; 3], [u16; 3])) {
    /// A list's end.
    const END: u8 = 0xFF;
    let entries = contest_entries();
    let sizes = eligible_sizes();
    // SAFETY: plain writes of the lock's holder's globals, each list within its array (checked),
    // the pointers into the copies' lists.
    unsafe {
        for ((list, countries), size) in eligible_lists().into_iter().zip(eligible).zip(sizes) {
            assert!(countries.len() < size, "the eligible countries");
            list.copy_from_nonoverlapping(countries.as_ptr(), countries.len());
            list.add(countries.len()).write(END);
        }
        let places: Vec<usize> = entries
            .iter()
            .take(3)
            .map(|contest| {
                let range = team_list_of(contest).expect("a cup's list");
                contest
                    .competitionCopy
                    .cast::<u8>()
                    .add(range.start)
                    .expose_provenance()
            })
            .collect();
        let next = |cup: usize| places[cup] + usize::from(qualified[cup]) * 2;
        imports::_euroCupTeamListPtr = [places[0]];
        imports::_cupWinnersCupTeamListPtr = [places[1]];
        imports::_uefaCupTeamListPtr = [places[2]];
        imports::_euroCupTeamListWritePtr = [next(0)];
        imports::_cupWinnersCupTeamListWritePtr = [next(1)];
        imports::_uefaCupTeamListWritePtr = [next(2)];
        let [champions, winners, uefa] = *qualified;
        imports::_euroCupQualifiedTeamCount = [champions];
        imports::_cupWinnersCupQualifiedTeamCount = [winners];
        imports::_uefaCupQualifiedTeamCount = [uefa];
    }
    *ELIGIBLE_LENGTHS.lock().expect("the lengths") = eligible.each_ref().map(Vec::len);
}

/// The European cups' qualification under way as upstream has it: each cup's eligible countries
/// (as many as set last), its entrants' count.
pub(crate) fn european_qualification() -> ([Vec<u8>; 3], [u16; 3]) {
    let lengths = *ELIGIBLE_LENGTHS.lock().expect("the lengths");
    // SAFETY: plain reads of the lock's holder's globals, within their arrays (as set).
    unsafe {
        let lists = eligible_lists();
        let eligible = std::array::from_fn(|cup| {
            std::slice::from_raw_parts(lists[cup], lengths[cup]).to_vec()
        });
        let [champions] = imports::_euroCupQualifiedTeamCount;
        let [winners] = imports::_cupWinnersCupQualifiedTeamCount;
        let [uefa] = imports::_uefaCupQualifiedTeamCount;
        (eligible, [champions, winners, uefa])
    }
}

/// Upstream's `call` on the European cups' entrants, on the career's globals.
pub(crate) fn european_entrants(call: crate::career::EntrantsCall) -> Result<(), u16> {
    use super::bindings::career_eurocups_c as eurocups;
    use super::bindings::swos_data_typed_stubs_c as typed;
    use crate::career::EntrantsCall;
    // SAFETY: upstream's functions on the lock's holder's globals.
    unsafe {
        match call {
            EntrantsCall::Qualify(country) => {
                typed::_currentCompetitionIndex = country;
                super::halting(|| eurocups::Career_ProcessCompetitionForEuropeanCupQualification())
            }
            EntrantsCall::Draw => {
                super::halting(|| eurocups::Career_DrawEuropeanCupTeamsAndCopyGrids())
            }
            EntrantsCall::QualifyKnockouts(country, teams) => {
                super::classic_world::with_knockouts(|| {
                    typed::_currentCompetitionIndex = country;
                    let contest = &raw mut super::bindings::diy_competition_c::_diyCompetitionStart;
                    (*contest).base.numTeams = teams;
                    super::halting(|| {
                        eurocups::Career_ProcessCompetitionForEuropeanCupQualification()
                    })
                })
            }
            EntrantsCall::DrawKnockouts => super::classic_world::with_knockouts(|| {
                super::halting(|| eurocups::Career_DrawEuropeanCupTeamsAndCopyGrids())
            }),
        }
    }
}

/// The European cups' seed groups set: each group's countries in order (as many as its size).
pub(crate) fn set_european_seeds(cups: &[Vec<Vec<u8>>; 3]) {
    for (entries, groups) in seed_tables().iter().zip(cups) {
        for (entry, countries) in entries.iter().zip(groups) {
            let count = countries.len().min(usize::from(entry._size));
            // SAFETY: within the group's size, the lock's holder's.
            unsafe {
                entry
                    .ptr
                    .cast::<u8>()
                    .copy_from_nonoverlapping(countries.as_ptr(), count)
            };
        }
    }
}

/// Upstream's European cups' qualification set up (`Career_PrepareEuropeanCupQualificationState`)
/// on the career's globals: each cup's countries (its eligible list, its groups' takes' total of
/// them), its clubs qualified; or its halt.
pub(crate) fn prepare_qualification() -> Result<([Vec<u8>; 3], [u16; 3]), u16> {
    use super::bindings::career_season_c as season;
    let [champions_len, winners_len, uefa_len] = seed_tables().map(|entries| {
        entries
            .iter()
            .map(|entry| usize::from(entry.count))
            .sum::<usize>()
    });
    // SAFETY: upstream's function on the lock's holder's globals, then its lists read, within
    // their arrays.
    unsafe {
        super::halting(|| season::Career_PrepareEuropeanCupQualificationState())?;
        let read = |array: &[u8], len: usize| array[..len.min(array.len())].to_vec();
        let eligible = [
            read(
                (&raw const bulk::_euroCupEligibleCompetitionIds)
                    .as_ref()
                    .expect("a global"),
                champions_len,
            ),
            read(
                (&raw const bulk::_cupWinnersCupEligibleCompetitionIds)
                    .as_ref()
                    .expect("a global"),
                winners_len,
            ),
            read(
                (&raw const bulk::_uefaCupEligibleCompetitionIds)
                    .as_ref()
                    .expect("a global"),
                uefa_len,
            ),
        ];
        let [champions] = imports::_euroCupQualifiedTeamCount;
        let [winners] = imports::_cupWinnersCupQualifiedTeamCount;
        let [uefa] = imports::_uefaCupQualifiedTeamCount;
        Ok((eligible, [champions, winners, uefa]))
    }
}

/// Where `found` lies among the career's teams: 0 the current team, 1 the career club, 2 + its
/// place a selected team, 1000 + its place a transfer market's, 2000 + its place the team
/// file's; and its offset in its team's record.
fn located(found: *const u8) -> (usize, usize) {
    use super::bindings::diy_competition_c as diy;
    use super::stubs::{COUNT_WORD, TEAM_FILE_TEAMS};
    let address = found.addr();
    let base = |start: *const u8| start.addr();
    let regions = [
        (
            base((&raw const buffers::_currentTeam).cast()),
            CLUB_RECORD,
            1,
            0,
        ),
        (
            base((&raw const buffers::_careerTeam).cast()),
            CLUB_RECORD,
            1,
            1,
        ),
        (
            base((&raw const diy::_selectedTeams).cast()),
            TEAM_LEN,
            super::stubs::SELECTED_TEAMS,
            2,
        ),
        (
            base((&raw const buffers::_tmdFileBuffer).cast()),
            TEAM_LEN,
            TMD_RECORDS,
            1000,
        ),
        (
            // SAFETY: an address past the count word, within the buffer.
            base(unsafe {
                (&raw const super::stubs::_teamFileBuffer)
                    .cast::<u8>()
                    .add(COUNT_WORD)
            }),
            TEAM_LEN,
            TEAM_FILE_TEAMS,
            2000,
        ),
    ];
    regions
        .into_iter()
        .find_map(|(start, len, count, code)| {
            let offset = address.checked_sub(start)?;
            (offset < len * count).then(|| (code + offset / len, offset % len))
        })
        .expect("an address among the career's teams")
}

/// Upstream's lookups of the career's teams and their players (src/career_teams.c
/// `GetTeamPointer`, src/teams.c `LoadTeamFile`, `GetPlayerAtIndex`; an automatic advance or
/// not, a career's game or a season's): the team reached (as [`located`]'s code) and the
/// player's record in it, or the file's load's result; or its halt.
pub(crate) fn team_lookup(
    call: TeamLookup,
    (auto_advance, season): (bool, bool),
) -> Result<(usize, usize), u16> {
    use super::bindings::teams_c as teams;
    /// The games: a season's, a career's (`GAME_TYPE_SEASON`, `GAME_TYPE_CAREER`).
    const GAMES: (u16, u16) = (3, 4);
    /// A team record's header's bytes (`sizeof(TeamFile)`): what `GetPlayer`'s address is taken
    /// before.
    const HEADER: usize = 76;
    let (season_game, career_game) = GAMES;
    // SAFETY: the lock's holder's globals set, then upstream's lookup; the address it gives
    // compared with the buffers'.
    unsafe {
        let game = super::stubs::_gameType;
        super::stubs::_gameType = if season { season_game } else { career_game };
        imports::_careerAutoAdvanceInProgress = [u16::from(auto_advance)];
        super::stubs::CAREER_TEAMS = true;
        let mut found = (0, 0);
        let halt = super::halting(|| match call {
            TeamLookup::Pointer(team) => {
                found = located(super::stubs::GetTeamPointer(team).cast_const().cast());
            }
            TeamLookup::Load(number) => {
                found = (
                    usize::from(teams::LoadTeamFile(u16::from(number)).cast_unsigned()),
                    0,
                );
            }
            TeamLookup::PlayerAt(team, place) => {
                let player = teams::GetPlayerAtIndex(team, place)
                    .cast_const()
                    .wrapping_add(HEADER);
                let (code, offset) = located(player);
                found = (code, (offset - HEADER) / POOL_PLAYER_LEN);
            }
        });
        super::stubs::CAREER_TEAMS = false;
        imports::_careerAutoAdvanceInProgress = [0];
        super::stubs::_gameType = game;
        halt.map(|()| found)
    }
}

/// The lengths the last teams set: the selected teams', the transfer market's.
static TEAM_LENGTHS: std::sync::Mutex<(usize, usize)> = std::sync::Mutex::new((0, 0));

/// The transfer market's records (`TMD_POOL_RECORDS`).
const TMD_RECORDS: usize = 160;

/// The career's other teams set: the selected teams' first records, the transfer market's (the
/// rest of each cleared), the current team.
pub(crate) fn set_teams(teams: &TeamRecords) {
    use super::bindings::diy_competition_c as diy;
    let (selected, tmd, current, file) = teams;
    set_file(file.as_ref());
    assert!(
        selected.len() <= super::stubs::SELECTED_TEAMS,
        "the selected teams"
    );
    assert!(tmd.len() <= TMD_RECORDS, "the transfer market's teams");
    // SAFETY: plain writes of globals the lock's holder owns, each within its array (checked).
    unsafe {
        for (base, records, capacity) in [
            (
                (&raw mut diy::_selectedTeams).cast::<u8>(),
                selected,
                super::stubs::SELECTED_TEAMS,
            ),
            (
                (&raw mut buffers::_tmdFileBuffer).cast::<u8>(),
                tmd,
                TMD_RECORDS,
            ),
        ] {
            base.write_bytes(0, capacity * TEAM_LEN);
            for (at, record) in records.iter().enumerate() {
                base.add(at * TEAM_LEN)
                    .copy_from_nonoverlapping(record.as_ptr(), TEAM_LEN);
            }
        }
        (&raw mut buffers::_currentTeam)
            .cast::<u8>()
            .copy_from_nonoverlapping(current.as_ptr(), CLUB_RECORD);
    }
    *TEAM_LENGTHS.lock().expect("the lengths") = (selected.len(), tmd.len());
}

/// The career's other teams as upstream has them, as many records as the last set.
pub(crate) fn teams() -> TeamRecords {
    use super::bindings::diy_competition_c as diy;
    let (selected_len, tmd_len) = *TEAM_LENGTHS.lock().expect("the lengths");
    // SAFETY: plain reads of globals the lock's holder owns, within their arrays.
    unsafe {
        let records = |base: *const u8, count: usize| -> Vec<[u8; TEAM_LEN]> {
            (0..count)
                .map(|at| {
                    std::slice::from_raw_parts(base.add(at * TEAM_LEN), TEAM_LEN)
                        .try_into()
                        .expect("a record")
                })
                .collect()
        };
        let selected = records((&raw const diy::_selectedTeams).cast(), selected_len);
        let tmd = records((&raw const buffers::_tmdFileBuffer).cast(), tmd_len);
        let current = std::slice::from_raw_parts(
            (&raw const buffers::_currentTeam).cast::<u8>(),
            CLUB_RECORD,
        )
        .try_into()
        .expect("the current team");
        (selected, tmd, current, file())
    }
}

/// Upstream's cached team of number `number` (`CareerTeams_FindInCache`, an automatic advance or
/// not): 0 the current team, 1 the career club, 2 + its place a selected team; none.
pub(crate) fn cached_team(number: u16, auto_advance: bool) -> Option<usize> {
    use super::bindings::career_teams_c as teams;
    use super::bindings::diy_competition_c as diy;
    // SAFETY: a plain write of a global the lock's holder owns, then upstream's lookup; the
    // address it gives compared with the buffers'.
    unsafe {
        imports::_careerAutoAdvanceInProgress = [u16::from(auto_advance)];
        let found = teams::CareerTeams_FindInCache(number).cast::<u8>();
        imports::_careerAutoAdvanceInProgress = [0];
        let current = (&raw const buffers::_currentTeam).cast::<u8>();
        let club = (&raw const buffers::_careerTeam).cast::<u8>();
        let selected = (&raw const diy::_selectedTeams).cast::<u8>();
        if found.is_null() {
            None
        } else if found.cast_const() == current {
            Some(0)
        } else if found.cast_const() == club {
            Some(1)
        } else {
            let offset = found.cast_const().offset_from(selected);
            Some(2 + usize::try_from(offset).expect("a selected team") / TEAM_LEN)
        }
    }
}

/// Upstream's transfer market's team of number `number` (career_teams.c `findTeamInTmdBuffer`):
/// its place in the pool; none.
pub(crate) fn tmd_team(number: u16) -> Option<usize> {
    // SAFETY: the static's address is the function's (`TeamFileEx *(uint16_t)`); a call of it on
    // the pool the lock's holder owns.
    unsafe {
        let lookup: unsafe extern "C" fn(u16) -> *const u8 = std::mem::transmute(tmd_lookup());
        let found = lookup(number);
        if found.is_null() {
            return None;
        }
        let pool = (&raw const buffers::_tmdFileBuffer).cast::<u8>();
        Some(usize::try_from(found.offset_from(pool)).expect("a pool's team") / TEAM_LEN)
    }
}

/// A mod's new player (src/mod_hooks.c `ModHooks_PlayerCreated`): no mod, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_PlayerCreated(
    _team: u16,
    _slot: u8,
    _kind: u8,
    _player: *mut c_void,
) {
}

/// Upstream's trialist of the club's player of record `slot`: made one
/// (`Career_GenerateTrialistForTeamPlayer`) or, `convert`, made one of his own club
/// (`Career_ConvertPlayerToTrialistFromName`, the club its team); its halt, if any.
pub(crate) fn trialist(slot: u16, convert: bool) -> Result<(), u16> {
    use super::bindings::transfer_market_c as market;
    // SAFETY: upstream's function on the career's globals the lock's holder owns.
    super::halting(|| unsafe {
        if convert {
            market::Career_ConvertPlayerToTrialistFromName(super::stubs::_selTeamNumber, slot);
        } else {
            market::Career_GenerateTrialistForTeamPlayer(slot);
        }
    })
}

/// The regions' weights of a cup's and a tournament's clubs drawn from a team file
/// (`_careerRegionPickWeightsTable`, `…2`).
pub(crate) fn region_weights() -> ([u8; 32], [u8; 32]) {
    use super::bindings::competition_data_c as data;
    // SAFETY: plain reads of tables the lock's holder owns.
    unsafe {
        (
            data::_careerRegionPickWeightsTable,
            data::_careerRegionPickWeightsTable2,
        )
    }
}

/// Upstream's competition's teams selected (`Career_InitCompetitionTeamSelection_Dispatch`) of
/// the record `spec` (its bytes), the division `index`, in a game of `game_type`, the career
/// `loaded` or not, an automatic advance running or not, the competition under way and the
/// tournament's state cleared first: the two after; or its halt.
pub(crate) fn select_teams(
    spec: &[u8],
    index: u16,
    (game_type, loaded, auto_advance): (u16, bool, bool),
) -> Result<crate::career::SelectedCompetition, u16> {
    use super::bindings::career_teams_c as career_teams;
    use super::bindings::diy_competition_c as diy;
    let mut spec = spec.to_vec();
    // SAFETY: plain writes of the lock's holder's globals (the two cleared within their sizes),
    // then upstream's function on them, the spec a buffer of its record's size.
    unsafe {
        (&raw mut diy::_diyCompetitionStart)
            .cast::<u8>()
            .write_bytes(0, super::running::IMAGE_LEN);
        super::tournament::write(&[0; super::tournament::STATE_LEN]);
        super::stubs::_gameType = game_type;
        super::stubs::_careerLoadedFlag = u16::from(loaded);
        imports::_careerAutoAdvanceInProgress = [u16::from(auto_advance)];
        let selected = super::halting(|| {
            career_teams::Career_InitCompetitionTeamSelection_Dispatch(spec.as_mut_ptr(), index)
        });
        imports::_careerAutoAdvanceInProgress = [0];
        selected?;
    }
    Ok((super::league::image(), super::tournament::read()))
}

/// Upstream's competition's teams readied (`InitTeams`) on the career's globals.
pub(crate) fn init_teams() {
    // SAFETY: upstream's function on the lock's holder's globals.
    unsafe { super::bindings::match_sim_c::InitTeams() };
}

/// Upstream's cache of the competition under way `image`'s qualified teams (`call`: 0 the
/// league's, 1 the cup's, 2 the tertiary's, 3 to 5 a cup's title holder), the career's held teams
/// its loads: the competition after; or its halt.
pub(crate) fn cache_entrants(
    image: &[u8; super::running::IMAGE_LEN],
    call: u8,
) -> Result<Box<[u8; super::running::IMAGE_LEN]>, u16> {
    use super::bindings::career_eurocups_c as eurocups;
    use super::bindings::diy_competition_c as diy;
    // SAFETY: a plain write of the struct's size to a global the lock's holder owns, then
    // upstream's function on it and the career's teams.
    unsafe {
        (&raw mut diy::_diyCompetitionStart)
            .cast::<u8>()
            .copy_from_nonoverlapping(image.as_ptr(), super::running::IMAGE_LEN);
        super::stubs::CAREER_TEAMS = true;
        let cached = super::halting(|| match call {
            0 => eurocups::DIY_CachePrimaryQualifiedTeamsGrid(),
            1 => eurocups::DIY_CacheSecondaryQualifiedTeamsGrid(),
            2 => eurocups::DIY_CacheTertiaryQualifiedTeamGrid(),
            3 => eurocups::Career_CopyEuroCupTeamGridAndTitleHolder(),
            4 => eurocups::Career_CopyCupWinnersCupTeamGridAndTitleHolder(),
            _ => eurocups::Career_CopyUefaCupTeamGridAndTitleHolder(),
        });
        super::stubs::CAREER_TEAMS = false;
        cached?;
    }
    Ok(super::league::image())
}

/// The parked selection's records the last set held.
static PARKED_LENGTH: std::sync::Mutex<usize> = std::sync::Mutex::new(0);

/// The selection parked set (src/career_teams.c `savedTeamsBackupBuffer`, through
/// `Career_ParkedTeams`): the count (its raw word), the records, past them cleared.
pub(crate) fn set_parked((count, records): &(u16, Vec<[u8; TEAM_LEN]>)) {
    use super::bindings::career_teams_c as teams;
    assert!(
        records.len() <= super::stubs::SELECTED_TEAMS,
        "the parked teams"
    );
    *PARKED_LENGTH.lock().expect("the length") = records.len();
    // SAFETY: upstream's accessors of its static buffer, then plain writes within its
    // records (checked).
    unsafe {
        let mut held = 0;
        let base = teams::Career_ParkedTeams(&raw mut held).cast::<u8>();
        base.write_bytes(0, super::stubs::SELECTED_TEAMS * TEAM_LEN);
        for (at, record) in records.iter().enumerate() {
            base.add(at * TEAM_LEN)
                .copy_from_nonoverlapping(record.as_ptr(), TEAM_LEN);
        }
        base.sub(2).cast::<u16>().write_unaligned(*count);
    }
}

/// The selection parked as upstream has it: its raw count, as many records as the last set.
pub(crate) fn parked() -> (u16, Vec<[u8; TEAM_LEN]>) {
    use super::bindings::career_teams_c as teams;
    let len = *PARKED_LENGTH.lock().expect("the length");
    // SAFETY: upstream's accessor of its static buffer (its count the buffer's first word,
    // read raw), then plain reads within its records.
    unsafe {
        let mut held = 0;
        let base = teams::Career_ParkedTeams(&raw mut held).cast::<u8>();
        let count = base.sub(2).cast::<u16>().read_unaligned();
        let records = (0..len)
            .map(|at| {
                std::slice::from_raw_parts(base.add(at * TEAM_LEN), TEAM_LEN)
                    .try_into()
                    .expect("a record")
            })
            .collect();
        (count, records)
    }
}

/// Upstream's `SaveSelectedTeams`, or with `restore` its `RestoreSelectedTeams`: its halt's
/// reason when it halts.
pub(crate) fn park_selected(restore: bool) -> Result<(), u16> {
    use super::bindings::career_teams_c as teams;
    super::halting(|| {
        // SAFETY: upstream's functions on the globals set.
        unsafe {
            if restore {
                teams::RestoreSelectedTeams();
            } else {
                teams::SaveSelectedTeams();
            }
        }
    })
}

/// The training game's sides' names (`_teamAName`, `_teamBName`).
pub(crate) fn training_names() -> [[u8; 17]; 2] {
    // SAFETY: plain reads of globals the lock's holder owns, each upstream's 17 bytes.
    unsafe {
        [
            (&raw const super::bindings::game_init_c::_teamAName)
                .cast::<[u8; 17]>()
                .read(),
            (&raw const super::bindings::game_init_c::_teamBName)
                .cast::<[u8; 17]>()
                .read(),
        ]
    }
}

unsafe extern "C" {
    /// `_pitchTypeOrSeason`.
    static mut _pitchTypeOrSeason: u16;
    /// `_friendlySeason`.
    static mut _friendlySeason: u16;
    /// `_friendlyPitchType`.
    static mut _friendlyPitchType: u16;
    /// `_minSubstitutes`.
    static mut _minSubstitutes: u16;
    /// `_maxSubstitutes`.
    static mut _maxSubstitutes: u16;
}

/// What the last training game's friendly was set up with.
static mut TRAINING_FRIENDLY: Option<crate::career::TrainingFriendly> = None;

/// A friendly (src/game_init.c `InitAndPlayGame`): the oracle's stand-in, what it was set up
/// with recorded, its match none; the club's line-up changed as a player's menu would (its first
/// two places swapped).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn InitAndPlayGame(team1: *const u8, team2: *const u8) {
    // SAFETY: plain reads and writes of globals the lock's holder owns, upstream's call.
    unsafe {
        let [training] = imports::_trainingGame;
        TRAINING_FRIENDLY = Some(crate::career::TrainingFriendly {
            sides: (
                team1 == (&raw const buffers::_careerTeam).cast::<u8>(),
                team2 == (&raw const buffers::_currentTeam).cast::<u8>(),
            ),
            pitch: (_pitchTypeOrSeason, _friendlySeason, _friendlyPitchType),
            substitutes: (_minSubstitutes, _maxSubstitutes),
            training,
            current_team: teams::_currentTeamNumber,
            names: training_names(),
        });
        let line_up = &raw mut super::bindings::match_sim_c::_currentMatchPlayers;
        (*line_up).swap(0, 1);
    }
}

/// What the last training game's friendly was set up with, taken.
pub(crate) fn training_friendly() -> Option<crate::career::TrainingFriendly> {
    // SAFETY: a global the lock's holder owns, not borrowed elsewhere.
    unsafe {
        let recorded = &raw mut TRAINING_FRIENDLY;
        (*recorded).take()
    }
}
