//! The career club's contest in the career's slot 4 (docs/PLAN.md M8 #6i8: `PlayoffState::record`,
//! `restore_slot`, `career_league_ended`) against upstream's src/world_playoff.c `make_record`,
//! `WorldPlayoff_RestoreSlot` and `WorldPlayoff_CareerLeagueEnded` (the contest put into slot 4
//! by `put_in_slot4`, its career's calls recorded), World 2026-27's leagues as its tables state
//! them: random states of every kind and their records; random final tables of its leagues'
//! divisions, the career club in them or not, the other divisions' seasons simulated early,
//! slot 4 free or taken, a contest under way or a decided stage title's before.
#![cfg(not(oracle_unavailable))]

use openswos_competitions_json_resource::SymbolId;
use openswos_core::competition::cup::CupRecord;
use openswos_core::competition::league_playoffs::PlayoffRules;
use openswos_core::competition::rules_library::{
    GroupShape, KnockoutSeason, Knockouts, Levels, Promedio, RulesError, Winners, group_shape_of,
    spec_at,
};
use openswos_core::competition::running::{RunningCompetition, StandingsRow};
use openswos_core::competition::table::{Line, TableTeams, TeamNumbers};
use openswos_core::competition::tournament::{STAGES_BYTES, TournamentRecord};
use openswos_core::competition::world_playoff::{
    ContestCareer, ContestKind, ContestRecord, EarlyRow, EarlySeasons, Entrant, GroupsRecord,
    LeagueEnd, LeagueEnded, LevelNames, PlayOff, PlayedHost, PlayoffState, RecordFacts,
    StageTitles, TableRow, career_season, games,
};
use openswos_oracle::Oracle;
use openswos_oracle::conti_season::RecordBytes;
use openswos_oracle::play::Teams;
use openswos_oracle::season_end::SeasonTables;
use openswos_oracle::world_playoff::{EarlySeason, EarlySetup};
use openswos_oracle::world_playoff_hooks::{PlayState, ROUND_TIES};
use openswos_oracle::world_playoff_slot::{
    CLUBS, HeldNames, LeagueEndSetup, SlotRecord, SlotSetup,
};
use openswos_world_rules_resource::{
    ContestNames, FixedTiers, GroupLeague, GroupLevel, PlayOffTexts, PlayoffContests,
    PlayoffLeague, PromedioClub, SecondTeam, WinnersLine,
};
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::strategy::ValueTree;

/// A byte of the tables' meaning none.
const NONE_BYTE: u8 = 0xFF;

/// The knockouts' competition id, the groups' (World 2026-27's `COMPID_worldPlayoff`,
/// `COMPID_worldGroups`).
const KNOCKOUT: u8 = 200;

/// See [`KNOCKOUT`].
const GROUPS: u8 = 248;

/// A tournament's header's bytes (`CompTournamentHeader`).
const TOURNAMENT_HEADER: usize = 34;

/// A tournament's header's stages' first byte (`rounds`).
const STAGES_AT: usize = 15;

/// A tournament's header's country byte (`teamNumber`).
const COUNTRY_AT: usize = 2;

/// The European cups' slot (`Career_RetireSlotCalendarEntries`') and its index of a contest of
/// groups (`GROUPS_INDEX`).
const EURO_SLOT: (u8, u16) = (3, 9);

/// The header play-off's type (`_div1Playoffs`' `type`: a cup's).
const CUP_TYPE: i8 = 1;

/// The record's flags: `reserved1` 15, `isPlayoff` 0, `reserved2` 21, `seedReorderFlag` 1.
const FLAGS: [i8; 4] = [15, 0, 21, 1];

/// The places a division takes in the team words' ordinals.
const DIVISION_PLACES: u16 = 24;

/// The bytes of a standings row.
const ROW_BYTES: u16 = 18;

/// A competition's type that is no league's (a cup's).
const CUP_COMPETITION: i16 = 1;

/// The stages a decided contest was of: a stage title's, a season end's.
const STAGES: [u8; 4] = [0, 1, 2, 0xFF];

/// The upstream names held a session starts with (`s_tieName`, `s_pName`, `s_kName`,
/// `s_kShort`).
const FIRST_NAMES: [&str; 4] = ["PLAY-OUT", "PLAY-OFF", "PLAY-OFF", "PLAY-OFF"];

/// World 2026-27's contests (upstream's names).
fn contests() -> PlayoffContests {
    let names = |name: &str, short: &str| ContestNames {
        name: name.to_owned(),
        short: short.to_owned(),
    };
    PlayoffContests {
        knockout_id: KNOCKOUT,
        groups_id: GROUPS,
        groups_template: SymbolId("_euroCup".to_owned()),
        default_names: names("PLAY-OFF", "PLAY-OFF"),
        group_play_out: names("PLAY-OUT ", "PLAY-OUT"),
        group_placement: names("PLAY-OFF ", "PLAY-OFF"),
        upper_play_out: names("PLAY-OUT SERIE B", "PLAY-OUT"),
        upper_play_off: names("PLAY-OFF SERIE B", "PLAY-OFF"),
        lower_play_off: names("PLAY-OFF SERIE C", "PLAY-OFF"),
        preliminary_round: "PRELIMINARY ROUND".to_owned(),
    }
}

/// League `index`'s play-off rules as World 2026-27's tables state them (its names among
/// them).
fn playoff_league(tables: &SeasonTables, index: usize) -> PlayoffLeague {
    let league = &tables.playoffs[index];
    let some = |byte: u8| (byte != NONE_BYTE).then_some(byte);
    PlayoffLeague {
        country: league.country,
        divisions: league.divisions,
        promoted: league.promoted.clone(),
        relegated: league.relegated.clone(),
        fixed_tiers: (league.italy != 0).then_some(FixedTiers {
            upper: league.serie_b,
            lower_first: league.group_first,
            lower_groups: league.groups,
        }),
        spec: league.spec.clone(),
        second_teams: league
            .seconds
            .iter()
            .map(|&[ordinal, first]| SecondTeam {
                ordinal,
                first: some(first),
            })
            .collect(),
        second_top: some(league.second_top),
        second_play_offs: league.second_flags & 1 != 0,
        second_leave_lowest: league.second_flags & 2 != 0,
        play_offs: league
            .names
            .iter()
            .map(|(name, short)| PlayOffTexts {
                name: name.clone(),
                short: short.clone(),
                then: None,
                rounds: vec![None; 12],
                record: None,
            })
            .collect(),
        combined: None,
        winners: Vec::<WinnersLine>::new(),
        promedio: tables
            .promedio
            .iter()
            .find(|(country, _)| *country == league.country)
            .map_or_else(Vec::new, |(_, clubs)| {
                clubs
                    .iter()
                    .map(|club| PromedioClub {
                        ordinal: club.ordinal,
                        points: [club.points_two, club.points_one],
                        matches: [club.matches_two, club.matches_one],
                    })
                    .collect()
            }),
    }
}

/// `country`'s levels as the groups file holds them, none for none.
fn groups(tables: &SeasonTables, country: u8) -> Option<GroupLeague> {
    tables
        .groups
        .iter()
        .find(|league| league.country == country)
        .map(|league| GroupLeague {
            country,
            levels: league
                .levels
                .iter()
                .map(|(first, groups, sizes, name)| GroupLevel {
                    first: *first,
                    sizes: sizes[..usize::from(*groups).min(sizes.len())].to_vec(),
                    name: name.clone(),
                })
                .collect(),
            clubs: Vec::new(),
        })
}

/// Our state as upstream's.
fn play_state(state: &PlayoffState) -> PlayState {
    let entrants = |field: fn(&Entrant) -> u16| state.entrants.map(|entrant| field(&entrant));
    let bytes = |field: fn(&Entrant) -> u8| state.entrants.map(|entrant| field(&entrant));
    let mut round = [[0u8; 3]; ROUND_TIES];
    for (slot, tie) in round.iter_mut().zip(&state.round) {
        *slot = [tie.first, tie.second, tie.tie];
    }
    PlayState {
        kind: ContestKind::byte(state.kind),
        count: state.count,
        penalties: state.penalties,
        rules: state.rules,
        final_rules: state.final_rules,
        teams: entrants(|entrant| entrant.team),
        priorities: bytes(|entrant| entrant.priority),
        points: entrants(|entrant| entrant.points),
        won: entrants(|entrant| entrant.won),
        scored: entrants(|entrant| entrant.scored),
        places: bytes(|entrant| entrant.place),
        groups: bytes(|entrant| entrant.group),
        cup: state.cup,
        ties: state.ties,
        round,
        winner: state.winner,
        country: state.country,
        play_off: state.play_off,
        stage: state.stage,
        season: state.season,
        week: state.week,
        winners: state.results.map(|result| result.winner),
        losers: state.results.map(|result| result.loser),
        globals: entrants(|entrant| entrant.global),
        first_game: state.first_game,
        skipped: state.skipped,
        part_end: state.part_end,
        more: state.more,
        series: state.results.map(|result| result.series),
    }
}

/// Our early tables as upstream's.
fn early_setup(state: &PlayoffState) -> EarlySetup {
    let mut rows = Box::new([[[0u16; 8]; 24]; 9]);
    for (table, kept) in rows.iter_mut().zip(&state.early_tables) {
        for (row, kept) in table.iter_mut().zip(&kept.rows) {
            *row = [
                kept.team,
                kept.played,
                kept.won,
                kept.drawn,
                kept.lost,
                kept.scored,
                kept.conceded,
                kept.points,
            ];
        }
    }
    EarlySetup {
        early: state.early,
        divisions: state.early_tables.map(|table| table.division),
        counts: state.early_tables.map(|table| table.count),
        rows,
    }
}

/// Our record as upstream's `s_rec`.
fn as_slot(contest: &ContestRecord) -> SlotRecord {
    let record = &contest.record;
    let mut clubs = [0; CLUBS];
    for (slot, &team) in clubs.iter_mut().zip(&contest.teams) {
        *slot = team;
    }
    let [name, short] = &contest.names;
    SlotRecord {
        comp_id: record.comp_id,
        kind: CUP_TYPE,
        team_number: contest.country.cast_signed(),
        weeks: [record.begin_month, record.end_month],
        flags: FLAGS,
        rounds_override: record.num_rounds_override,
        teams: record.teams,
        away_goals: record.away_goals_mode,
        substitutes: record.substitutes.cast_signed(),
        round_string_base: record.round_string_base,
        round_rules: std::array::from_fn(|at| record.round_rules[at].cast_signed()),
        names: [name.clone().into_bytes(), short.clone().into_bytes()],
        clubs,
    }
}

/// A tournament's record as upstream lays it out, read as ours, and its header's country.
fn tournament(bytes: &RecordBytes) -> (TournamentRecord, i8) {
    let header = &bytes.header;
    assert_eq!(header.len(), TOURNAMENT_HEADER, "a tournament's header");
    let byte = |at: usize| header[at].cast_signed();
    let record = TournamentRecord {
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
        round_rules: bytes.round_rules,
        seeds: bytes.seeds.clone(),
    };
    (record, byte(COUNTRY_AT))
}

/// The game's template of a contest of groups (`_euroCup`), read as ours.
fn groups_template(oracle: &mut Oracle) -> TournamentRecord {
    tournament(&oracle.conti_templates().0).0
}

/// Upstream's contest of groups' record and ours alike: its record, its country, its names.
fn groups_alike(upstream: &RecordBytes, ours: &GroupsRecord) -> Result<(), TestCaseError> {
    let (record, country) = tournament(upstream);
    prop_assert_eq!(&record, &ours.record, "the record");
    prop_assert_eq!(country, ours.country.cast_signed(), "its country");
    let names = ours.names.clone().map(String::into_bytes);
    prop_assert_eq!(&upstream.names, &names, "its names");
    Ok(())
}

/// Play-off `play_off`'s group contest in `rules`, none for none.
fn shape(rules: &PlayoffRules, play_off: u8) -> Option<GroupShape> {
    spec_at(rules.league(), i32::from(play_off))
        .ok()
        .flatten()
        .and_then(|spec| group_shape_of(spec).ok().flatten())
}

/// The header play-off's record as ours reads it.
fn header(header: (i8, i8, i8)) -> CupRecord {
    CupRecord {
        comp_id: 0,
        begin_month: header.0,
        end_month: header.1,
        seed_reorder: 0,
        num_rounds_override: 0,
        teams: 0,
        away_goals_mode: 0,
        substitutes: header.2.cast_unsigned(),
        round_string_base: 0,
        round_rules: Vec::new(),
    }
}

/// The names held, ours as upstream's.
fn held(level: &LevelNames, knockout: &ContestNames) -> HeldNames {
    [
        level.play_out.clone().into_bytes(),
        level.placement.clone().into_bytes(),
        knockout.name.clone().into_bytes(),
        knockout.short.clone().into_bytes(),
    ]
}

/// A name of a few letters.
fn name(room: usize) -> impl Strategy<Value = String> {
    vec(
        prop::sample::select(b"ABCDEFGHIJKLMNOPQRSTUVWXYZ -".to_vec()),
        1..=room,
    )
    .prop_map(|bytes| String::from_utf8(bytes).expect("letters"))
}

/// A record's case: the kind (an index of `KINDS`), the entrants, the rules, the spec's league
/// and play-off and its part, the week, the header, the club's file, the names held.
#[derive(Debug, Clone)]
struct RecordCase {
    kind: usize,
    count: u8,
    teams: Vec<u16>,
    rules: (u8, u8, u8),
    league: usize,
    play_off: u8,
    part: (u8, u8),
    week: u8,
    header: (i8, i8, i8),
    club_file: u8,
    names: (String, String, String, String),
}

/// The play-offs a league's spec may hold that a case looks among for a contest of groups.
const PLAY_OFFS: u8 = 8;

/// The kinds a record's case draws, none among them.
const KINDS: [Option<ContestKind>; 8] = [
    None,
    Some(ContestKind::UpperPlayOff),
    Some(ContestKind::UpperPlayOut),
    Some(ContestKind::LowerPlayOff),
    Some(ContestKind::GroupTie),
    Some(ContestKind::Placement),
    Some(ContestKind::Spec),
    Some(ContestKind::Groups),
];

fn record_case() -> impl Strategy<Value = RecordCase> {
    (
        (
            prop_oneof![1 => 0..KINDS.len(), 2 => Just(6usize)],
            prop_oneof![3 => 2..=32u8, 1 => any::<u8>()],
            vec(any::<u16>(), 32),
            (any::<u8>(), any::<u8>(), 0..=1u8),
        ),
        (
            any::<usize>(),
            0..8u8,
            (0..12u8, prop_oneof![Just(0u8), 0..12u8]),
            prop_oneof![Just(0u8), any::<u8>()],
        ),
        (any::<i8>(), any::<i8>(), any::<i8>()),
        any::<u8>(),
        (name(23), name(23), name(23), name(15)),
    )
        .prop_map(
            |(
                (kind, count, teams, rules),
                (league, play_off, part, week),
                header,
                club_file,
                names,
            )| {
                RecordCase {
                    kind,
                    count,
                    teams,
                    rules,
                    league,
                    play_off,
                    part,
                    week,
                    header,
                    club_file,
                    names,
                }
            },
        )
}

/// `case`'s record built and restored on both sides, alike.
fn record_alike(case: &RecordCase) -> Result<(), TestCaseError> {
    let mut oracle = Oracle::lock();
    let tables = oracle.world_2627_season_tables();
    let with_spec: Vec<usize> = (0..tables.playoffs.len())
        .filter(|&index| tables.playoffs[index].spec.is_some())
        .collect();
    // A contest of groups' case of a play-off that is one, when a league has one.
    let grouped: Vec<(usize, u8)> = with_spec
        .iter()
        .flat_map(|&index| {
            let rules = PlayoffRules::of(playoff_league(&tables, index), 0);
            (0..PLAY_OFFS)
                .filter(|&play_off| shape(&rules, play_off).is_some())
                .map(|play_off| (index, play_off))
                .collect::<Vec<_>>()
        })
        .collect();
    let (index, play_off) = match grouped.as_slice() {
        [_, ..] if KINDS[case.kind] == Some(ContestKind::Groups) => {
            grouped[case.league % grouped.len()]
        }
        _ => (with_spec[case.league % with_spec.len()], case.play_off),
    };
    let data = playoff_league(&tables, index);
    let country = data.country;
    let rules = PlayoffRules::of(data, 0);
    let mut state = PlayoffState {
        kind: KINDS[case.kind],
        count: case.count,
        penalties: case.rules.2,
        rules: case.rules.0,
        final_rules: case.rules.1,
        country,
        play_off,
        first_game: case.part.0,
        part_end: case.part.1,
        week: case.week,
        ..PlayoffState::default()
    };
    for (entrant, &team) in state.entrants.iter_mut().zip(&case.teams) {
        entrant.team = team;
    }
    let spec = spec_at(rules.league(), i32::from(play_off))
        .map_err(|error| TestCaseError::fail(format!("{error}")))?;
    // A part starts at its end at the latest, as every build makes it: past it, upstream's
    // bracket shifts by a negative count and doubles forever.
    let all = spec.and_then(games).map_or(0, |games| {
        u8::try_from(games.len()).expect("12 game rounds")
    });
    state.first_game = state.first_game.min(state.part_end_of(all));
    let play_off = PlayOff {
        knockout_id: KNOCKOUT,
        groups_id: GROUPS,
        preliminary: "",
        spec,
        round_names: None,
        then: None,
    };
    let contests = contests();
    let (tie, placement, contest, short) = case.names.clone();
    let level_names = LevelNames {
        play_out: tie,
        placement,
    };
    let knockout = ContestNames {
        name: contest,
        short,
    };
    let header_record = header(case.header);
    let facts = RecordFacts {
        header: &header_record,
        play_off: &play_off,
        contests: &contests,
        level_names: &level_names,
        country: case.club_file,
    };
    let setup = SlotSetup {
        state: play_state(&state),
        names: held(&level_names, &knockout),
        header: case.header,
        club_file: case.club_file,
    };
    let built = oracle.world_playoff_slot_record(&setup, false);
    let ours = state.record(&facts, &knockout);
    prop_assert_eq!(&built.record, &as_slot(&ours), "built");
    let restored = oracle.world_playoff_slot_record(&setup, true);
    let mut names = knockout.clone();
    let ours = state.restore_slot(&facts, Some(rules.data()), &mut names);
    prop_assert_eq!(restored.in_slot, (ours.is_some(), true), "in the slot");
    if let Some(ours) = &ours {
        prop_assert_eq!(&restored.record, &as_slot(ours), "restored");
    }
    prop_assert_eq!(&restored.names, &held(&level_names, &names), "the names");
    let template = groups_template(&mut oracle);
    let groups = oracle.world_playoff_groups_record(&setup);
    let mut names = knockout.clone();
    let ours = state
        .groups_slot(
            &template,
            (GROUPS, Some(&rules), &contests.default_names),
            &mut names,
        )
        .map_err(|error| TestCaseError::fail(format!("{error}")))?;
    prop_assert_eq!(
        groups.record.is_some(),
        ours.is_some(),
        "a contest of groups"
    );
    if let (Some(upstream), Some(ours)) = (&groups.record, &ours) {
        groups_alike(upstream, ours)?;
    }
    prop_assert_eq!(
        &groups.names,
        &held(&level_names, &names),
        "the names after"
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    #[test]
    fn a_contest_s_record_is_upstreams(case in record_case()) {
        record_alike(&case)?;
    }
}

/// Division `division`'s table of `country` (its first global number `base`): `clubs` rows of
/// `lines`' figures in turn, the points falling by their drops.
fn table(
    country: u8,
    base: u16,
    division: u8,
    clubs: usize,
    lines: &[(u16, u16, u16, u16)],
) -> Vec<TableRow> {
    let mut points = 80u16;
    (0..clubs)
        .map(|place| {
            let (won, scored, conceded, drop) = lines[place % lines.len()];
            points = points.saturating_sub(drop);
            let slot =
                u16::from(division) * DIVISION_PLACES + u16::try_from(place).expect("32 places");
            TableRow {
                global: base.wrapping_add(slot),
                row: EarlyRow {
                    team: u16::from_be_bytes([country, slot.to_le_bytes()[0]]),
                    played: 30,
                    won,
                    drawn: 5,
                    lost: 5,
                    scored,
                    conceded,
                    points,
                },
            }
        })
        .collect()
}

/// `table`'s competition by place, row `n` of identity `n` (the career club's -1 at `mine`).
fn competition(table: &[TableRow], mine: Option<usize>) -> RunningCompetition {
    let mut competition = RunningCompetition::default();
    competition.set_num_teams(i16::try_from(table.len()).expect("a few"));
    for (row, club) in table.iter().enumerate().take(64) {
        let team = if mine == Some(row) {
            -1
        } else {
            i32::try_from(row).expect("64")
        };
        competition.set_row(
            row,
            StandingsRow {
                team,
                line: Line {
                    played: club.row.played,
                    won: club.row.won,
                    drawn: club.row.drawn,
                    lost: club.row.lost,
                    goals_for: club.row.scored,
                    goals_against: club.row.conceded,
                    points: club.row.points,
                },
            },
        );
        competition.set_team_entry_offset(row, u16::try_from(row).expect("64") * ROW_BYTES);
    }
    competition
}

/// `table`'s season, simulated early as division `division`.
fn early_season(division: u16, table: &[TableRow]) -> EarlySeason {
    EarlySeason {
        division,
        image: Box::new(*competition(table, None).image()),
        teams: Teams {
            selected: table
                .iter()
                .enumerate()
                .map(|(index, club)| (format!("T{index}").into_bytes(), club.global))
                .collect(),
            career: (b"CAREER".to_vec(), 0),
        },
        words: table.iter().map(|club| club.row.team).collect(),
    }
}

/// A table's teams by identity (the career club's -1 at `mine`).
struct Numbers<'a> {
    table: &'a [TableRow],
    mine: Option<usize>,
}

impl TableTeams for Numbers<'_> {
    fn name(&self, identity: i32) -> Option<Vec<u8>> {
        Some(identity.to_string().into_bytes())
    }

    fn numbers(&self, identity: i32) -> Option<TeamNumbers> {
        let place = if identity == -1 {
            self.mine?
        } else {
            usize::try_from(identity).ok()?
        };
        let row = self.table.get(place)?;
        Some(TeamNumbers {
            word: row.row.team,
            global: row.global,
        })
    }
}

/// A career's error: the library's or a table's.
#[derive(Debug)]
enum CareerError {
    Rules(RulesError),
    Play,
}

impl From<RulesError> for CareerError {
    fn from(error: RulesError) -> Self {
        Self::Rules(error)
    }
}

impl From<openswos_core::competition::league::PlayError> for CareerError {
    fn from(_: openswos_core::competition::league::PlayError) -> Self {
        Self::Play
    }
}

/// The career as a case has it.
struct Career {
    rules: PlayoffRules,
    base: u16,
    levels: Option<Levels>,
    knockouts: Knockouts,
    titles: StageTitles,
    promedio: Promedio,
    winners: Winners,
    club: u16,
    seasons: u8,
    early: Vec<(u8, Vec<TableRow>)>,
    cup_winners: (u16, u16),
    names: Option<ContestNames>,
    defaults: ContestNames,
}

impl EarlySeasons for Career {
    type Error = CareerError;

    fn season(&mut self, division: u8) -> Result<Vec<TableRow>, CareerError> {
        Ok(self
            .early
            .iter()
            .find(|(early, _)| *early == division)
            .map(|(_, rows)| rows.clone())
            .unwrap_or_default())
    }

    fn league_cup_winner(&mut self) -> Result<Option<u16>, CareerError> {
        let (before, early) = self.cup_winners;
        let winner = if before == 0 { early } else { before };
        Ok((winner != 0).then_some(winner))
    }
}

impl ContestCareer for Career {
    fn club(&self) -> u16 {
        self.club
    }

    fn seasons(&self) -> u8 {
        self.seasons
    }

    fn rules(&self, country: u8) -> Option<&PlayoffRules> {
        (country == self.rules.country().0).then_some(&self.rules)
    }

    fn default_names(&self) -> &ContestNames {
        &self.defaults
    }

    fn with_season<R>(
        &mut self,
        country: u8,
        state: &PlayoffState,
        f: impl FnOnce(&Knockouts, &PlayoffRules, &mut KnockoutSeason<'_>) -> R,
    ) -> Option<R> {
        if country != self.rules.country().0 {
            return None;
        }
        let mut host = PlayedHost {
            state,
            titles: &self.titles,
            seasons: self.seasons,
        };
        let mut season = career_season(
            self.club,
            None,
            (&mut self.promedio, &mut self.winners),
            &mut host,
            self.base,
            self.levels.as_ref(),
        );
        Some(f(&self.knockouts, &self.rules, &mut season))
    }

    fn set_names(&mut self, names: ContestNames) {
        self.names = Some(names);
    }
}

/// A lower group (from the lower tier's first) and a place in it.
type GroupPlace = (u8, usize);

/// A league end's case: the league (a fixed tiers' one first), the division, its clubs and
/// lines, the career club's place (none: a stranger), the other divisions' clubs, the league
/// cup's winners (a place of a lower group, none), slot 4 taken, the key, the header, the
/// state before (none, a decided contest of a stage, one under way), the world's seasons.
#[derive(Debug, Clone)]
struct EndCase {
    league: (u8, usize),
    division: u8,
    clubs: usize,
    lines: Vec<(u16, u16, u16, u16)>,
    mine: Option<usize>,
    others: Vec<u8>,
    cup_winners: (Option<GroupPlace>, Option<GroupPlace>),
    slot_taken: (bool, bool),
    key: u8,
    header: (i8, i8, i8),
    before: u8,
    stage: u8,
    seasons: u8,
    not_a_league: bool,
}

fn end_case() -> impl Strategy<Value = EndCase> {
    let winner = prop_oneof![1 => Just(None), 2 => (0..3u8, 0..14usize).prop_map(Some)];
    (
        (
            (0..3u8, any::<usize>()),
            prop_oneof![6 => 0..8u8, 1 => any::<u8>()],
            prop_oneof![8 => 4..=24usize, 1 => 2..=34usize],
            vec((0..20u16, 0..60u16, 0..60u16, 0..4u16), 1..=26),
            prop_oneof![6 => (0..24usize).prop_map(Some), 1 => Just(None)],
            vec(prop_oneof![4 => 11..=24u8, 1 => 2..=26u8], 9),
        ),
        (winner.clone(), winner),
        (
            prop_oneof![9 => Just(false), 1 => Just(true)],
            prop_oneof![9 => Just(false), 1 => Just(true)],
        ),
        (any::<u8>(), (any::<i8>(), any::<i8>(), any::<i8>())),
        (
            prop_oneof![6 => Just(0u8), 2 => Just(1u8), 1 => Just(2u8)],
            prop::sample::select(STAGES.to_vec()),
            any::<u8>(),
            prop_oneof![19 => Just(false), 1 => Just(true)],
        ),
    )
        .prop_map(
            |(
                (league, division, clubs, lines, mine, others),
                cup_winners,
                slot_taken,
                (key, header),
                (before, stage, seasons, not_a_league),
            )| EndCase {
                league,
                division,
                clubs,
                lines,
                mine,
                others,
                cup_winners,
                slot_taken,
                key,
                header,
                before,
                stage,
                seasons,
                not_a_league,
            },
        )
}

/// `case`'s league end on both sides, alike: ours, and the contest's kind after; none when ours
/// builds a group contest or the library refuses (upstream's quiet refusals: not compared).
fn end_alike(case: &EndCase) -> Result<Option<(LeagueEnded, u8)>, TestCaseError> {
    let mut oracle = Oracle::lock();
    let tables = oracle.world_2627_season_tables();
    let tiered: Vec<usize> = (0..tables.playoffs.len())
        .filter(|&index| tables.playoffs[index].italy != 0)
        .collect();
    let grouped: Vec<usize> = (0..tables.playoffs.len())
        .filter(|&index| {
            let rules = PlayoffRules::of(playoff_league(&tables, index), 0);
            (0..PLAY_OFFS).any(|play_off| shape(&rules, play_off).is_some())
        })
        .collect();
    let pool: Vec<usize> = match case.league.0 {
        1 if !tiered.is_empty() => tiered,
        2 if !grouped.is_empty() => grouped,
        _ => (0..tables.playoffs.len()).collect(),
    };
    let index = pool[case.league.1 % pool.len()];
    let data = playoff_league(&tables, index);
    let country = data.country;
    let divisions = data.divisions.max(1);
    let tiers = data.fixed_tiers;
    let base = oracle.team_file_base(country);
    let division = if case.division < 8 {
        case.division % divisions
    } else {
        case.division
    };
    let own = table(country, base, division, case.clubs, &case.lines);
    let mine = case.mine.map(|mine| mine % case.clubs);
    let club = mine.map_or(u16::from_be_bytes([country, NONE_BYTE]), |mine| {
        own[mine].row.team
    });
    let others: Vec<(u8, Vec<TableRow>)> = (0..divisions.max(8))
        .filter(|&other| other != division)
        .map(|other| {
            let clubs = usize::from(case.others[usize::from(other) % case.others.len()]);
            (other, table(country, base, other, clubs, &case.lines))
        })
        .collect();
    let winner_of = |pick: Option<(u8, usize)>| {
        let tiers = tiers?;
        let (group, place) = pick?;
        let group = tiers.lower_first.wrapping_add(group);
        let rows = if group == division {
            &own
        } else {
            &others.iter().find(|(other, _)| *other == group)?.1
        };
        rows.get(place).map(|row| row.row.team)
    };
    let cup_winners = (
        winner_of(case.cup_winners.0).unwrap_or(0),
        winner_of(case.cup_winners.1).unwrap_or(0),
    );
    let mut before = PlayoffState::default();
    match case.before {
        0 => {}
        1 => {
            before.kind = Some(ContestKind::Spec);
            before.winner = club | 1;
            before.stage = case.stage;
            before.count = 4;
            before.country = country;
        }
        _ => {
            before.kind = Some(ContestKind::GroupTie);
            before.count = 2;
        }
    }
    let mut competition = competition(&own, mine);
    if case.not_a_league {
        competition.set_competition_type(CUP_COMPETITION);
    }
    let selected: Vec<(Vec<u8>, u16)> = own
        .iter()
        .enumerate()
        .map(|(place, row)| (format!("T{place}").into_bytes(), row.global))
        .collect();
    let career_global = mine.map_or(0, |mine| own[mine].global);
    let groups = groups(&tables, country);
    let contests = contests();
    let first = FIRST_NAMES.map(str::to_owned);
    let mut level_names = LevelNames {
        play_out: first[0].clone(),
        placement: first[1].clone(),
    };
    let knockout_before = ContestNames {
        name: first[2].clone(),
        short: first[3].clone(),
    };
    let setup = LeagueEndSetup {
        slot: SlotSetup {
            state: play_state(&before),
            names: held(&level_names, &knockout_before),
            header: case.header,
            club_file: country,
        },
        club,
        seasons: case.seasons,
        division: u16::from(division),
        image: Box::new(*competition.image()),
        teams: Teams {
            selected,
            career: (b"CAREER".to_vec(), career_global),
        },
        words: own.iter().map(|row| row.row.team).collect(),
        early_seasons: others
            .iter()
            .map(|(other, rows)| early_season(u16::from(*other), rows))
            .collect(),
        cup_winner: cup_winners.0,
        early_cup_winner: cup_winners.1,
        slot_taken: case.slot_taken.0,
        euro_slot_taken: case.slot_taken.1,
        key: case.key,
    };
    let mut career = Career {
        rules: PlayoffRules::of(data, base),
        base,
        levels: tables
            .groups
            .iter()
            .find(|league| league.country == country)
            .map(|league| Levels {
                first: league.levels.iter().map(|level| level.0).collect(),
            }),
        knockouts: Knockouts::default(),
        titles: StageTitles::default(),
        promedio: Promedio::default(),
        winners: Winners::default(),
        club,
        seasons: case.seasons,
        early: others.clone(),
        cup_winners,
        names: None,
        defaults: contests.default_names.clone(),
    };
    let teams = Numbers { table: &own, mine };
    let end = LeagueEnd {
        competition: &competition,
        teams: &teams,
        division: u16::from(division),
        country,
        groups: groups.as_ref(),
        contests: &contests,
        slot_taken: case.slot_taken.0,
        euro_slot_taken: case.slot_taken.1,
        key: case.key,
        header_begin: case.header.0.cast_unsigned(),
        cup_winner: cup_winners.0,
    };
    let mut state = before;
    let ended = match state.career_league_ended(&mut career, &end, &mut level_names) {
        Err(CareerError::Rules(RulesError::Check(_) | RulesError::ContestTables)) => {
            return Ok(None);
        }
        Ok(ended) => ended,
        Err(error) => return Err(TestCaseError::fail(format!("{error:?}"))),
    };
    let after = oracle.world_playoff_league_end(&setup);
    let template = groups_template(&mut oracle);
    drop(oracle);
    let result = i32::from(ended != LeagueEnded::None);
    prop_assert_eq!(after.result, result, "{:?}", ended);
    let knockout = career.names.clone().unwrap_or(knockout_before);
    prop_assert_eq!(&after.names, &held(&level_names, &knockout), "the names");
    if ended == LeagueEnded::Slot4 {
        let spec = spec_at(career.rules.league(), i32::from(state.play_off))
            .map_err(|error| TestCaseError::fail(format!("{error}")))?;
        let play_off = PlayOff {
            knockout_id: KNOCKOUT,
            groups_id: GROUPS,
            preliminary: "",
            spec,
            round_names: None,
            then: None,
        };
        let header_record = header(case.header);
        let facts = RecordFacts {
            header: &header_record,
            play_off: &play_off,
            contests: &contests,
            level_names: &level_names,
            country,
        };
        let ours = state.record(&facts, &knockout);
        prop_assert_eq!(after.record.as_ref(), Some(&as_slot(&ours)), "the record");
        prop_assert_eq!((&after.retired[..], &after.set[..]), (&[4][..], &[4][..]));
        // `put_in_slot4` lays its first round out (the competition's side: world_playoff_play).
        state.first_round(&mut RunningCompetition::default(), &play_off, &mut 0);
    } else {
        prop_assert_eq!(after.record, None);
    }
    if ended == LeagueEnded::Groups {
        let shape = shape(&career.rules, state.play_off)
            .ok_or_else(|| TestCaseError::fail("a contest of groups' shape"))?;
        let ours = state.groups_record(&template, &shape, (GROUPS, &knockout));
        let upstream = after
            .groups
            .as_ref()
            .ok_or_else(|| TestCaseError::fail("upstream's into the slot"))?;
        groups_alike(upstream, &ours)?;
        let (slot, index) = EURO_SLOT;
        prop_assert_eq!(
            (&after.retired[..], &after.selected[..]),
            (&[slot][..], &[index][..])
        );
        prop_assert!(after.set.is_empty(), "no slot 4");
    } else {
        prop_assert_eq!(&after.groups, &None);
        prop_assert!(
            after.selected.is_empty(),
            "nothing into the European cups' slot"
        );
    }
    prop_assert_eq!(&after.state, &play_state(&state), "the state");
    prop_assert_eq!(&after.early, &early_setup(&state), "its early tables");
    Ok(Some((ended, ContestKind::byte(state.kind))))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    #[test]
    fn the_league_s_end_builds_upstreams_contest(case in end_case()) {
        end_alike(&case)?;
    }
}

#[test]
fn some_ends_fill_slot_4_with_each_kind() {
    let mut runner = proptest::test_runner::TestRunner::deterministic();
    let mut ends = [0; 4];
    let mut kinds = [0; 8];
    for _ in 0..512 {
        let case = end_case().new_tree(&mut runner).expect("a case").current();
        match end_alike(&case).expect("alike") {
            Some((LeagueEnded::None, _)) => ends[0] += 1,
            Some((LeagueEnded::Kept, _)) => ends[1] += 1,
            Some((LeagueEnded::Slot4, kind)) => {
                ends[2] += 1;
                kinds[usize::from(kind) % kinds.len()] += 1;
            }
            Some((LeagueEnded::Groups, _)) => ends[3] += 1,
            None => {}
        }
    }
    let filled = kinds.iter().filter(|&&count| count > 0).count();
    assert!(
        ends.iter().all(|&count| count > 0) && filled >= 4,
        "none, kept, slot 4, groups: {ends:?}; slot 4's kinds: {kinds:?}"
    );
}
