//! Our other confederations' cups' main rounds' records as upstream lays them (src/conti_season.c
//! `make_main`'s `s_groups` over `_euroCup`, `s_knockout` over `_cupWinnersCup`): each written
//! over its template's header's bytes, as upstream copies the template first.

use openswos_core::competition::cup::CupRecord;
use openswos_core::competition::tournament::{ROUND_RULES, SEEDS, TournamentRecord};
use openswos_oracle::conti_season::RecordBytes;

/// A tournament's header's stages' first byte (`rounds`).
const STAGES_AT: usize = 15;

/// A tournament's header's bytes from `seedReorderFlag` to its stages' count.
const TOURNAMENT_FIELDS: std::ops::Range<usize> = 8..15;

/// A cup's header's bytes from `seedReorderFlag` to its rounds' captions' base.
const CUP_FIELDS: std::ops::Range<usize> = 8..14;

/// A record's id's byte (`compId`).
const COMP_ID_AT: usize = 0;

/// A record's months' bytes (`beginMonth`, `endMonth`).
const MONTHS_AT: [usize; 2] = [3, 4];

/// A record's seed list (`teamSeedList[32]`) of `teams` (ours), none past them.
pub fn seeds(teams: &[u16]) -> Vec<[u8; 2]> {
    (0..SEEDS)
        .map(|index| teams.get(index).copied().unwrap_or(0).to_be_bytes())
        .collect()
}

/// A group stage's `record` named `names`, over its template tournament's bytes `template`.
pub fn groups_bytes(
    template: &RecordBytes,
    record: &TournamentRecord,
    names: &[String; 2],
) -> RecordBytes {
    let mut header = template.header.clone();
    header[COMP_ID_AT] = record.comp_id;
    header[MONTHS_AT[0]] = record.begin_month.cast_unsigned();
    header[MONTHS_AT[1]] = record.end_month.cast_unsigned();
    header[TOURNAMENT_FIELDS].copy_from_slice(&[
        record.seed_reorder.cast_unsigned(),
        record.seeding_type.cast_unsigned(),
        record.menu_state.cast_unsigned(),
        record.play_each_team.cast_unsigned(),
        record.away_goals_mode.cast_unsigned(),
        record.substitutes,
        record.stage_count.cast_unsigned(),
    ]);
    header[STAGES_AT..].copy_from_slice(&record.stages);
    RecordBytes {
        header,
        round_rules: record.round_rules,
        names: names.clone().map(String::into_bytes),
        seeds: record.seeds.clone(),
    }
}

/// A knockout's `record` of clubs `teams` named `names`, over its template cup's bytes
/// `template`.
pub fn knockout_bytes(
    template: &RecordBytes,
    (record, teams): (&CupRecord, &[u16]),
    names: &[String; 2],
) -> RecordBytes {
    let mut header = template.header.clone();
    header[COMP_ID_AT] = record.comp_id;
    header[MONTHS_AT[0]] = record.begin_month.cast_unsigned();
    header[MONTHS_AT[1]] = record.end_month.cast_unsigned();
    header[CUP_FIELDS].copy_from_slice(&[
        record.seed_reorder.cast_unsigned(),
        record.num_rounds_override.cast_unsigned(),
        record.teams.cast_unsigned(),
        record.away_goals_mode.cast_unsigned(),
        record.substitutes,
        record.round_string_base.cast_unsigned(),
    ]);
    let mut round_rules = [0; ROUND_RULES];
    for (rule, &ours) in round_rules.iter_mut().zip(&record.round_rules) {
        *rule = ours;
    }
    RecordBytes {
        header,
        round_rules,
        names: names.clone().map(String::into_bytes),
        seeds: seeds(teams),
    }
}
