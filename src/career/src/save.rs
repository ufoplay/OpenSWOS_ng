//! A career's save (docs/PLAN.md M7 #10a; upstream src/save_format_json.c `SaveJson_WriteCareer`,
//! `SaveJson_LoadCareer`): the career's state to and from the save's model
//! (`openswos_career_save_resource::CareerSave`), field by field as upstream's writer and loader
//! map them.

pub mod competition;
pub mod conti;
pub mod continuation;
pub mod cups;
pub mod play_offs;
pub mod pools;
pub mod records;
pub mod rows;
pub mod slots;
pub mod uefa;
pub mod world_career;
pub mod world_check;

use thiserror::Error;

use openswos_career_save_resource::{
    CareerKind, CareerSave, CareerScalars, CompCopyDynamic, ExactContinuation, NATIONAL_FILES,
    SavePlayer, SaveTeam, SeasonInformation,
};
use openswos_save_json_resource::{SaveString, SchemaVersion};
use openswos_team_resource::{
    COACH_NAME_LEN, PLAYER_NAME_LEN, PLAYER_RECORD_LEN, TEAM_HEADER_LEN, TEAM_NAME_LEN,
};

use self::records::{
    SaveRecordError, job_offer, job_record, market_player, market_record, offer_record,
    player_record, save_player, save_team, team_record, transfer_offer,
};
use self::slots::{
    comp_slots, competition_overrides, context_stage, league_rows, load_primary_standings,
    primary_stage,
};
use super::calendar::KEY_CACHE_SAVED;
use super::european_entries::TMD_POOL;
use super::params::{FOREIGN_LISTING, SEASONS, TRANSFER_LIST};
use super::season_scratch::GLOBAL_TEAM_NUMBERS;
use super::selection::SELECTED_TEAMS;
use super::slots::{CareerSlot, SlotError, primary_lists};
use super::state::{
    CareerState, Contests, CupPick, JOB_OFFER_LEN, Markets, ORIGINAL_JOB_OFFERS, PICK_LIST_LEN,
    Parked, SeasonTotals, TRANSFER_OFFER_LEN, TRANSFER_OFFERS, Teams, WorldParts,
};
use super::uefa_qualifying::UefaQualifying;
use super::world_components::WorldSession;
use crate::market::foreign::MARKET_PLAYER_AT;
use crate::match_stats::{AGGREGATE_AT, GOALS_AT, PENALTIES_AT};
use openswos_competition::league::split::{HEAD_TO_HEAD, Split, SplitState};
use openswos_competition::league_playoffs::season_end::SeasonEndState;
use openswos_competition::rules_library::Knockouts;
use openswos_competition::running::{NAME_LEN, NAME_POINTER, NAMED};
use openswos_competition::slot_cups::SlotCupsState;
use openswos_competition::tournament::STATE_LEN;
use openswos_competition::world_playoff::UnknownKind;
use openswos_sim::{CAREER_RECORD_LEN, ModRules, RECORD_LEN};

/// The seasons' rows a save writes at least (`SAVE_SI_ENTRY_COUNT`; at most a career's most
/// seasons, `CAREER_MAX_SEASONS`).
const SEASON_ROWS: usize = 35;

/// The seasons of a career that writes no `career_years` (the original's 20).
const ORIGINAL_SEASONS: u16 = 20;

/// No current competition's country (`primary_country_code` 0xFF).
const NO_COUNTRY: u8 = u8::MAX;

/// The calendar's bytes (`TSKC_SIZE`), an entry's stride's and its matches' offsets, its
/// matches' (`TSKC_GAMEREC_OFF`), a match's bytes and its scores' offsets (packed goals, the
/// aggregate, the shoot-out's).
const CACHE_LEN: usize = KEY_CACHE_SAVED;

/// See [`CACHE_LEN`].
const STRIDE_AT: usize = 2;

/// See [`CACHE_LEN`].
const MATCHES_AT: usize = 5;

/// See [`CACHE_LEN`].
const GAMES_AT: usize = 0x0A;

/// See [`CACHE_LEN`].
const GAME_LEN: usize = 12;

/// An entry's strides the walk takes (`KEYCACHE_STRIDE_MIN`, `KEYCACHE_STRIDE_MAX`).
const STRIDES: std::ops::RangeInclusive<u16> = 10..=298;

/// The career contests' copies' dynamic bytes, in the career's `dynamic` order: the World Cup's
/// qualifying group 8's teams, Oceania's qualification's.
const WC_GROUP8: usize = 0;

/// See [`WC_GROUP8`].
const OCEANIA: usize = 1;

/// The original's length of the league offsets (`_diyLeagueSeasonStateTable`: 96/97's 2000
/// global team numbers), a list a bigger build grows (`emitted_len`'s `grown`, with the foreign
/// market's listing and the players on the transfer market, the params' originals).
const LEAGUE_OFFSETS: usize = 2000;

/// `list` cut to its `original` length when nothing past it is in use (`emitted_len`).
fn trimmed<T: Default + PartialEq>(list: &mut Vec<T>, original: usize) {
    if list
        .get(original..)
        .is_some_and(|rest| rest.iter().all(|entry| *entry == T::default()))
    {
        list.truncate(original);
    }
}

/// The scalars as the save writes them (`emit_scalar_table`): the lists a bigger build grows
/// at the original's lengths unless an entry past them is in use, so a career's save is the
/// one it always was; the calendar's key cache its field's bytes. Faithful to the original:
/// a cache grown past them for an entry's room is cut, the entries past them lost.
fn saved_scalars(scalars: &CareerScalars) -> CareerScalars {
    let mut saved = scalars.clone();
    saved.team_selection_key_cache.truncate(CACHE_LEN);
    for context in [
        &mut saved.primary_competition_context,
        &mut saved.competition_context,
        &mut saved.tertiary_competition_context,
        &mut saved.diy_competition_context,
        &mut saved.euro_cups_competition_context,
    ] {
        marked(context);
    }
    marked_lists(&mut saved);
    trimmed(&mut saved.diy_league_season_state_table, LEAGUE_OFFSETS);
    trimmed(
        &mut saved.foreign_market_players,
        usize::from(FOREIGN_LISTING.0) * LISTING_SLOT,
    );
    if let Some(listed) = saved.players_on_transfer_market_ids.as_mut() {
        trimmed(listed, usize::from(TRANSFER_LIST.0));
    }
    saved
}

/// A slot's name pointers' offsets, its header's and its stage's (`namePtr`, `stageSnapshot`'s).
const NAME_POINTERS: [usize; 2] = [NAME_POINTER.start, STATE_LEN + NAME_POINTER.start];

/// A slot's name pointers, its header's and its stage's (`namePtr`, `stageSnapshot`'s), as the
/// save writes them: 1 when set, 0 when not.
fn marked(context: &mut [u8]) {
    for start in NAME_POINTERS {
        let Some(pointer) = context.get_mut(start..start + NAME_POINTER.len()) else {
            continue;
        };
        let mark = if pointer.iter().any(|&byte| byte != 0) {
            NAMED
        } else {
            0
        };
        pointer.copy_from_slice(&mark.to_le_bytes());
    }
}

/// The primary slot's team lists as the save writes them, its marked image's bytes where they
/// cover its name pointers: upstream marks the pointers in memory (`SaveJson_WriteCareer`,
/// before `emit_scalar_table`) and the lists are views of the same buffer.
fn marked_lists(scalars: &mut CareerScalars) {
    let (primary, lists) = primary_lists(scalars);
    for (at, list) in lists {
        for byte in NAME_POINTERS
            .into_iter()
            .flat_map(|start| start..start + NAME_POINTER.len())
        {
            let in_list = byte.checked_sub(at).and_then(|index| list.get_mut(index));
            if let (Some(listed), Some(&mark)) = (in_list, primary.get(byte)) {
                *listed = mark;
            }
        }
    }
}

/// A slot's competition's name (`tourn.header.competitionName[36]`, its first bytes').
const SLOT_NAME: std::ops::Range<usize> = 4..4 + NAME_LEN;

/// A team record's name and coach (`teamName[17]` at 5, `coachName[23]` at 36).
const TEAM_NAME: std::ops::Range<usize> = 5..5 + TEAM_NAME_LEN;

/// See [`TEAM_NAME`].
const COACH_NAME: std::ops::Range<usize> = 36..36 + COACH_NAME_LEN;

/// A player record's name as the save writes it (`playerName` at 3, its 22 characters: byte 25
/// is the name's end or a look).
const PLAYER_NAME: std::ops::Range<usize> = 3..3 + PLAYER_NAME_LEN - 1;

/// A string's bytes past its first NUL zeroed, as the writer's string emitter leaves them
/// (`jb_key_str`).
fn cleared(bytes: &mut [u8]) {
    if let Some(end) = bytes.iter().position(|&byte| byte == 0) {
        bytes[end..].fill(0);
    }
}

/// A player record as the writer leaves it (`jb_player`): its name's tail cleared.
fn player_written(record: &mut [u8]) {
    cleared(&mut record[PLAYER_NAME]);
}

/// A team record as the writer leaves it (`emit_team_file_ex_body`): its name's, its coach's
/// and its players' names' tails cleared.
fn team_written(record: &mut [u8]) {
    cleared(&mut record[TEAM_NAME]);
    cleared(&mut record[COACH_NAME]);
    let (players, _) = record[TEAM_HEADER_LEN..RECORD_LEN].as_chunks_mut::<PLAYER_RECORD_LEN>();
    players.iter_mut().for_each(|player| player_written(player));
}

/// The career as upstream's writer leaves it (`SaveJson_WriteCareer`). Faithful to the original:
/// writing a string clears its bytes past its NUL in memory (`jb_key_str`), so a save changes the
/// career: the four slots' names (written before the slots' images, which the save then holds so),
/// the teams written (the club's and the current team's with their reserves, the selection, the
/// parked one, the market's) and the foreign market's players.
fn written(state: &mut CareerState) {
    let scalars = &mut state.scalars;
    for context in [
        &mut scalars.primary_competition_context,
        &mut scalars.competition_context,
        &mut scalars.tertiary_competition_context,
        &mut scalars.euro_cups_competition_context,
    ] {
        if let Some(name) = context.get_mut(SLOT_NAME) {
            cleared(name);
        }
    }
    for club in [&mut state.club, &mut state.teams.current] {
        let (team, reserves) = club.split_at_mut(RECORD_LEN);
        team_written(team);
        let (reserves, _) = reserves.as_chunks_mut::<PLAYER_RECORD_LEN>();
        reserves
            .iter_mut()
            .for_each(|player| player_written(player));
    }
    let selected = usize::from(scalars.num_selected_teams_inner);
    let tmd = usize::from(scalars.tmd_team_count);
    let parked = usize::from(state.teams.parked.count);
    let parked = if parked > SELECTED_TEAMS { 0 } else { parked };
    let teams = &mut state.teams;
    for (records, count) in [
        (&mut teams.selected, selected),
        (&mut teams.parked.records, parked),
        (&mut teams.tmd, tmd),
    ] {
        records
            .iter_mut()
            .take(count)
            .for_each(|record| team_written(record));
    }
    for record in &mut state.markets.foreign_pool {
        player_written(&mut record[MARKET_PLAYER_AT..]);
    }
}

/// What a save holds of the world, not of the career's state: the world's tag (`World_Tag`),
/// its national teams' files' sizes (every world's but World 1996-97's), the current
/// competition's country (its record's `teamNumber`, none without one), the career's seasons
/// (`_careerParams.num_seasons`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveWorld<'a> {
    /// The world's tag.
    pub tag: &'a [u8],
    /// Its national teams' files' sizes.
    pub national_files: Option<[i32; NATIONAL_FILES]>,
    /// The current competition's country.
    pub country: Option<u8>,
    /// The career's seasons.
    pub seasons: u16,
    /// The world's Super Cups (its data's; none writes no `world_supercup`).
    pub super_cups: usize,
    /// The world has a level's cup (its data's; it writes `world_cupd`).
    pub level_cup: bool,
    /// The world's split leagues (its data's): the head-to-head points one still to come takes
    /// are kept, `split_head_to_head`, which upstream's writer leaves out.
    pub splits: &'a [Split],
    /// The match rules the world plays now (each while the world plays it and its setting is
    /// on: `world_rules`'s).
    pub rules: ModRules,
    /// What the career keeps to go on exactly, with `[career] exact_continuation` on
    /// ([`continuation::exact_continuation`]); none written otherwise.
    pub exact: Option<&'a ExactContinuation>,
}

/// Why a career's state is no save.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SaveError {
    /// A slot of another length.
    #[error(transparent)]
    Slot(#[from] SlotError),
    /// A record of none of the save's.
    #[error(transparent)]
    Record(#[from] SaveRecordError),
    /// Fewer records than counted.
    #[error("{0}: fewer records than counted")]
    Counted(&'static str),
    /// A competition of a negative count of teams (which upstream's writer writes as an
    /// unsigned number the save's format does not hold).
    #[error("a competition of {0} teams")]
    Teams(i16),
}

/// A team's record and its 16 reserves (a career club's buffer, `TeamFileEx` and the players
/// past it).
fn team_and_reserves(
    record: &[u8; CAREER_RECORD_LEN],
) -> Result<(SaveTeam, Vec<SavePlayer>), SaveError> {
    let (team, reserves) = record.split_at(RECORD_LEN);
    let team: &[u8; RECORD_LEN] = team.try_into().expect("a team's record");
    let (reserves, _) = reserves.as_chunks::<PLAYER_RECORD_LEN>();
    let reserves = reserves.iter().map(save_player).collect::<Result<_, _>>()?;
    Ok((save_team(team)?, reserves))
}

/// The first `count` of `records`, each saved.
fn teams(
    records: &[[u8; RECORD_LEN]],
    count: usize,
    what: &'static str,
) -> Result<Vec<SaveTeam>, SaveError> {
    records
        .get(..count)
        .ok_or(SaveError::Counted(what))?
        .iter()
        .map(|record| Ok(save_team(record)?))
        .collect()
}

/// The calendar's entries' strides and their matches' scores (`emit_cache_strides`): each
/// entry counted in turn, its stride read, the walk stopped at an entry past the calendar's
/// bytes or of a stride out of the strides' range (its stride written first, its scores none).
fn cache_walk(cache: &[u8], count: u16) -> (Vec<u16>, Vec<[u16; 3]>) {
    let word = |at: usize| u16::from_le_bytes([cache[at], cache[at + 1]]);
    let entries = usize::from(count.cast_signed().max(0).cast_unsigned());
    let mut strides = Vec::new();
    let mut at = 0;
    for _ in 0..entries {
        if at + STRIDE_AT + 2 > CACHE_LEN.min(cache.len()) {
            break;
        }
        let stride = word(at + STRIDE_AT);
        strides.push(stride);
        if !STRIDES.contains(&stride) {
            break;
        }
        at += usize::from(stride);
    }
    let mut scores = Vec::new();
    let mut at = 0;
    for _ in 0..entries {
        if at + MATCHES_AT + 1 > CACHE_LEN.min(cache.len()) {
            break;
        }
        let stride = word(at + STRIDE_AT);
        if !STRIDES.contains(&stride) {
            break;
        }
        for game in 0..usize::from(cache[at + MATCHES_AT]) {
            let record = at + GAMES_AT + game * GAME_LEN;
            if record + GAME_LEN > CACHE_LEN.min(cache.len()) {
                break;
            }
            scores.push([
                word(record + GOALS_AT),
                word(record + AGGREGATE_AT),
                word(record + PENALTIES_AT),
            ]);
        }
        at += usize::from(stride);
    }
    (strides, scores)
}

/// The career `state` as upstream's writer saves it (`SaveJson_WriteCareer`, which leaves it
/// `written`: its strings' tails cleared), of the world
/// `world`: its header, its seasons' rows (35 at least, its seasons' at most 40), its scalars, its
/// slots and their tables, its calendar's walk, its teams (the club's and the current team's
/// reserves apart), its markets and offers (the job offers' queues 5 at least), a national
/// coach's pick list. A world's own parts (its cups, pools, coefficients, …), the exact
/// continuation and the mods' sections are none.
///
/// # Errors
///
/// A [`SaveError`].
pub fn to_save(state: &mut CareerState, world: &SaveWorld<'_>) -> Result<CareerSave, SaveError> {
    written(state);
    let state = &*state;
    let scalars = &state.scalars;
    // A world other than the original's: upstream writes its national files, its cups'
    // seasons and its European title holders alike (`World_Current() != WORLD_9697`).
    let own = world.national_files.is_some();
    let rows = usize::from(world.seasons).clamp(SEASON_ROWS, usize::from(SEASONS.1));
    let season_informations = state
        .seasons
        .get(..rows)
        .ok_or(SaveError::Counted("season_informations"))?
        .to_vec();
    let buffer = |slot: CareerSlot| slot.buffer(state);
    let primary = buffer(CareerSlot::Primary)?;
    let stage = primary_stage(&primary);
    let context = |slot: CareerSlot| -> Result<_, SaveError> { Ok(context_stage(&buffer(slot)?)) };
    let rows_of = |slot: CareerSlot| -> Result<_, SaveError> {
        Ok(league_rows(&buffer(slot)?.competition()))
    };
    let [secondary, tertiary, diy, euro] = [
        CareerSlot::Secondary,
        CareerSlot::Tertiary,
        CareerSlot::Diy,
        CareerSlot::EuroCups,
    ]
    .map(|slot| (context(slot), rows_of(slot)));
    let (secondary, secondary_rows) = (secondary.0?, secondary.1?);
    let (tertiary, tertiary_rows) = (tertiary.0?, tertiary.1?);
    let (diy, diy_rows) = (diy.0?, diy.1?);
    let (euro, euro_rows) = (euro.0?, euro.1?);
    let (cache_strides, cache_scores) = cache_walk(
        &scalars.team_selection_key_cache,
        scalars.team_selection_key_cache_count,
    );
    let (career_team, career_team_reserves) = team_and_reserves(&state.club)?;
    let (current_team, current_team_reserves) = team_and_reserves(&state.teams.current)?;
    let selected = usize::from(scalars.num_selected_teams_inner);
    let parked = &state.teams.parked;
    let parked_count = usize::from(parked.count);
    let selected_teams_parked = if parked_count == 0 || parked_count > SELECTED_TEAMS {
        None
    } else {
        Some(teams(
            &parked.records,
            parked_count,
            "selected_teams_parked",
        )?)
    };
    let markets = &state.markets;
    let queue = |records: &[[u8; JOB_OFFER_LEN]], count: u16| {
        let len = usize::from(count).max(ORIGINAL_JOB_OFFERS);
        records
            .get(..len)
            .map(|records| records.iter().map(job_offer).collect::<Vec<_>>())
            .ok_or(SaveError::Counted("job_offers"))
    };
    let national = scalars.is_national_selector != 0;
    let cup_pick_list = national.then(|| state.contests.pick_list.map(CupPick::id).to_vec());
    let dynamic = state.contests.dynamic;
    let split = |stage: Option<slots::Stage<_>>| match stage {
        Some(stage) => (Some(stage.slot), Some(stage.cupfull), stage.standings),
        None => (None, None, None),
    };
    let (
        secondary_comp_slot_stage,
        secondary_comp_slot_stage_cupfull,
        secondary_comp_slot_stage_standings,
    ) = split(secondary);
    let (
        tertiary_comp_slot_stage,
        tertiary_comp_slot_stage_cupfull,
        tertiary_comp_slot_stage_standings,
    ) = split(tertiary);
    let (diy_comp_slot_stage, diy_comp_slot_stage_cupfull, diy_comp_slot_stage_standings) =
        split(diy);
    let (euro_comp_slot_stage, euro_comp_slot_stage_cupfull, euro_comp_slot_stage_standings) =
        split(euro);
    let (comp_slot_stage, comp_slot_stage_cupfull, stage_standings, scores) = match stage {
        Some(stage) => (
            Some(stage.slot),
            Some(stage.cupfull),
            stage.standings,
            stage.scores,
        ),
        None => (None, None, None, None),
    };
    let [stage_score_tab, stage_score_agg, stage_score_pen] = match scores {
        Some([tab, agg, pen]) => [Some(tab), Some(agg), Some(pen)],
        None => [None, None, None],
    };
    let (conti_holders, conti_edition) = conti::conti(&state.world.conti).unzip();
    Ok(CareerSave {
        schema_version: SchemaVersion,
        file_kind: CareerKind,
        world: Some(SaveString(world.tag.to_vec())),
        num_selected_teams: scalars.num_selected_teams_inner,
        national_files: world.national_files,
        season_informations,
        primary_country_code: world.country.unwrap_or(NO_COUNTRY),
        career_years: (world.seasons != ORIGINAL_SEASONS).then_some(world.seasons),
        career_scalars: saved_scalars(scalars),
        competition_overrides: competition_overrides(&primary.competition()),
        comp_copy_dynamic: CompCopyDynamic {
            wc_group8_teams: dynamic[WC_GROUP8],
            oceania_qual_teams: dynamic[OCEANIA],
        },
        comp_copy_teamlists: state.contests.team_lists.to_vec(),
        comp_slots: comp_slots(state)?,
        comp_slot_stage,
        comp_slot_stage_cupfull,
        stage_standings,
        stage_score_tab,
        stage_score_agg,
        stage_score_pen,
        secondary_comp_slot_stage,
        secondary_comp_slot_stage_cupfull,
        secondary_comp_slot_stage_standings,
        tertiary_comp_slot_stage,
        tertiary_comp_slot_stage_cupfull,
        tertiary_comp_slot_stage_standings,
        diy_comp_slot_stage,
        diy_comp_slot_stage_cupfull,
        diy_comp_slot_stage_standings,
        euro_comp_slot_stage,
        euro_comp_slot_stage_cupfull,
        euro_comp_slot_stage_standings,
        secondary_league_rows: secondary_rows,
        tertiary_league_rows: tertiary_rows,
        diy_league_rows: diy_rows,
        euro_league_rows: euro_rows,
        cache_strides,
        cache_scores,
        career_team,
        current_team,
        selected_teams: teams(&state.teams.selected, selected, "selected_teams")?,
        selected_teams_parked,
        tmd_teams: teams(
            &state.teams.tmd,
            usize::from(scalars.tmd_team_count),
            "tmd_teams",
        )?,
        team_pools: pools::team_pools(&state.world.pools),
        world_cups: own.then(|| cups::cups(&state.world.cups)),
        world_cupd: world
            .level_cup
            .then(|| cups::level_cup(&state.world.slot_cups.level_cup)),
        world_supercup: cups::super_cups(&state.world.slot_cups.super_cup, world.super_cups),
        cup_record: cups::cup_record(&state.world.summary),
        world_playoff: play_offs::play_off(&state.world.play_off),
        stage_titles: play_offs::stage_titles(&state.world.stage_titles),
        euro_title_holders: own.then(|| cups::title_holders(&state.world.title_holders)),
        season_winners: play_offs::season_winners(&state.world.season_end.winners),
        ic2026: cups::first_season_cup(&state.world.slot_cups.first_season_cup),
        retired_rows: rows::retired_rows(&state.world.retired_rows),
        season_extra_lines: rows::season_extra_lines(&state.world.season_extras),
        uefa_coef: uefa::uefa_coef(&state.world.coefficients),
        uefa_prizes: own.then(|| world_career::uefa_prizes(&state.world.money.prizes)),
        ffp: own.then(|| world_career::ffp(&state.world.money.fair_play)),
        cpu_replacements: own
            .then(|| world_career::cpu_replacements(&state.world.squads.replacements)),
        squad_extras: own.then(|| world_career::squad_extras(&state.world.squads.departed)),
        b_team: own.then(|| world_career::b_team(&state.world.squads.b_team)),
        world_rules: own.then(|| world_career::world_rules(&world.rules, &state.world.keepers)),
        exact_continuation: world.exact.cloned(),
        cup_pick_list,
        uefa_qualifying: uefa::uefa_qualifying(
            &state.world.coefficients,
            &state.world.qualifying.state,
        ),
        league_stages: play_offs::league_stages(&state.world.split.stages),
        state_pools: pools::state_pools(&state.world.states),
        promedio: play_offs::promedio(&state.world.season_end.promedio),
        conti_holders,
        conti_edition,
        split_head_to_head: state
            .world
            .split
            .head_to_head_to_come(world.splits, &primary.competition())
            .map(<[u8]>::to_vec),
        career_foreign_market_players: markets
            .foreign_pool
            .iter()
            .map(market_player)
            .collect::<Result<_, _>>()?,
        transfer_offer_table: markets.transfer_offers.iter().map(transfer_offer).collect(),
        new_job_offers: queue(&markets.new_job_offers, scalars.num_new_job_offers)?,
        job_offers: queue(&markets.job_offers, scalars.num_job_offers)?,
        career_team_reserves,
        current_team_reserves,
        mods: None,
    })
}

/// The bytes of a foreign market's listing's slot (`CAREER_MARKET_ENTRY_SIZE`: its team's word,
/// its player's place, a pad).
const LISTING_SLOT: usize = 4;

/// Why a save is no career's state.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LoadError {
    /// More records than the career holds.
    #[error("{0}: more records than the career holds")]
    TooMany(&'static str),
    /// Not the transfer offers' five records.
    #[error("{0} transfer offers, not the table's {TRANSFER_OFFERS}")]
    Offers(usize),
    /// A slot's image.
    #[error(transparent)]
    Slot(#[from] SlotError),
    /// The career club's play-off's kind.
    #[error(transparent)]
    PlayOff(#[from] UnknownKind),
    /// A byte of no code of its field.
    #[error("{what}: {code} is none of its codes")]
    Code {
        /// The field.
        what: &'static str,
        /// The byte.
        code: u8,
    },
    /// A pooled country's state saved twice.
    #[error("the team pools: a country's state twice")]
    PoolTwice,
    /// Made in another world (upstream's `save_world_ok`).
    #[error("the save was made in another world")]
    OtherWorld,
    /// Made with other national teams' files' sizes (upstream's `save_national_ok`).
    #[error("national teams' file {file}: {saved} teams saved, {now} in the game")]
    NationalFiles {
        /// The file.
        file: u8,
        /// Its size in the save.
        saved: i32,
        /// Its size in the game.
        now: i32,
    },
}

/// A flag's byte: 0 or 1, `what`'s.
///
/// # Errors
///
/// [`LoadError::Code`] for another.
fn flag(byte: u8, what: &'static str) -> Result<bool, LoadError> {
    match byte {
        0 => Ok(false),
        1 => Ok(true),
        code => Err(LoadError::Code { what, code }),
    }
}

/// `storage` from `saved`, as far as either reaches.
fn prefix<T: Copy + Into<U>, U>(storage: &mut [U], saved: &[T]) {
    for (value, &held) in storage.iter_mut().zip(saved) {
        *value = held.into();
    }
}

/// `list` grown with defaults to `len` (a list a save writes shorter than its storage: the
/// rest zero, as upstream's loader reads either length).
fn grown<T: Default + Clone>(list: &mut Vec<T>, len: usize) {
    if list.len() < len {
        list.resize(len, T::default());
    }
}

/// The career league's head-to-head points of a save's `saved`, the rest zero; all zero when it
/// holds none (a save of upstream's, or of no split to come).
///
/// # Errors
///
/// [`LoadError::TooMany`] for more than a split's.
fn head_to_head(saved: Option<&[u8]>) -> Result<[u8; HEAD_TO_HEAD], LoadError> {
    let saved = saved.unwrap_or_default();
    let mut points = [0; HEAD_TO_HEAD];
    points
        .get_mut(..saved.len())
        .ok_or(LoadError::TooMany("split_head_to_head"))?
        .copy_from_slice(saved);
    Ok(points)
}

/// `records`, padded with zeroed ones to `len`.
///
/// # Errors
///
/// [`LoadError::TooMany`] past `len`.
fn padded<const N: usize>(
    records: Vec<[u8; N]>,
    len: usize,
    what: &'static str,
) -> Result<Vec<[u8; N]>, LoadError> {
    if records.len() > len {
        return Err(LoadError::TooMany(what));
    }
    let mut records = records;
    records.resize(len, [0; N]);
    Ok(records)
}

/// A career club's buffer of saved team `team` and its `reserves` (16).
fn club_record(
    team: &SaveTeam,
    reserves: &[SavePlayer],
) -> Result<Box<[u8; CAREER_RECORD_LEN]>, LoadError> {
    let mut record = Box::new([0; CAREER_RECORD_LEN]);
    record[..RECORD_LEN].copy_from_slice(&team_record(team));
    let (room, _) = record[RECORD_LEN..].as_chunks_mut::<PLAYER_RECORD_LEN>();
    if reserves.len() > room.len() {
        return Err(LoadError::TooMany("reserves"));
    }
    for (slot, player) in room.iter_mut().zip(reserves) {
        *slot = player_record(player);
    }
    Ok(record)
}

/// Saved teams `teams` as records, padded to `len`.
fn team_records(
    teams: &[SaveTeam],
    len: usize,
    what: &'static str,
) -> Result<Vec<[u8; RECORD_LEN]>, LoadError> {
    padded(teams.iter().map(team_record).collect(), len, what)
}

/// The seasons of the career a save `save` holds (`SaveJson_LoadCareer`'s CAREER YEARS, which
/// its loader sets `_careerParams.num_seasons` to): its `career_years`, the original's 20 when
/// it writes none; more than the season it is in (so one at least), at most a career's most.
#[must_use]
pub fn career_years(save: &CareerSave) -> u16 {
    let years = save.career_years.unwrap_or(ORIGINAL_SEASONS);
    let current = save.career_scalars.current_season_showing;
    years.max(current.saturating_add(1)).min(SEASONS.1)
}

/// The career contests' table's entries upstream's loader takes a pick list's index below
/// (`CAREER_CONTESTS_CAP`, include/competition_data.h).
const CAREER_CONTESTS_CAP: i32 = 48;

/// Whether a save keeps a national coach's pick list as upstream's loader takes it (its
/// `s_cupPickLoaded`): a national coach's load that keeps none restores his
/// ([`after_load`](crate::new_season::loaded::after_load)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedPicks {
    /// It keeps one ([`saved_pick_list`]).
    Kept,
    /// It keeps none, or one upstream's loader does not take.
    Lost,
}

impl SavedPicks {
    /// Whether `save` keeps its pick list ([`saved_pick_list`]).
    #[must_use]
    pub fn of(save: &CareerSave) -> Self {
        if saved_pick_list(save).is_some() {
            Self::Kept
        } else {
            Self::Lost
        }
    }
}

/// The pick list `save` keeps, as upstream's loader takes it (`SaveJson_LoadCareer`'s
/// `cup_pick_list`): its first [`PICK_LIST_LEN`] ids, each none (-3), a mark or a career
/// contest's index below [`CAREER_CONTESTS_CAP`]; none when it keeps none, a shorter list or
/// another id (upstream's -4, a pointer of no contest's copy, among them).
#[must_use]
pub fn saved_pick_list(save: &CareerSave) -> Option<[CupPick; PICK_LIST_LEN]> {
    let ids = save.cup_pick_list.as_ref()?.get(..PICK_LIST_LEN)?;
    let taken = CupPick::Empty.id()..CAREER_CONTESTS_CAP;
    let mut picks = [CupPick::Empty; PICK_LIST_LEN];
    for (pick, &id) in picks.iter_mut().zip(ids) {
        *pick = CupPick::of_id(id).filter(|_| taken.contains(&id))?;
    }
    Some(picks)
}

/// The save `save` as the career's state (`SaveJson_LoadCareer`, a save of upstream's own
/// layout): its scalars (the lists a bigger build grows to their storage, the rest zero), its
/// seasons' rows (to the most a career holds), its teams' records (the selection and the
/// market's to their tables', the club's and the current team's buffers with their reserves),
/// its markets' and offers' records, its contests' copies as their `templates` make them
/// (`reconstruct_comp_copy_region_from_templates`, the world's
/// [`template_contests`](super::opening::template_contests)), each list overlaid by the save's
/// as far as it reaches within its template's room, the save's dynamic bytes and a national
/// coach's pick list ([`saved_pick_list`]; none otherwise: a club's career draws none, and a
/// national coach's lost is restored after); the season's running totals,
/// which the save leaves, zero; no team file loaded, no transfer pool. A tournament primary's
/// stage of groups takes the save's standings as upstream's loader lays them
/// ([`load_primary_standings`]).
///
/// # Errors
///
/// A [`LoadError`].
pub fn from_save(save: &CareerSave, templates: Contests) -> Result<CareerState, LoadError> {
    let mut scalars = save.career_scalars.clone();
    grown(
        &mut scalars.diy_league_season_state_table,
        GLOBAL_TEAM_NUMBERS,
    );
    grown(
        &mut scalars.foreign_market_players,
        usize::from(FOREIGN_LISTING.1) * LISTING_SLOT,
    );
    if let Some(listed) = scalars.players_on_transfer_market_ids.as_mut() {
        grown(listed, usize::from(TRANSFER_LIST.1));
    }
    let mut seasons = save.season_informations.clone();
    if seasons.len() > usize::from(SEASONS.1) {
        return Err(LoadError::TooMany("season_informations"));
    }
    seasons.resize(usize::from(SEASONS.1), SeasonInformation::default());
    let parked = match &save.selected_teams_parked {
        Some(teams) => Parked {
            count: u16::try_from(teams.len()).map_err(|_| LoadError::TooMany("parked"))?,
            records: team_records(teams, SELECTED_TEAMS, "selected_teams_parked")?.into(),
        },
        None => Parked {
            count: 0,
            records: vec![[0; RECORD_LEN]; SELECTED_TEAMS].into(),
        },
    };
    let transfer_offers: [[u8; TRANSFER_OFFER_LEN]; TRANSFER_OFFERS] = save
        .transfer_offer_table
        .iter()
        .map(offer_record)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|offers: Vec<_>| LoadError::Offers(offers.len()))?;
    // A list upstream's loader does not take is none: a national coach's load restores it.
    let pick_list = saved_pick_list(save).unwrap_or([CupPick::Empty; PICK_LIST_LEN]);
    let mut contests = templates;
    for (list, saved) in contests
        .team_lists
        .iter_mut()
        .zip(&save.comp_copy_teamlists)
    {
        for (byte, &held) in list.iter_mut().zip(saved) {
            *byte = held;
        }
    }
    let dynamic = save.comp_copy_dynamic;
    contests.dynamic[WC_GROUP8] = dynamic.wc_group8_teams;
    contests.dynamic[OCEANIA] = dynamic.oceania_qual_teams;
    contests.pick_list = pick_list;
    let mut state = CareerState {
        scalars,
        club: club_record(&save.career_team, &save.career_team_reserves)?,
        season: SeasonTotals::default(),
        markets: Markets {
            foreign_pool: save
                .career_foreign_market_players
                .iter()
                .map(market_record)
                .collect(),
            transfer_pool: Vec::new(),
            transfer_offers,
            new_job_offers: save.new_job_offers.iter().map(job_record).collect(),
            job_offers: save.job_offers.iter().map(job_record).collect(),
        },
        teams: Teams {
            selected: team_records(&save.selected_teams, SELECTED_TEAMS, "selected_teams")?.into(),
            tmd: team_records(&save.tmd_teams, TMD_POOL, "tmd_teams")?.into(),
            current: club_record(&save.current_team, &save.current_team_reserves)?,
            file: None,
            parked,
        },
        contests,
        seasons: seasons.into(),
        world: WorldParts {
            play_off: play_offs::load_play_off(save.world_playoff.as_ref())?,
            stage_titles: play_offs::load_stage_titles(save.stage_titles.as_ref()),
            split: SplitState {
                career: head_to_head(save.split_head_to_head.as_deref())?,
                stages: play_offs::load_league_stages(save.league_stages.as_deref()),
                ..SplitState::default()
            },
            season_end: SeasonEndState {
                knockouts: Knockouts::default(),
                promedio: play_offs::load_promedio(save.promedio.as_ref()),
                winners: play_offs::load_season_winners(save.season_winners.as_ref()),
            },
            cups: cups::load_cups(save.world_cups.as_ref()),
            slot_cups: SlotCupsState {
                level_cup: cups::load_level_cup(save.world_cupd.as_ref())?,
                super_cup: cups::load_super_cups(save.world_supercup.as_ref())?,
                first_season_cup: cups::load_first_season_cup(save.ic2026.as_ref())?,
            },
            summary: cups::load_cup_record(save.cup_record.as_ref()),
            title_holders: cups::load_title_holders(save.euro_title_holders.as_ref()),
            conti: conti::load_conti(save.conti_holders.as_ref(), save.conti_edition.as_ref()),
            coefficients: uefa::load_uefa_coef(save.uefa_coef.as_ref()),
            qualifying: {
                let mut qualifying = UefaQualifying::new();
                qualifying.state = uefa::load_uefa_qualifying(save.uefa_qualifying.as_ref())?;
                qualifying
            },
            pools: pools::load_team_pools(save.team_pools.as_deref())?,
            keepers: world_career::load_keepers(save.world_rules.as_ref()),
            money: world_career::load_money(save.uefa_prizes.as_ref(), save.ffp.as_ref()),
            squads: world_career::load_squads(
                save.cpu_replacements.as_ref(),
                save.squad_extras.as_ref(),
                save.b_team.as_ref(),
            ),
            states: pools::load_state_pools(save.state_pools.as_ref()),
            season_extras: rows::load_season_extra_lines(save.season_extra_lines.as_deref()),
            retired_rows: rows::load_retired_rows(save.retired_rows.as_deref()),
            session: WorldSession::default(),
        },
    };
    if let Some(rows) = &save.stage_standings {
        let mut primary = CareerSlot::Primary.buffer(&state)?;
        if load_primary_standings(&mut primary, rows) {
            CareerSlot::Primary.store(&mut state, &primary);
        }
    }
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::KEY_CACHE_LEN;
    use crate::roster::tests::career;
    use openswos_competition::codes::CAREER_CLUB;
    use openswos_competition::league::split::SPLIT_MAGIC;
    use openswos_competition::running::{RunningCompetition, StandingsRow};
    use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
    use openswos_competition::table::Line;
    use openswos_competition::tournament::TournamentState;
    use openswos_competitions_json_resource::CompetitionType;
    use openswos_world_rules_resource::{
        LeagueSplit, PointsRule, SplitGroup, SplitPair, SplitStage,
    };

    /// The fixtures' world: World 1996-97's tag, a country, the original's seasons.
    const TAG: &[u8] = b"9697";

    /// See [`TAG`].
    const COUNTRY: u8 = 8;

    /// A calendar of two entries: the first of two matches, the second of one.
    fn calendar() -> Vec<u8> {
        let first = GAMES_AT + 2 * GAME_LEN;
        let second = GAMES_AT + GAME_LEN;
        let mut cache = vec![0; CACHE_LEN];
        let mut entry = |at: usize, stride: usize, games: u8, first_goals: u16| {
            let stride_word = u16::try_from(stride).expect("a stride");
            cache[at + STRIDE_AT..at + STRIDE_AT + 2].copy_from_slice(&stride_word.to_le_bytes());
            cache[at + MATCHES_AT] = games;
            let record = at + GAMES_AT;
            cache[record + GOALS_AT..record + GOALS_AT + 2]
                .copy_from_slice(&first_goals.to_le_bytes());
        };
        entry(0, first, 2, 0x0102);
        entry(first, second, 1, 0x0300);
        cache
    }

    #[test]
    fn the_calendar_s_walk_is_its_entries_strides_and_scores() {
        let cache = calendar();
        let (strides, scores) = cache_walk(&cache, 2);
        let first = u16::try_from(GAMES_AT + 2 * GAME_LEN).expect("a stride");
        let second = u16::try_from(GAMES_AT + GAME_LEN).expect("a stride");
        assert_eq!(strides, [first, second]);
        assert_eq!(scores, [[0x0102, 0, 0], [0, 0, 0], [0x0300, 0, 0]]);
        assert_eq!(cache_walk(&cache, 1).0, [first], "the entries counted");
        assert_eq!(cache_walk(&cache, 0), (Vec::new(), Vec::new()));
        let mut short = cache;
        short[STRIDE_AT] = 1;
        short[STRIDE_AT + 1] = 0;
        assert_eq!(
            cache_walk(&short, 2),
            (vec![1], Vec::new()),
            "a stride out of range written, the walk stopped"
        );
    }

    #[test]
    fn a_grown_calendar_is_written_at_its_field_s_bytes() {
        let mut scalars = CareerScalars {
            team_selection_key_cache: calendar(),
            ..CareerScalars::default()
        };
        assert_eq!(saved_scalars(&scalars).team_selection_key_cache, calendar());
        scalars.team_selection_key_cache.resize(KEY_CACHE_LEN, 1);
        assert_eq!(
            saved_scalars(&scalars).team_selection_key_cache,
            calendar(),
            "the entries past the field lost"
        );
    }

    #[test]
    fn a_grown_list_is_written_at_its_original_length_unless_in_use() {
        let mut list = vec![0_u8; LEAGUE_OFFSETS + 1];
        trimmed(&mut list, LEAGUE_OFFSETS);
        assert_eq!(list.len(), LEAGUE_OFFSETS);
        let mut used = vec![0_u8; LEAGUE_OFFSETS + 1];
        used[LEAGUE_OFFSETS] = 1;
        trimmed(&mut used, LEAGUE_OFFSETS);
        assert_eq!(used.len(), LEAGUE_OFFSETS + 1, "an entry past it in use");
        let mut shorter = vec![0_u8; 2];
        trimmed(&mut shorter, LEAGUE_OFFSETS);
        assert_eq!(shorter.len(), 2);
    }

    #[test]
    fn a_slot_s_name_pointers_are_marks_and_strings_lose_their_tails() {
        let mut context = vec![0; SLOT_LEN];
        context[NAME_POINTER.start + 3] = 0x7F;
        marked(&mut context);
        assert_eq!(&context[NAME_POINTER], &NAMED.to_le_bytes());
        let stage = STATE_LEN + NAME_POINTER.start..STATE_LEN + NAME_POINTER.end;
        assert!(
            context[stage.clone()].iter().all(|&byte| byte == 0),
            "none set"
        );
        context[stage.start] = 0x7F;
        marked(&mut context);
        assert_eq!(&context[stage], &NAMED.to_le_bytes(), "the stage's set");
        let mut name = *b"AB\0CD";
        cleared(&mut name);
        assert_eq!(&name, b"AB\0\0\0");
        let mut full = *b"ABCDE";
        cleared(&mut full);
        assert_eq!(&full, b"ABCDE", "no NUL, nothing past it");
    }

    #[test]
    fn the_primary_s_team_lists_carry_its_marks_where_they_view_its_pointers() {
        let mut state = career();
        let mut image = [0; SLOT_LEN];
        let stage = STATE_LEN + NAME_POINTER.start;
        image[stage..stage + NAME_POINTER.len()].fill(0x7F);
        image[NAME_POINTER].fill(0x7F);
        CareerSlot::Primary.store(&mut state, &SlotBuffer::from_image(&image));
        let saved = saved_scalars(&state.scalars);
        let cup = 598;
        let list = &saved.diy_team_id_list_type_1;
        assert_eq!(
            &list[stage - cup..stage - cup + NAME_POINTER.len()],
            &NAMED.to_le_bytes(),
            "the cup's list views the stage's pointer"
        );
        assert!(
            list.iter().filter(|&&byte| byte != 0).count() == 1,
            "nothing else"
        );
        for untouched in [
            &saved.diy_team_id_list_type_0,
            &saved.diy_team_id_list_type_2,
        ] {
            assert!(untouched.iter().all(|&byte| byte == 0), "no pointer viewed");
        }
    }

    /// A career a save holds whole: the shared career, its seasons' rows the most, its slots of
    /// their length, a market's player and a job offer.
    fn saved_career() -> CareerState {
        let mut state = career();
        state.seasons = vec![SeasonInformation::default(); usize::from(SEASONS.1)].into();
        for context in [
            &mut state.scalars.competition_context,
            &mut state.scalars.tertiary_competition_context,
            &mut state.scalars.diy_competition_context,
            &mut state.scalars.euro_cups_competition_context,
        ] {
            *context = vec![0; SLOT_LEN];
        }
        state.scalars.diy_league_season_state_table = vec![0; GLOBAL_TEAM_NUMBERS];
        state.scalars.foreign_market_players =
            vec![0; usize::from(FOREIGN_LISTING.1) * LISTING_SLOT];
        state.scalars.players_on_transfer_market_ids = Some(vec![0; usize::from(TRANSFER_LIST.1)]);
        state.teams.selected.resize(SELECTED_TEAMS, [0; RECORD_LEN]);
        state.teams.tmd = vec![[0; RECORD_LEN]; TMD_POOL].into();
        state.teams.parked.records = vec![[0; RECORD_LEN]; SELECTED_TEAMS].into();
        state
    }

    /// The fixtures' world.
    fn world() -> SaveWorld<'static> {
        SaveWorld {
            tag: TAG,
            national_files: None,
            country: Some(COUNTRY),
            seasons: ORIGINAL_SEASONS,
            super_cups: 0,
            level_cup: false,
            splits: &[],
            rules: ModRules::NONE,
            exact: None,
        }
    }

    #[test]
    fn a_career_saved_and_loaded_saves_again_alike() {
        let mut state = saved_career();
        // A name's tail past its end, which the writer clears.
        state.club[TEAM_NAME.start] = b'A';
        state.club[TEAM_NAME.start + 2] = b'Z';
        let market_name = MARKET_PLAYER_AT + PLAYER_NAME.start;
        state.markets.foreign_pool[0][market_name] = b'B';
        state.markets.foreign_pool[0][market_name + 2] = b'Y';
        let save = to_save(&mut state, &world()).expect("a save");
        assert_eq!(
            state.markets.foreign_pool[0][market_name + 2],
            0,
            "a market player's tail cleared"
        );
        assert_eq!(
            state.club[TEAM_NAME.start + 2],
            0,
            "the tail cleared in the career"
        );
        assert_eq!(save.season_informations.len(), SEASON_ROWS);
        assert_eq!(
            save.career_scalars.diy_league_season_state_table.len(),
            LEAGUE_OFFSETS
        );
        assert_eq!(save.primary_country_code, COUNTRY);
        assert_eq!(save.career_years, None, "the original's seasons");
        assert_eq!(save.cup_pick_list, None, "a club's career");
        assert_eq!(
            save.selected_teams.len(),
            usize::from(state.scalars.num_selected_teams_inner)
        );
        let mut loaded = from_save(&save, state.contests.clone()).expect("a career");
        assert_eq!(loaded, state, "the saved parts alike");
        assert_eq!(to_save(&mut loaded, &world()).expect("again"), save);
    }

    /// A split of two clubs, their first stage's points half those won against each other.
    fn split_of_two() -> Split {
        Split::new(LeagueSplit {
            country: COUNTRY,
            division: 0,
            clubs: 2,
            cycles: 2,
            days_before: 2,
            days: vec![vec![SplitPair {
                home: 0,
                away: 1,
                matrix: false,
            }]],
            weeks: None,
            stages: vec![SplitStage {
                first_day: 0,
                groups: vec![SplitGroup {
                    first: 0,
                    size: 2,
                    points: PointsRule::HeadToHeadHalf,
                }],
                reset: false,
                keep: false,
                rows: false,
                wins: false,
                hosts: None,
                places: None,
                members: None,
                stage_title: None,
                table: None,
                annual: false,
            }],
        })
        .expect("a split")
    }

    #[test]
    fn a_split_to_come_s_head_to_head_points_are_saved_and_loaded() {
        let splits = [split_of_two()];
        let world = SaveWorld {
            splits: &splits,
            ..world()
        };
        let mut state = saved_career();
        let mut league = RunningCompetition::default();
        league.set_kind(CompetitionType::League);
        league.set_num_teams(2);
        league.set_split_magic(SPLIT_MAGIC);
        league.set_split_entry(1);
        league.set_split_clubs(2);
        league.set_matches_played_count(1);
        let line = Line::default();
        for (row, team) in [CAREER_CLUB, 0].into_iter().enumerate() {
            league.set_row(row, StandingsRow { team, line });
        }
        let mut slot = SlotBuffer::from_image(&[0; SLOT_LEN]);
        slot.store(&league, &TournamentState::default());
        CareerSlot::Primary.store(&mut state, &slot);
        state.world.split.career[..4].copy_from_slice(&[0, 3, 1, 0]);

        let save = to_save(&mut state, &world).expect("a save");
        assert_eq!(save.split_head_to_head, Some(vec![0, 3, 1, 0]));
        let loaded = from_save(&save, state.contests.clone()).expect("a career");
        assert_eq!(loaded.world.split, state.world.split);
        // A world without the split, as upstream's saves: none, and none loaded.
        let without = to_save(&mut state, &self::world()).expect("a save");
        assert_eq!(without.split_head_to_head, None);
        let loaded = from_save(&without, state.contests.clone()).expect("a career");
        assert_eq!(loaded.world.split.career, [0; HEAD_TO_HEAD]);
        let long = CareerSave {
            split_head_to_head: Some(vec![0; HEAD_TO_HEAD + 1]),
            ..save
        };
        assert_eq!(
            from_save(&long, state.contests.clone()),
            Err(LoadError::TooMany("split_head_to_head"))
        );
    }

    #[test]
    fn the_save_s_lists_overlay_their_templates_within_their_room() {
        let mut state = saved_career();
        let mut save = to_save(&mut state, &world()).expect("a save");
        save.comp_copy_teamlists = vec![vec![5, 6], vec![1, 2], vec![3, 3, 3], vec![4]];
        save.comp_copy_dynamic = CompCopyDynamic {
            wc_group8_teams: 7,
            oceania_qual_teams: 8,
        };
        save.cup_pick_list = None;
        let templates = Contests {
            team_lists: vec![vec![1, 2, 3, 4], Vec::new(), vec![9, 9]].into(),
            dynamic: [1, 2],
            pick_list: [CupPick::Contest(2); PICK_LIST_LEN],
        };
        let contests = from_save(&save, templates).expect("a career").contests;
        assert_eq!(
            *contests.team_lists,
            [vec![5, 6, 3, 4], Vec::new(), vec![3, 3]],
            "a short list over its template's head, a long one to its room, none past the \
             contests"
        );
        assert_eq!(contests.dynamic, [7, 8], "the save's");
        assert_eq!(
            contests.pick_list,
            [CupPick::Empty; PICK_LIST_LEN],
            "a club's"
        );
    }

    #[test]
    fn a_save_s_career_is_its_years_past_the_season_it_is_in() {
        let mut state = saved_career();
        let mut save = to_save(&mut state, &world()).expect("a save");
        let years = |written: Option<u16>, current: u16| {
            let mut save = save.clone();
            save.career_years = written;
            save.career_scalars.current_season_showing = current;
            career_years(&save)
        };
        assert_eq!(years(None, 0), ORIGINAL_SEASONS, "the original's");
        assert_eq!(years(Some(SEASONS.1), 0), SEASONS.1);
        assert_eq!(years(Some(0), 0), SEASONS.0, "at least one");
        assert_eq!(years(None, ORIGINAL_SEASONS), ORIGINAL_SEASONS + 1);
        assert_eq!(years(Some(3), 3), 4, "past the season it is in");
        assert_eq!(years(Some(4), 3), 4);
        assert_eq!(years(None, u16::MAX), SEASONS.1, "at most a career's most");
        save.career_years = Some(u16::MAX);
        assert_eq!(career_years(&save), SEASONS.1);
    }

    #[test]
    fn a_save_of_more_than_the_career_holds_does_not_load() {
        let mut state = saved_career();
        let save = to_save(&mut state, &world()).expect("a save");
        let mut too_many = save.clone();
        too_many.selected_teams = vec![save.career_team.clone(); SELECTED_TEAMS + 1];
        assert_eq!(
            from_save(&too_many, Contests::default()),
            Err(LoadError::TooMany("selected_teams"))
        );
        let mut offers = save;
        offers.transfer_offer_table.pop();
        assert_eq!(
            from_save(&offers, Contests::default()),
            Err(LoadError::Offers(TRANSFER_OFFERS - 1))
        );
    }

    #[test]
    fn a_pick_list_upstream_s_loader_does_not_take_is_lost() {
        let mut save = to_save(&mut saved_career(), &world()).expect("a save");
        let kept = vec![-1, -2, -3, 0, CAREER_CONTESTS_CAP - 1];
        save.cup_pick_list = Some(kept.clone());
        let picks = [
            CupPick::End,
            CupPick::Division,
            CupPick::Empty,
            CupPick::Contest(0),
            CupPick::Contest(u8::try_from(CAREER_CONTESTS_CAP - 1).expect("an index")),
        ];
        assert_eq!(saved_pick_list(&save), Some(picks));
        assert_eq!(SavedPicks::of(&save), SavedPicks::Kept);
        let loaded = from_save(&save, Contests::default()).expect("a career");
        assert_eq!(loaded.contests.pick_list, picks);
        save.cup_pick_list = Some([kept.as_slice(), &[-4]].concat());
        assert_eq!(saved_pick_list(&save), Some(picks), "the first five read");
        for lost in [
            None,
            Some(kept[..PICK_LIST_LEN - 1].to_vec()),
            Some(vec![-4; PICK_LIST_LEN]),
            Some([&kept[..PICK_LIST_LEN - 1], &[CAREER_CONTESTS_CAP]].concat()),
        ] {
            save.cup_pick_list = lost.clone();
            assert_eq!(saved_pick_list(&save), None, "{lost:?}");
            assert_eq!(SavedPicks::of(&save), SavedPicks::Lost, "{lost:?}");
            let loaded = from_save(&save, Contests::default()).expect("a career");
            assert_eq!(
                loaded.contests.pick_list,
                [CupPick::Empty; PICK_LIST_LEN],
                "{lost:?}"
            );
        }
    }

    #[test]
    fn a_national_coach_s_save_holds_his_pick_list_and_the_records_counted() {
        let mut state = saved_career();
        state.scalars.is_national_selector = 1;
        state.contests.pick_list[0] = CupPick::Contest(3);
        let save = to_save(&mut state, &world()).expect("a save");
        let ids = save.cup_pick_list.expect("a national coach's");
        assert_eq!(ids[0], 3);
        // A parked count past the selection's: none parked, none written.
        state.teams.parked.count = u16::try_from(SELECTED_TEAMS + 1).expect("few");
        state.teams.parked.records[0][TEAM_NAME.start + 2] = b'Z';
        let save = to_save(&mut state, &world()).expect("a save");
        assert_eq!(save.selected_teams_parked, None);
        assert_eq!(
            state.teams.parked.records[0][TEAM_NAME.start + 2],
            b'Z',
            "a team not written keeps its tail"
        );
        state.scalars.num_selected_teams_inner = u16::try_from(SELECTED_TEAMS + 1).expect("few");
        assert_eq!(
            to_save(&mut state, &world()),
            Err(SaveError::Counted("selected_teams"))
        );
    }
}
