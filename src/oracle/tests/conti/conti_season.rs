//! The season end's glue (`Conti_*`, upstream src/conti_season.c) against upstream's (M8
//! #6h4a). A case: the tables of [`super::setup`], an edition built over them now and then;
//! the season end's countries (each association's in a random order, now and then skipped: its
//! table, its top records, its cup winner), the career club (an association's leader mostly,
//! a club seen, none), the season's seed, the UEFA holder, the first season's winner; the
//! club's first game. Then days from our engine's segment: a tie decided (the club's, another
//! contest's, another pair's) and the day's end; a group stage ending (its cup's main round's
//! shape mostly, the club among its places), ended (an order written over), the day's end; a
//! loaded career's game again, round names, the trophies, a reset now and then; the calendar
//! around the segment's weeks. Each call's state (the engine's, the glue's) and answer (the
//! contest built or set into the slot, the entries retired, the leaving line's code) alike.

use openswos_career_save_resource::CareerScalars;
use openswos_core::career::calendar::{KEY_CACHE_LEN, last_week, week_now};
use openswos_core::career::conti_season::{
    COUNTRY_RECORDS, ContiContest, ContiSeason, MAIN_INDEX, MainRecords, MainTemplates, MainTie,
    SeasonEndInput, SlotContest, TIE_INDEX, keep_leaving_line,
};
use openswos_core::career::season_extra::SeasonExtras;
use openswos_core::career::state::CareerState;
use openswos_core::competition::cup::CupRecord;
use openswos_core::competition::running::{RunningCompetition, StandingsRow};
use openswos_core::competition::start::Pitch;
use openswos_core::competition::table::{Line, TableTeams, TeamNumbers};
use openswos_core::competition::tournament::{
    ROUND_RULES, SEEDS, STAGES_BYTES, TournamentRecord, TournamentState,
};
use openswos_core::world::WorldKnockout;
use openswos_oracle::conti_season::{
    Calendar, RecordBytes, SeasonAfter, SeasonCall, SeasonReply, SeasonStatics,
};
use openswos_save_json_resource::SaveString;

use super::main_records::{groups_bytes, knockout_bytes, seeds};
use super::*;

/// A table's words caught at most.
const TABLE_WORDS: u64 = 40;

/// The prices of a record's players at most.
const PRICE: u64 = 256;

/// The ordinal of a champion not in its table.
const ABSENT_ORDINAL: u8 = 60;

/// The ordinal of a club not seen.
const UNSEEN_ORDINAL: u8 = 70;

/// The career clubs tried for one whose first game is in the editions.
const CANDIDATES: usize = 8;

/// The ordinals a career club tried is drawn below.
const CANDIDATE_ORDINALS: u64 = 4;

/// Another club (ours), the career club's opponent.
const OTHER: u16 = 0x0102;

/// A third club (ours).
const THIRD: u16 = 0x0103;

/// A competition id of no contest of the glue's.
const OTHER_ID: u8 = 9;

/// A slot index of another contest (a European cup's).
const OTHER_INDEX: u16 = 3;

/// The calendar's entries at most.
const ENTRIES: u64 = 4;

/// A calendar's week's spread around the segment's.
const WEEK_SPREAD: u64 = 24;

/// The weeks past the segment's of a calendar's late entry, at least (and at most twice).
const LATE_WEEKS: u64 = 40;

/// A row's points at most.
const POINTS: u64 = 20;

/// A group stage's matches against each other club when its round says none.
const DEFAULT_GROUNDS: u8 = 2;

/// A group stage's shape when the cup has none: groups, rows.
const SHAPE: (u8, u8) = (2, 4);

/// The tie contest's layout bytes upstream writes (`reserved1`, `reserved2`: its names, its
/// list).
const TIE_LAYOUT: [u8; 2] = [15, 21];

/// A cup's record's type byte.
const CUP_TYPE: u8 = 1;

/// A calendar entry's bytes as the oracle lays them: its header alone.
const ENTRY_LEN: usize = 10;

/// An entry's sort key's offset (`sortKey`).
const ENTRY_SORT_KEY: usize = 1;

/// An entry's stride's offset (`entryStride`, a little-endian word).
const ENTRY_STRIDE: usize = 2;

/// A standings row's bytes (`DIYTeamStats`).
const STANDINGS_ROW: u16 = 18;

/// The leaving contest's line in the oracle's scratch season's record (`strPtr3`).
const LEAVING_LINE: &std::ffi::CStr = c"THE LEAVING CONTEST";

/// A cup's header's bytes (`CompCupHeader`).
const CUP_HEADER: usize = 14;

/// A tournament's header's bytes (`CompTournamentHeader`).
const TOURNAMENT_HEADER: usize = 34;

/// A tournament's header's stages' first byte (`rounds`).
const STAGES_AT: usize = 15;

/// A glue case: the tables' case, an edition built first, the draws' seed, the days.
#[derive(Debug, Clone)]
struct GlueCase {
    /// The tables, the edition's seed, the forced places.
    base: Case,
    /// An edition built over the tables first.
    prior: bool,
    /// The draws' generator's seed.
    draws: u64,
    /// The days after the season end.
    days: usize,
}

fn glue_case() -> impl Strategy<Value = GlueCase> {
    (case(), any::<bool>(), 1..u64::MAX, 0..48usize).prop_map(|(base, prior, draws, days)| {
        GlueCase {
            base,
            prior,
            draws,
            days,
        }
    })
}

/// The templates, as upstream's bytes and as ours.
struct Templates {
    /// The European Cup's bytes.
    groups_bytes: RecordBytes,
    /// The Cup Winners' Cup's bytes.
    knockout_bytes: RecordBytes,
    /// The European Cup's record.
    groups: TournamentRecord,
    /// The Cup Winners' Cup's.
    knockout: CupRecord,
}

impl Templates {
    /// Upstream's, read as ours.
    fn read() -> Self {
        let (groups_bytes, knockout_bytes) = Oracle::lock().conti_templates();
        let header = &groups_bytes.header;
        assert_eq!(header.len(), TOURNAMENT_HEADER, "a tournament's header");
        let byte = |at: usize| header[at].cast_signed();
        let groups = TournamentRecord {
            comp_id: header[0],
            begin_month: byte(3),
            end_month: byte(4),
            seed_reorder: byte(8),
            seeding_type: byte(9),
            menu_state: byte(10),
            play_each_team: byte(11),
            away_goals_mode: byte(12),
            substitutes: header[13],
            stage_count: byte(14),
            stages: header[STAGES_AT..STAGES_AT + STAGES_BYTES]
                .try_into()
                .expect("the stages"),
            round_rules: groups_bytes.round_rules,
            seeds: groups_bytes.seeds.clone(),
        };
        let header = &knockout_bytes.header;
        assert_eq!(header.len(), CUP_HEADER, "a cup's header");
        let byte = |at: usize| header[at].cast_signed();
        let knockout = CupRecord {
            comp_id: header[0],
            begin_month: byte(3),
            end_month: byte(4),
            seed_reorder: byte(8),
            num_rounds_override: byte(9),
            teams: byte(10),
            away_goals_mode: byte(11),
            substitutes: header[12],
            round_string_base: byte(13),
            round_rules: knockout_bytes.round_rules.to_vec(),
        };
        Self {
            groups_bytes,
            knockout_bytes,
            groups,
            knockout,
        }
    }

    /// Ours.
    fn main(&self) -> MainTemplates<'_> {
        MainTemplates {
            groups: &self.groups,
            knockout: &self.knockout,
        }
    }
}

/// Our contest `contest` as upstream's bytes.
fn contest_bytes(world: &World, templates: &Templates, contest: &ContiContest) -> RecordBytes {
    match contest {
        ContiContest::Tie(built) => {
            let knockout = WorldKnockout::built(world, built).expect("built");
            let start = knockout.start(Pitch::Seasonal);
            assert_eq!(start.prefix, None, "a contest of no country");
            let record = start.record;
            let [names, list] = TIE_LAYOUT;
            let mut round_rules = [0; ROUND_RULES];
            for (rule, &ours) in round_rules.iter_mut().zip(&record.round_rules) {
                *rule = ours;
            }
            RecordBytes {
                header: vec![
                    record.comp_id,
                    CUP_TYPE,
                    built.cup.team_number.cast_unsigned(),
                    record.begin_month.cast_unsigned(),
                    record.end_month.cast_unsigned(),
                    names,
                    0,
                    list,
                    record.seed_reorder.cast_unsigned(),
                    record.num_rounds_override.cast_unsigned(),
                    record.teams.cast_unsigned(),
                    record.away_goals_mode.cast_unsigned(),
                    record.substitutes,
                    record.round_string_base.cast_unsigned(),
                ],
                round_rules,
                names: [start.name.to_vec(), built.cup.names[1].as_bytes().to_vec()],
                seeds: seeds(&built.cup.teams),
            }
        }
        ContiContest::Groups { record, names } => {
            groups_bytes(&templates.groups_bytes, record, names)
        }
        ContiContest::Knockout {
            record,
            names,
            teams,
        } => knockout_bytes(&templates.knockout_bytes, (record, teams), names),
    }
}

/// The calendar's current week and last week, ours (`week_now`, `cal_last`), its entries laid
/// as the oracle lays upstream's: each its header alone.
fn weeks(calendar: &Calendar) -> (u8, u8) {
    let mut cache = vec![0; KEY_CACHE_LEN];
    let stride = u16::try_from(ENTRY_LEN).expect("an entry").to_le_bytes();
    let (entries, _) = cache.as_chunks_mut::<ENTRY_LEN>();
    for (entry, &week) in entries.iter_mut().zip(&calendar.weeks) {
        entry[ENTRY_SORT_KEY] = week;
        entry[ENTRY_STRIDE..ENTRY_STRIDE + 2].copy_from_slice(&stride);
    }
    let scalars = CareerScalars {
        team_selection_key_cache: cache,
        team_selection_key_cache_count: u16::try_from(calendar.weeks.len()).expect("a calendar"),
        team_selection_key_cache_offset: u16::try_from(calendar.current * ENTRY_LEN)
            .expect("within the cache"),
        ..CareerScalars::default()
    };
    (
        week_now(&scalars).expect("the current entry"),
        last_week(&scalars).expect("the entries"),
    )
}

/// A group stage's places as upstream's arrays hold them (`_diyCompetitionStart`), ours: each
/// place's row, the place's team the row's (its selected team, by its place).
fn group_stage(
    (comp_id, (groups, size)): (u8, (u8, u8)),
    (rows, played, points): (&[u8], &[u16], &[u16]),
) -> RunningCompetition {
    let mut competition = RunningCompetition::default();
    competition.set_comp_id(comp_id);
    competition.set_match_pairs_per_round(i16::from(groups));
    competition.set_total_matches_in_round(i16::from(size));
    for (place, &row) in rows.iter().enumerate() {
        competition.set_team_entry_offset(place, u16::from(row) * STANDINGS_ROW);
        competition.set_row(
            usize::from(row),
            StandingsRow {
                team: i32::try_from(place).expect("a place"),
                line: Line {
                    played: played[place],
                    points: points[place],
                    ..Line::default()
                },
            },
        );
    }
    competition
}

/// The group stage's teams by their place, its rows' identities.
struct PlaceTeams<'a>(&'a [u16]);

impl TableTeams for PlaceTeams<'_> {
    fn name(&self, _: i32) -> Option<Vec<u8>> {
        None
    }

    fn numbers(&self, identity: i32) -> Option<TeamNumbers> {
        let word = *self.0.get(usize::try_from(identity).ok()?)?;
        Some(TeamNumbers { word, global: 0 })
    }
}

/// Whether ours keeps the leaving contest's line (`keep_leaving_line`) as `incoming` takes the
/// slot, the season's row's third name the oracle's scratch row's.
fn kept_line(incoming: &str, code: i8) -> bool {
    let mut state = CareerState::fresh();
    state.current_season_mut().expect("a season").cup_3 =
        SaveString(LEAVING_LINE.to_bytes().to_vec());
    keep_leaving_line(&state, &mut SeasonExtras::default(), (incoming, code))
}

/// The glue's statics of ours as upstream's.
fn statics(season: &ContiSeason) -> SeasonStatics {
    SeasonStatics {
        on: u8::from(season.on),
        tie_winner: season.tie_winner,
        main_tie: match season.main_tie {
            MainTie::None => 0,
            MainTie::Won => 1,
            MainTie::Lost => 2,
        },
        final_tie: u8::from(season.final_tie),
        tie_rank: season.tie_rank,
        tie_fifa: u8::from(season.tie_fifa),
        group_place: season.group_place,
        list: if season.list.is_empty() {
            vec![0; GROUP_LIST]
        } else {
            season.list.clone()
        },
        list_ok: u8::from(season.list_ok),
        rank: season.rank,
        out_code: season.out_code,
        main_cup: season.main_cup,
    }
}

/// The calls made on ours as they are chosen, our state after each.
struct Play<'a> {
    /// The world.
    world: &'a World,
    /// Its cups, forced.
    cups: &'a ContinentalCups,
    /// The templates.
    templates: &'a Templates,
    /// Ours.
    ours: ContiSeason,
    /// The career club.
    club: Option<u16>,
    /// The calls made.
    calls: Vec<SeasonCall>,
    /// Our state after each.
    afters: Vec<SeasonAfter>,
}

impl Play<'_> {
    /// `call` made on ours.
    fn make(&mut self, call: SeasonCall) {
        let (cups, templates) = (self.cups, self.templates.main());
        let ours = &mut self.ours;
        let mut reply = SeasonReply::default();
        let mut engine = ContiReply::default();
        let bytes = |contest: &ContiContest| contest_bytes(self.world, self.templates, contest);
        match &call {
            SeasonCall::Engine(call) => engine = apply(&mut ours.conti, self.world, cups, call),
            SeasonCall::Reset => ours.reset(),
            SeasonCall::Country { table, records } => {
                let records: [[u8; RECORD_LEN]; COUNTRY_RECORDS] = std::array::from_fn(|at| {
                    records[at * RECORD_LEN..][..RECORD_LEN]
                        .try_into()
                        .expect("a record")
                });
                ours.country(cups, table, &records);
            }
            SeasonCall::SeasonEnd {
                club,
                seed,
                uefa_holder,
                first_season_winner,
            } => ours.season_end(
                cups,
                self.world.first_year(),
                SeasonEndInput {
                    club: *club,
                    seed: *seed,
                    uefa_holder: *uefa_holder,
                    first_season_winner: *first_season_winner,
                },
            ),
            SeasonCall::SeasonTie { club } => {
                reply.contest = ours
                    .season_tie(cups, *club, templates)
                    .map(|(index, contest)| (index, bytes(&contest)));
            }
            SeasonCall::RestoreTie {
                index,
                club,
                slot_comp_id,
                calendar,
            } => {
                let (now, _) = weeks(calendar);
                reply.contest = ours
                    .restore_tie(cups, (*index, *club, *slot_comp_id), now, templates)
                    .map(|contest| (*index, bytes(&contest)));
            }
            SeasonCall::TieDecided { teams, ids, club } => {
                ours.tie_decided(cups, *teams, *ids, *club);
            }
            SeasonCall::GroupsEnding {
                club,
                comp_id,
                shape: (groups, size),
                rows,
                teams,
                played,
                points,
            } => {
                let competition = group_stage((*comp_id, (*groups, *size)), (rows, played, points));
                ours.groups_end(cups, *club, (&competition, &PlaceTeams(teams)))
                    .expect("the places read");
            }
            SeasonCall::GroupsEnded { comp_id, order } => {
                let mut state = TournamentState::default();
                for (place, &row) in order.iter().enumerate() {
                    state.set_team_index(place, row);
                }
                ours.groups_reordered(cups, *comp_id, &mut state);
                reply.order = (0..order.len())
                    .map(|place| state.team_index(place))
                    .collect();
            }
            SeasonCall::Daily {
                club,
                slot,
                calendar,
            } => {
                let slot = slot.map(|(comp_id, winner)| SlotContest { comp_id, winner });
                if let Some(next) = ours.daily(cups, (*club, slot), weeks(calendar), templates) {
                    reply.contest = Some((next.index, bytes(&next.contest)));
                    reply.retired = vec![EURO_SLOT];
                    let templates = self.world.continental_templates().expect("its templates");
                    let built = next.contest.clone().built(templates);
                    if kept_line(built.name(), next.leaving) {
                        reply.frozen = vec![next.leaving];
                    }
                }
            }
            SeasonCall::RoundName(comp_id) => {
                reply.value = ours.round_name_index(cups, *comp_id).map_or(-1, i32::from);
            }
            SeasonCall::Trophy(index) => {
                reply.trophy = [
                    i32::from(ours.tie_is_final()),
                    ours.trophy_tier(*index).map_or(-1, i32::from),
                    ours.trophy_bit(cups, *index).map_or(-1, i32::from),
                ];
            }
        }
        let mut engine_state = state(&ours.conti);
        engine_state.reply = engine;
        self.afters.push(SeasonAfter {
            engine: engine_state,
            statics: statics(ours),
            reply,
        });
        self.calls.push(call);
    }
}

/// The European cups' slot's place in the career's slots.
const EURO_SLOT: u8 = 3;

/// A draw of an index below `count`.
fn pick(draws: &mut Tables, count: usize) -> usize {
    usize::try_from(draws.below(count as u64)).expect("an index")
}

/// A byte drawn below `bound`.
fn byte(draws: &mut Tables, bound: u64) -> u8 {
    u8::try_from(draws.below(bound)).expect("a byte")
}

/// A record of our team `team`, its players' prices drawn.
fn record(draws: &mut Tables, team: u16) -> Vec<u8> {
    let mut record = vec![0; RECORD_LEN];
    record[..2].copy_from_slice(&team.to_be_bytes());
    for at in record.iter_mut().skip(2) {
        *at = byte(draws, PRICE);
    }
    record
}

/// Association `association`'s country: its table, its top records (its leader first mostly),
/// its cup winner.
fn country(cups: &ContinentalCups, draws: &mut Tables, association: usize) -> SeasonCall {
    let file = cups.associations[association].file;
    let count = draws.below(TABLE_WORDS + 1);
    let table: Vec<u16> = (0..count)
        .map(|ordinal| u16::from_be_bytes([file, u8::try_from(ordinal).expect("an ordinal")]))
        .collect();
    let champion = match draws.below(8) {
        0 => 0,
        1 => u16::from_be_bytes([file, ABSENT_ORDINAL]),
        _ => table.first().copied().unwrap_or(0),
    };
    let mut records = record(draws, champion);
    for place in 1..TOP_RECORDS {
        let team = table.get(place).copied().unwrap_or(0);
        records.extend(record(draws, team));
    }
    let winner = if draws.chance(3, 4) {
        u16::from_be_bytes([file, byte(draws, TABLE_WORDS)])
    } else {
        0
    };
    records.extend(record(draws, winner));
    SeasonCall::Country { table, records }
}

/// The season end: the countries, the career club, the editions built, its first game.
fn season_end(play: &mut Play<'_>, draws: &mut Tables) {
    let cups = play.cups;
    let mut order: Vec<usize> = (0..cups.associations.len()).collect();
    for index in (1..order.len()).rev() {
        order.swap(index, pick(draws, index + 1));
    }
    for association in order {
        if !draws.chance(1, 8) {
            let call = country(cups, draws, association);
            play.make(call);
        }
    }
    let file = cups.associations[pick(draws, cups.associations.len())].file;
    let seen = usize::from(play.ours.conti.input.clubs_count);
    let uefa_holder = match draws.below(3) {
        0 => NO_WORD,
        1 => 0,
        _ => OTHER,
    };
    let first_season_winner = if draws.chance(1, 4) { THIRD } else { 0 };
    let seed = draws.word();
    let end = |club| SeasonEndInput {
        club,
        seed,
        uefa_holder,
        first_season_winner,
    };
    play.club = match draws.below(10) {
        0 => None,
        1 if seen != 0 => Some(
            play.ours.conti.input.clubs[pick(draws, seen)]
                .id
                .swap_bytes(),
        ),
        2 => Some(u16::from_be_bytes([file, UNSEEN_ORDINAL])),
        3 => Some(u16::from_be_bytes([file, 0])),
        _ => {
            let candidates: Vec<u16> = (0..CANDIDATES)
                .map(|_| {
                    let file = cups.associations[pick(draws, cups.associations.len())].file;
                    u16::from_be_bytes([file, byte(draws, CANDIDATE_ORDINALS)])
                })
                .collect();
            let plays = |club: u16| {
                let mut trial = play.ours.clone();
                trial.season_end(cups, play.world.first_year(), end(Some(club)));
                trial
                    .season_tie(cups, Some(club), play.templates.main())
                    .is_some()
            };
            Some(
                candidates
                    .iter()
                    .copied()
                    .find(|&club| plays(club))
                    .unwrap_or(candidates[0]),
            )
        }
    };
    play.make(SeasonCall::SeasonEnd {
        club: play.club,
        seed,
        uefa_holder,
        first_season_winner,
    });
    play.make(SeasonCall::SeasonTie { club: play.club });
}

/// A calendar around the segment's week.
fn calendar(play: &Play<'_>, draws: &mut Tables) -> Calendar {
    let around = play
        .ours
        .conti
        .segment
        .as_ref()
        .map_or(0, |segment| segment.month);
    let count = draws.below(ENTRIES + 1);
    let mut weeks: Vec<u8> = (0..count)
        .map(|_| {
            let spread = draws.below(2 * WEEK_SPREAD);
            u8::try_from(
                (u64::from(around) + spread)
                    .saturating_sub(WEEK_SPREAD)
                    .min(255),
            )
            .expect("a week")
        })
        .collect();
    let current = if weeks.is_empty() {
        0
    } else {
        pick(draws, weeks.len())
    };
    if draws.chance(2, 3) {
        let late = u64::from(around) + LATE_WEEKS + draws.below(LATE_WEEKS);
        weeks.push(u8::try_from(late.min(255)).expect("a week"));
    }
    Calendar { weeks, current }
}

/// A competition id: the tie's, the main round's, another.
fn comp_id(cups: &ContinentalCups, draws: &mut Tables) -> u8 {
    match draws.below(5) {
        0 | 1 => cups.tie_comp_id,
        2 | 3 => cups.main_comp_id,
        _ => OTHER_ID,
    }
}

/// The segment's contest's id mostly: the tie's for a knockout tie, the main round's for its
/// cup's contest; else any.
fn segment_id(play: &Play<'_>, draws: &mut Tables) -> u8 {
    let cups = play.cups;
    match &play.ours.conti.segment {
        Some(segment) if draws.chance(3, 4) => {
            if segment.main || segment.live {
                cups.main_comp_id
            } else {
                cups.tie_comp_id
            }
        }
        Some(_) | None => comp_id(cups, draws),
    }
}

/// The club now and then another (a club not the edition's, none).
fn club_drawn(play: &Play<'_>, draws: &mut Tables) -> Option<u16> {
    match draws.below(12) {
        0 => None,
        1 => Some(THIRD),
        _ => play.club,
    }
}

/// A tie decided and the day's end.
fn tie_day(play: &mut Play<'_>, draws: &mut Tables) {
    let cups = play.cups;
    let club = play.club.unwrap_or(THIRD);
    let club_won = draws.chance(3, 4);
    let teams = match draws.below(8) {
        0 => (OTHER, THIRD, club_won),
        1..=3 => (club, OTHER, !club_won),
        _ => (OTHER, club, club_won),
    };
    let ids = (segment_id(play, draws), comp_id(cups, draws));
    play.make(SeasonCall::TieDecided { teams, ids, club });
    day(play, draws);
}

/// The day's end.
fn day(play: &mut Play<'_>, draws: &mut Tables) {
    let slot = if draws.chance(1, 8) {
        None
    } else {
        let winner = match draws.below(3) {
            0 => OTHER,
            _ => play.club.unwrap_or(THIRD),
        };
        Some((segment_id(play, draws), winner))
    };
    let calendar = calendar(play, draws);
    let club = club_drawn(play, draws);
    play.make(SeasonCall::Daily {
        club,
        slot,
        calendar,
    });
}

/// A group stage's shape: the main round's of the glue's main cup mostly.
fn group_shape(play: &Play<'_>, draws: &mut Tables) -> ((u8, u8), u8) {
    let cup = &play.cups.cups[usize::from(play.ours.main_cup)];
    let main = cup.rounds.iter().rev().find(|round| round.main);
    match main {
        Some(round) if round.kind == RoundKind::Groups && !draws.chance(1, 10) => {
            let grounds = if round.grounds == 0 {
                DEFAULT_GROUNDS
            } else {
                round.grounds
            };
            (
                (round.groups, round.group_size),
                (round.group_size - 1) * grounds,
            )
        }
        Some(_) | None => (SHAPE, (SHAPE.1 - 1) * DEFAULT_GROUNDS),
    }
}

/// A group stage ending, ended, and the day's end.
fn groups_day(play: &mut Play<'_>, draws: &mut Tables) {
    let cups = play.cups;
    let ((groups, size), need) = group_shape(play, draws);
    let places = usize::from(groups) * usize::from(size);
    let mut rows: Vec<u8> = (0..places)
        .map(|row| u8::try_from(row).expect("a row"))
        .collect();
    for index in (1..places).rev() {
        rows.swap(index, pick(draws, index + 1));
    }
    let mut teams: Vec<u16> = (0..places)
        .map(|place| u16::from_be_bytes([1, u8::try_from(place + 1).expect("a place")]))
        .collect();
    if let (Some(club), true) = (play.club, draws.chance(3, 4)) {
        teams[pick(draws, places)] = club;
    }
    let mut played = vec![u16::from(need); places];
    if draws.chance(1, 4) {
        played[pick(draws, places)] = 0;
    }
    let points = (0..places)
        .map(|_| u16::try_from(draws.below(POINTS)).expect("points"))
        .collect();
    let comp_id = if draws.chance(7, 8) {
        cups.main_comp_id
    } else {
        OTHER_ID
    };
    let club = club_drawn(play, draws);
    play.make(SeasonCall::GroupsEnding {
        club,
        comp_id,
        shape: (groups, size),
        rows,
        teams,
        played,
        points,
    });
    if draws.chance(3, 4) {
        let order = (0..GROUP_LIST).map(|_| byte(draws, 256)).collect();
        play.make(SeasonCall::GroupsEnded { comp_id, order });
    }
    day(play, draws);
}

/// One day of the club's, or a question of the glue's.
fn step(play: &mut Play<'_>, draws: &mut Tables) {
    let cups = play.cups;
    match draws.below(20) {
        0..=7 => tie_day(play, draws),
        8..=10 => groups_day(play, draws),
        11 | 12 => day(play, draws),
        13 => {
            let index = match draws.below(3) {
                0 => TIE_INDEX,
                1 => MAIN_INDEX,
                _ => OTHER_INDEX,
            };
            let slot_comp_id = if draws.chance(3, 4) {
                cups.main_comp_id
            } else {
                OTHER_ID
            };
            let calendar = calendar(play, draws);
            let club = club_drawn(play, draws);
            play.make(SeasonCall::RestoreTie {
                index,
                club,
                slot_comp_id,
                calendar,
            });
        }
        14 | 15 => {
            let id = if draws.chance(3, 4) {
                cups.tie_comp_id
            } else {
                comp_id(cups, draws)
            };
            play.make(SeasonCall::RoundName(id));
        }
        16 | 17 => {
            let index = match draws.below(3) {
                0 => TIE_INDEX,
                1 => MAIN_INDEX,
                _ => OTHER_INDEX,
            };
            play.make(SeasonCall::Trophy(index));
        }
        18 => play.make(SeasonCall::Engine(ContiCall::Resume)),
        _ if draws.chance(1, 4) => play.make(SeasonCall::Reset),
        _ => day(play, draws),
    }
}

/// A call's name, its buffers left out.
fn describe(call: &SeasonCall) -> String {
    match call {
        SeasonCall::Country { table, .. } => format!("Country of {:04X?}", table.first()),
        SeasonCall::GroupsEnding {
            club,
            comp_id,
            shape,
            teams,
            ..
        } => format!("GroupsEnding of {club:04X?}, id {comp_id}, {shape:?}, {teams:04X?}"),
        SeasonCall::GroupsEnded { comp_id, .. } => format!("GroupsEnded, id {comp_id}"),
        SeasonCall::Engine(_)
        | SeasonCall::Reset
        | SeasonCall::SeasonEnd { .. }
        | SeasonCall::SeasonTie { .. }
        | SeasonCall::RestoreTie { .. }
        | SeasonCall::TieDecided { .. }
        | SeasonCall::Daily { .. }
        | SeasonCall::RoundName(_)
        | SeasonCall::Trophy(_) => format!("{call:?}"),
    }
}

/// The case played on both sides, the states and answers after each call alike.
fn check(world: &World, templates: &Templates, case: &GlueCase) -> Result<(), TestCaseError> {
    let mut cups = data(world).clone();
    let mut spec = Oracle::lock().conti_spec();
    force(&case.base, &mut cups, &mut spec);
    let conti = setup(&case.base, &cups);
    let initial = state(&conti);
    let mut ours = ContiSeason::new();
    ours.conti = conti.into();
    let mut play = Play {
        world,
        cups: &cups,
        templates,
        ours,
        club: None,
        calls: Vec::new(),
        afters: Vec::new(),
    };
    let mut draws = Tables(case.draws);
    if case.prior {
        play.make(SeasonCall::Engine(ContiCall::Season));
    }
    season_end(&mut play, &mut draws);
    for _ in 0..case.days {
        step(&mut play, &mut draws);
    }
    let theirs = Oracle::lock().conti_season(&spec, &initial, &play.calls);
    for (index, ((call, ours), theirs)) in
        play.calls.iter().zip(&play.afters).zip(&theirs).enumerate()
    {
        let context = format!("call {index} ({})", describe(call));
        prop_assert_eq!(&ours.reply, &theirs.reply, "answer, {}", context);
        prop_assert_eq!(&ours.statics, &theirs.statics, "the glue's, {}", context);
        prop_assert_eq!(
            &ours.engine.segment,
            &theirs.engine.segment,
            "segment, {}",
            context
        );
        prop_assert_eq!(
            &ours.engine.edition,
            &theirs.engine.edition,
            "edition, {}",
            context
        );
        prop_assert_eq!(&ours.engine, &theirs.engine, "engine, {}", context);
    }
    Ok(())
}

/// The templates, once.
static TEMPLATES: LazyLock<Templates> = LazyLock::new(Templates::read);

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn the_season_end_s_glue_is_upstream_s(case in glue_case()) {
        let Some(world) = WORLD.as_ref() else {
            return Ok(());
        };
        check(world, &TEMPLATES, &case)?;
    }
}

#[test]
fn the_templates_read_as_ours() {
    let templates = &*TEMPLATES;
    assert_eq!(templates.groups.seeds.len(), SEEDS, "32 seeds");
    assert_eq!(templates.knockout.round_rules.len(), ROUND_RULES);
    assert!(
        templates.groups.stage_count > 0,
        "the European Cup's stages"
    );
    let Some(world) = WORLD.as_ref() else {
        return;
    };
    let ours = MainRecords::of(world)
        .expect("read")
        .expect("the world's templates");
    assert_eq!(ours.groups, templates.groups, "the European Cup's record");
    assert_eq!(ours.knockout, templates.knockout, "the Cup Winners' Cup's");
}
