//! The career's tests' harness: our career scalars as upstream's save's table lays them out
//! (each field by its name, a string as its bytes, a buffer and an array whole), and random
//! careers of the table's kinds.
#![allow(dead_code)]

pub mod told;

use openswos_career_save_resource::CareerScalars;
use openswos_core::career::state::{
    CareerState, Contests, CupPick, Markets, PICK_LIST_LEN, Parked, SeasonTotals, TeamFile, Teams,
};
use openswos_core::sim::CAREER_RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::career::{self, CLUB_RECORD, ScalarField, ScalarKind, ScalarValue};
use proptest::prelude::*;
use serde_json::{Map, Value};

/// `scalars` as the table's values: each field by its name, a buffer and an array padded to its
/// field's size with zeros (upstream's globals are whole).
///
/// # Panics
///
/// When a field of ours is not one of the table's, or not of its kind.
#[must_use]
pub fn table_values(fields: &[ScalarField], scalars: &CareerScalars) -> Vec<(String, ScalarValue)> {
    let Value::Object(map) = serde_json::to_value(scalars).expect("the scalars serialise") else {
        panic!("the scalars are an object");
    };
    map.into_iter()
        .map(|(name, value)| {
            let field = fields
                .iter()
                .find(|field| field.name == name)
                .unwrap_or_else(|| panic!("{name}: not a field of the table"));
            let value = scalar_value(field, &value).unwrap_or_else(|| panic!("{name}: {value}"));
            (name, value)
        })
        .collect()
}

/// `value` as the table's value of `field`, its buffers and arrays padded to its size.
fn scalar_value(field: &ScalarField, value: &Value) -> Option<ScalarValue> {
    Some(match field.kind {
        ScalarKind::U8
        | ScalarKind::S8
        | ScalarKind::U16
        | ScalarKind::S16
        | ScalarKind::U32
        | ScalarKind::S32 => ScalarValue::Number(value.as_i64()?),
        ScalarKind::Text => ScalarValue::Bytes(
            value
                .as_str()?
                .chars()
                .map(|character| u8::try_from(u32::from(character)).ok())
                .collect::<Option<_>>()?,
        ),
        ScalarKind::Bytes => {
            let mut bytes: Vec<u8> = value
                .as_array()?
                .iter()
                .map(|byte| u8::try_from(byte.as_u64()?).ok())
                .collect::<Option<_>>()?;
            bytes.resize(field.size, 0);
            ScalarValue::Bytes(bytes)
        }
        ScalarKind::Words16 | ScalarKind::Words32 => {
            let width = if field.kind == ScalarKind::Words16 {
                2
            } else {
                4
            };
            let mut words: Vec<u32> = value
                .as_array()?
                .iter()
                .map(|word| {
                    word.as_i64().and_then(|word| {
                        u32::try_from(word)
                            .ok()
                            .or_else(|| i32::try_from(word).ok().map(i32::cast_unsigned))
                    })
                })
                .collect::<Option<_>>()?;
            words.resize(field.size / width, 0);
            ScalarValue::Words(words)
        }
    })
}

/// The table's `values` as our career scalars, the kinds of `fields`.
///
/// # Errors
///
/// When the values do not make our scalars.
pub fn scalars_of(
    fields: &[ScalarField],
    values: &[(String, ScalarValue)],
) -> Result<CareerScalars, String> {
    // Every field's key, the transfer list's among them (an option, none by default: the save
    // writes it as words or, before 2026-11-05, as bytes).
    let defaults = serde_json::to_value(CareerScalars {
        players_on_transfer_market_ids: Some(Vec::new()),
        ..CareerScalars::default()
    })
    .expect("the scalars serialise");
    let mut map = Map::new();
    for (name, value) in values {
        let Some(default) = defaults.get(name) else {
            continue;
        };
        let field = fields
            .iter()
            .find(|field| field.name == *name)
            .ok_or_else(|| format!("{name}: no field"))?;
        map.insert(name.clone(), json_value(field, value, default));
    }
    serde_json::from_value(Value::Object(map)).map_err(|error| error.to_string())
}

/// The table's `value` of `field` as our scalars' JSON (a number signed by its kind, a 32-bit
/// word as a signed one where ours is, `default` telling).
fn json_value(field: &ScalarField, value: &ScalarValue, default: &Value) -> Value {
    match value {
        ScalarValue::Number(number) => Value::from(*number),
        ScalarValue::Bytes(bytes) if field.kind == ScalarKind::Text => {
            Value::String(bytes.iter().copied().map(char::from).collect())
        }
        ScalarValue::Bytes(bytes) => {
            Value::Array(bytes.iter().map(|&byte| Value::from(byte)).collect())
        }
        ScalarValue::Words(words) => {
            let signed = default
                .as_array()
                .is_some_and(|_| field.kind == ScalarKind::Words32);
            Value::Array(
                words
                    .iter()
                    .map(|&word| {
                        if signed {
                            Value::from(word.cast_signed())
                        } else {
                            Value::from(word)
                        }
                    })
                    .collect(),
            )
        }
    }
}

/// A random value of `field`'s kind and size.
pub fn random_value(field: &ScalarField) -> BoxedStrategy<ScalarValue> {
    match field.kind {
        ScalarKind::U8 => any::<u8>()
            .prop_map(|value| ScalarValue::Number(value.into()))
            .boxed(),
        ScalarKind::S8 => any::<i8>()
            .prop_map(|value| ScalarValue::Number(value.into()))
            .boxed(),
        ScalarKind::U16 => any::<u16>()
            .prop_map(|value| ScalarValue::Number(value.into()))
            .boxed(),
        ScalarKind::S16 => any::<i16>()
            .prop_map(|value| ScalarValue::Number(value.into()))
            .boxed(),
        ScalarKind::U32 => any::<u32>()
            .prop_map(|value| ScalarValue::Number(value.into()))
            .boxed(),
        ScalarKind::S32 => any::<i32>()
            .prop_map(|value| ScalarValue::Number(value.into()))
            .boxed(),
        ScalarKind::Text => prop::collection::vec(1..=u8::MAX, 0..field.size)
            .prop_map(ScalarValue::Bytes)
            .boxed(),
        ScalarKind::Bytes => prop::collection::vec(any::<u8>(), field.size)
            .prop_map(ScalarValue::Bytes)
            .boxed(),
        ScalarKind::Words16 => {
            prop::collection::vec(any::<u16>().prop_map(u32::from), field.size / 2)
                .prop_map(ScalarValue::Words)
                .boxed()
        }
        ScalarKind::Words32 => prop::collection::vec(any::<u32>(), field.size / 4)
            .prop_map(ScalarValue::Words)
            .boxed(),
    }
}

/// A user's tactic's field (`team_tactics_user_a` to `_f`): its record's bytes.
const USER_TACTICS: &str = "team_tactics_user_";

/// A tactics record's ball-out-of-play tactics' byte, a slot of the 18.
const BALL_OUT_OF_PLAY_AT: usize = 369;

/// See [`BALL_OUT_OF_PLAY_AT`].
const SLOTS: u8 = 18;

/// Random values of all of `fields`: a user's tactic a record (its ball-out-of-play tactics a
/// slot).
pub fn random_values(fields: &[ScalarField]) -> impl Strategy<Value = Vec<(String, ScalarValue)>> {
    let names: Vec<String> = fields.iter().map(|field| field.name.clone()).collect();
    fields
        .iter()
        .map(|field| {
            let tactic = field.name.starts_with(USER_TACTICS);
            random_value(field)
                .prop_map(move |value| match value {
                    ScalarValue::Bytes(mut bytes) => {
                        if let Some(slot) = bytes.get_mut(BALL_OUT_OF_PLAY_AT).filter(|_| tactic) {
                            *slot %= SLOTS;
                        }
                        ScalarValue::Bytes(bytes)
                    }
                    other @ (ScalarValue::Number(_) | ScalarValue::Words(_)) => other,
                })
                .boxed()
        })
        .collect::<Vec<_>>()
        .prop_map(move |values| names.iter().cloned().zip(values).collect())
}

/// The oracle's scalars' fields.
#[must_use]
pub fn fields() -> Vec<ScalarField> {
    Oracle::lock().career_scalar_fields()
}

/// `state` loaded into upstream's career globals: its scalars by the table, its club's record,
/// its season's totals, its markets' records.
///
/// # Errors
///
/// When the scalars do not fit the table.
pub fn load(
    oracle: &mut Oracle,
    fields: &[ScalarField],
    state: &CareerState,
) -> Result<(), String> {
    assert_eq!(
        CLUB_RECORD, CAREER_RECORD_LEN,
        "the club's record is upstream's"
    );
    oracle.set_career_scalars(&table_values(fields, &state.scalars))?;
    let club: [u8; CLUB_RECORD] = state.club.as_slice().try_into().expect("the club's bytes");
    oracle.set_career_club(&club);
    let SeasonTotals {
        weeks_deducted,
        running_costs,
        running_costs_again,
        wages,
        gate_receipts,
        gate_receipts_again,
        match_receipts,
    } = state.season;
    oracle.set_career_season(career::SeasonTotals {
        weeks_deducted,
        running_costs,
        running_costs_again,
        wages,
        gate_receipts,
        gate_receipts_again,
        match_receipts,
    });
    let Markets {
        foreign_pool,
        transfer_pool,
        transfer_offers,
        new_job_offers,
        job_offers,
    } = &state.markets;
    oracle.set_career_markets(&(
        foreign_pool.clone(),
        *transfer_offers,
        new_job_offers.clone(),
        job_offers.clone(),
        transfer_pool.clone(),
    ));
    let Teams {
        selected,
        tmd,
        current,
        file,
        parked,
    } = &state.teams;
    let file = file
        .as_ref()
        .map(|TeamFile { number, records }| (*number, records.to_vec()));
    oracle.set_career_teams(&(selected.to_vec(), tmd.to_vec(), **current, file));
    oracle.set_parked_teams(&(parked.count, parked.records.to_vec()));
    let Contests {
        team_lists,
        dynamic,
        pick_list,
    } = &state.contests;
    oracle.set_career_contests(&(team_lists.to_vec(), *dynamic, pick_list.map(CupPick::id)));
    oracle.set_season_records(&state.seasons);
    Ok(())
}

/// The career's state as upstream's globals hold it.
///
/// # Errors
///
/// When the scalars do not make ours.
pub fn read(oracle: &mut Oracle, fields: &[ScalarField]) -> Result<CareerState, String> {
    let scalars = scalars_of(fields, &oracle.career_scalars())?;
    let club = Box::new(oracle.career_club());
    let career::SeasonTotals {
        weeks_deducted,
        running_costs,
        running_costs_again,
        wages,
        gate_receipts,
        gate_receipts_again,
        match_receipts,
    } = oracle.career_season();
    let season = SeasonTotals {
        weeks_deducted,
        running_costs,
        running_costs_again,
        wages,
        gate_receipts,
        gate_receipts_again,
        match_receipts,
    };
    let (foreign_pool, transfer_offers, new_job_offers, job_offers, transfer_pool) =
        oracle.career_markets();
    let markets = Markets {
        foreign_pool,
        transfer_pool,
        transfer_offers,
        new_job_offers,
        job_offers,
    };
    let (selected, tmd, current, file) = oracle.career_teams();
    let (count, records) = oracle.parked_teams();
    let teams = Teams {
        selected: selected.into(),
        tmd: tmd.into(),
        current: Box::new(current),
        file: file.map(|(number, records)| TeamFile {
            number,
            records: records.into(),
        }),
        parked: Parked {
            count,
            records: records.into(),
        },
    };
    let (team_lists, dynamic, ids) = oracle.career_contests();
    let mut pick_list = [CupPick::Empty; PICK_LIST_LEN];
    for (pick, id) in pick_list.iter_mut().zip(ids) {
        *pick = CupPick::of_id(id).ok_or_else(|| format!("a pick of no contest: {id}"))?;
    }
    Ok(CareerState {
        scalars,
        club,
        season,
        markets,
        teams,
        contests: Contests {
            team_lists: team_lists.into(),
            dynamic,
            pick_list,
        },
        seasons: oracle.season_records().into(),
        world: Default::default(),
    })
}

/// A career of random `values` and `club`, as upstream's globals hold them once set (its
/// overlapping fields agreeing, as a career's do), its season's totals as they were.
///
/// # Errors
///
/// When the values do not fit the table or make ours.
pub fn normalized(
    oracle: &mut Oracle,
    fields: &[ScalarField],
    (values, club): (&[(String, ScalarValue)], &[u8; CLUB_RECORD]),
) -> Result<CareerState, String> {
    oracle.set_career_scalars(values)?;
    let read_back = oracle.career_scalars();
    oracle.set_career_scalars(&read_back)?;
    oracle.set_career_club(club);
    read(oracle, fields)
}
