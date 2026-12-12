//! `openswos_core::career::roster` against upstream's src/career_status.c, src/teams.c,
//! src/transfer_market.c and src/training_match.c: a random career (the club's 32 records of random
//! positions, names, shirts and goals, their forms half a trialist's or a reserve's, their prices
//! mostly within the steps, now and then 255; its record's number now and then not the career's;
//! its players mostly 16 to 29, now and then 16 exactly, 30 to 32 or fewer than 16; its line-up,
//! the menus' positions and the training match's players mostly orders of its records, the
//! positions now and then the line-up, the training match's players now and then the line-up's; the
//! menus' current team now and then the club, its copy random; its transfer list, its offers, its
//! selected (now and then the club among them) and transfer market's teams; the primary slot a
//! tournament's or another's, its stage's teams and first round's legs mostly small; a national
//! team's manager or a sacked one now and then), random offers' params, the world's own squad
//! numbers or not, both generators at random states: the club's players leaving and coming after a
//! match (`CheckPlayersLeavingComing`), a trialist joining (`AddTrialPlayer`,
//! `TrainingMatch_AddTrialPlayerAtPosition`) or a player removed (`RemovePlayerFromTeam`, mostly
//! one the line-up fields), a selected team's player into the career contest
//! (`AddCareerTeamPlayer`, the contest holding some of theirs), a trialist joining for a match
//! (`TrainingMatch_AddTrialPlayerToSelectedTeam`), the squad made ready for a match or a training
//! game (`TrainingMatch_AdjustSelectedTeamRosterForTrialists`: the club, the menus' current team
//! or a selected team counted, a random availability's mode and bench, the club's players now and
//! then on loan, injured or a B team's call-ups, the params' count's mode random), a new player's
//! place (`Career_NewPlayerSquadPos`). What the chairman says (each message's code and name), the
//! records the world is told left, the place, each halt, the career and the generators after
//! alike. Cases ours refuses (records or players past the club's, a place past its
//! players, a price past the steps, a zero divisor, no players or no selected team of the club's
//! country to make a trialist by, a trialist's wage while the menus show the club: upstream reads
//! or writes past its arrays, divides by zero, draws for ever, or reads a modifier at an address of
//! its layout) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::{ByteReader, Importer};
use openswos_core::career::contest::{PickError, pick_contest_player};
use openswos_core::career::market::MarketError;
use openswos_core::career::match_stats::Game;
use openswos_core::career::national_squad::{NationalSquadError, empty_squad};
use openswos_core::career::params::CareerParams;
use openswos_core::career::roster::{
    ExtraPlayer, Roster, RosterError, WorldSquad, add_match_trialist, add_season_trialists,
    add_trial_player, add_trial_player_at, adjust_for_trialists, leaving_coming, new_player_place,
    remove_player, try_add_trial_player_at, use_match_team,
};
use openswos_core::career::squads::{BTeamError, ReturnContext};
use openswos_core::career::state::{
    CareerState, Contests, HeldTeam, Markets, SeasonTotals, TRANSFER_OFFER_LEN, TRANSFER_OFFERS,
    Teams,
};
use openswos_core::career::team_file::{TeamFiles, TeamReader};
use openswos_core::career::training::{
    SideNames, TrainingError, TrainingPlayer, build_b_team, play_training_game, restore_last_match,
    restore_team_selection, save_last_match, team_changed,
};
use openswos_core::career::transfer::TransferError;
use openswos_core::career::trialist::TrialistError;
use openswos_core::career::wages::{WageError, WageFacts};
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::slot::SLOT_LEN;
use openswos_core::competition::team_pool::TeamPools;
use openswos_core::played::selector::LineUpAsked;
use openswos_core::played::{FixtureGame, friendly_game, friendly_line_up};
use openswos_core::sim::{
    CAREER_LINE_UP, CAREER_RECORD_LEN, PLAYER_LEN, RECORD_LEN, SimError, StatusMode, StatusRules,
};
use openswos_oracle::Oracle;
use openswos_oracle::career::{RosterCall, RosterOutcome, WageFacts as OracleFacts};
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use openswos_tac_resource::TeamTactics;
use proptest::prelude::*;
use squad_names::{COUNTRY, FIRST, NAME_AT, NAME_LEN, PRICE_AT, WORLD, country, name, team};
use std::path::PathBuf;

/// A player record's offsets: his shirt, his position and face, his form.
const SHIRT_AT: usize = 2;

/// See [`SHIRT_AT`].
const FACE_AT: usize = 26;

/// See [`SHIRT_AT`].
const FORM_AT: usize = 37;

/// The position bits' shift.
const POSITION_SHIFT: u8 = 5;

/// A trialist's form byte, a reserve's.
const TRIAL_FORMS: [u8; 2] = [0x9B, 0x9A];

/// The price steps.
const STEPS: u8 = 50;

/// The club's number, another its record's now and then.
const CLUB: u16 = 0x0A01;

/// See [`CLUB`].
const ANOTHER: u16 = 0x0A05;

/// The transfer list's entries the test fills.
const LISTED: usize = 5;

/// A tournament's type.
const TOURNAMENT: i16 = 2;

/// The club's records (the line-up's 32 places).
const RECORDS: u8 = 32;

/// The career contest's entries' bytes.
const CONTEST_ENTRY_LEN: usize = 4;

/// The training match's saved tactics' bytes; the unavailable players' lookup's.
const SAVED_TACTICS: usize = 2;

/// See [`SAVED_TACTICS`].
const LOOKUP: usize = 80;

/// The starters.
const STARTERS: usize = 11;

/// The world told of the records leaving; each record's B team's call-up's kind (0 none).
#[derive(Debug, Default)]
struct Told(Vec<u16>, Vec<u8>);

impl WorldSquad for Told {
    fn own_leaving(&mut self, _: &mut CareerState, slot: usize) {
        self.0.push(u16::try_from(slot).expect("a record"));
    }

    fn wage_facts(&mut self, _: &CareerState, slot: usize) -> WageFacts {
        WageFacts {
            own_extra: false,
            match_call_up: self.1.get(slot) == Some(&MATCH_CALL_UP),
        }
    }

    fn market_pick(&mut self, _: &CareerState, _: u16, pick: u16, _: &mut Rng) -> u16 {
        pick
    }

    fn extra_player(&mut self, _: &CareerState, _: u16, _: u16) -> Option<ExtraPlayer> {
        None
    }

    fn extra_record(&mut self, _: &CareerState, _: u16, _: u16) -> Option<&mut [u8; PLAYER_LEN]> {
        None
    }

    fn called_up(&self, _: &CareerState, slot: usize) -> bool {
        self.1.get(slot).is_some_and(|&kind| kind != 0)
    }

    fn extra_left(&mut self, _: &mut CareerState, _: u16, _: u16, _: &[u8]) {}

    fn after_sale<F: TeamFiles>(
        &mut self,
        _: &mut CareerState,
        _: (&TeamReader<'_, F>, &CareerParams),
        _: (u16, u16),
    ) -> Result<(), TransferError> {
        Ok(())
    }

    fn take_added(&mut self, _: &mut CareerState) -> bool {
        false
    }

    fn club_loaded(&mut self, _: &mut CareerState) {}

    fn job_change(&mut self, _: &mut CareerState) {}

    fn career_started(&mut self, _: &mut CareerState) {}

    fn season_ended(
        &mut self,
        _: &mut CareerState,
        _: ReturnContext<'_>,
        _: &mut Rng,
    ) -> Result<(), BTeamError> {
        Ok(())
    }
}

/// A B team's call-up's kind for a match (`BTeam_CalledKind` 1), the kinds at most.
const MATCH_CALL_UP: u8 = 1;

/// See [`MATCH_CALL_UP`].
const CALL_UP_KINDS: u8 = 3;

/// A player's cards and injuries' injury keeping him out.
const INJURED: u8 = 0x08;

/// A player record's cards and injuries' offset; a team record's line-up's.
const CARDS_AT: usize = 27;

/// See [`CARDS_AT`].
const LINE_UP_AT: usize = 60;

/// Why ours refuses: a roster's unit or the contest's pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refusal {
    /// A roster's unit.
    Roster(RosterError),
    /// The contest's pick.
    Pick(PickError),
    /// A national coach's squad emptied.
    Squad(NationalSquadError),
    /// A training game's line-ups.
    Training(TrainingError),
}

/// The club's record (its number now and then not the career's): each player's position, face
/// bits, form (half a trialist's or a reserve's), price (mostly within the steps, now and then
/// 255), shirt and name.
fn club() -> impl Strategy<Value = [u8; CAREER_RECORD_LEN]> {
    let player = (
        (0..8u8, any::<u8>()),
        prop_oneof![1 => any::<u8>(), 1 => prop::sample::select(TRIAL_FORMS.to_vec())],
        prop_oneof![20 => 0..STEPS, 1 => any::<u8>(), 1 => Just(u8::MAX)],
        prop_oneof![3 => 1..=40u8, 1 => any::<u8>()],
        name(),
        prop_oneof![6 => Just(0u8), 1 => Just(INJURED), 1 => any::<u8>()],
    );
    (
        prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
        prop::collection::vec(player, CAREER_LINE_UP),
        prop_oneof![7 => Just(CLUB), 1 => Just(ANOTHER)],
    )
        .prop_map(|(bytes, players, number)| {
            let mut club: [u8; CAREER_RECORD_LEN] = bytes.try_into().expect("the club's bytes");
            let [country, ordinal] = number.to_be_bytes();
            club[0] = country;
            club[1] = ordinal;
            for (slot, ((position, face), form, price, shirt, name, cards)) in
                players.into_iter().enumerate()
            {
                club[FIRST + slot * PLAYER_LEN + CARDS_AT] = cards;
                let at = FIRST + slot * PLAYER_LEN;
                club[at + FACE_AT] =
                    position << POSITION_SHIFT | face & !(u8::MAX << POSITION_SHIFT);
                club[at + FORM_AT] = form;
                club[at + PRICE_AT] = price;
                club[at + SHIRT_AT] = shirt;
                club[at + NAME_AT..at + NAME_AT + NAME_LEN].fill(0);
                club[at + NAME_AT..at + NAME_AT + name.len()].copy_from_slice(&name);
            }
            club
        })
}

/// An order of the club's records, now and then a byte random.
fn order() -> impl Strategy<Value = Vec<u8>> {
    (
        Just((0..RECORDS).collect::<Vec<_>>()).prop_shuffle(),
        prop::option::weighted(0.1, (0..CAREER_LINE_UP, any::<u8>())),
    )
        .prop_map(|(mut order, random)| {
            if let Some((at, byte)) = random {
                order[at] = byte;
            }
            order
        })
}

/// The primary slot: random bytes, a tournament's or another's type, its stage's teams and its
/// first round's legs mostly small.
fn primary() -> impl Strategy<Value = (i16, Vec<u8>)> {
    (
        prop::collection::vec(any::<u8>(), SLOT_LEN),
        prop_oneof![2 => Just(TOURNAMENT), 1 => Just(0i16), 1 => Just(1i16)],
        prop_oneof![20 => 0..=5i16, 1 => any::<i16>()],
        prop_oneof![20 => 0..=5u16, 1 => any::<u16>()],
    )
        .prop_map(|(mut bytes, kind, stage, legs)| {
            let image: [u8; IMAGE_LEN] = bytes[..IMAGE_LEN].try_into().expect("an image");
            let mut competition = RunningCompetition::from_image(&image);
            competition.set_competition_type(kind);
            competition.set_num_teams_in_stage(stage);
            competition.set_cup_round_legs(0, legs);
            bytes[..IMAGE_LEN].copy_from_slice(competition.image());
            (kind, bytes)
        })
}

/// An offer for one of the club's players or another's.
fn offer() -> impl Strategy<Value = [u8; TRANSFER_OFFER_LEN]> {
    (
        prop::collection::vec(any::<u8>(), TRANSFER_OFFER_LEN),
        prop_oneof![Just(CLUB), any::<u16>()],
        prop::collection::vec(prop_oneof![0..RECORDS, Just(0xFF)], 4),
    )
        .prop_map(|(bytes, team, players)| {
            let mut offer: [u8; TRANSFER_OFFER_LEN] = bytes.try_into().expect("a record");
            offer[..2].copy_from_slice(&team.to_le_bytes());
            offer[2..6].copy_from_slice(&players);
            offer
        })
}

/// The club's scalars: its players, line-up, positions, training match's players and shirts,
/// form modifiers, wages, transfer list, offers' slots, a national team's or a sacked manager.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    (
        (
            prop_oneof![6 => 17..=29u16, 2 => Just(16u16), 2 => 30..=32u16, 1 => 0..16u16],
            order(),
            prop_oneof![1 => Just(None), 1 => order().prop_map(Some)],
            prop_oneof![2 => Just(None), 1 => order().prop_map(Some)],
        ),
        (
            prop::collection::vec(any::<u8>(), CAREER_LINE_UP),
            prop::collection::vec(any::<u8>(), CAREER_LINE_UP),
            prop::collection::vec(-5000..5000i32, CAREER_LINE_UP),
            prop_oneof![20 => 1..=u16::MAX, 1 => Just(0)],
        ),
        (
            prop::collection::vec(
                prop_oneof![3 => 0..u16::from(RECORDS), 1 => any::<u16>()],
                LISTED,
            ),
            0..=u16::try_from(LISTED).expect("five"),
            prop_oneof![Just(u16::MAX), 0..u16::from(RECORDS)],
            prop_oneof![Just(u16::MAX), 0..u16::from(RECORDS)],
            any::<u16>(),
        ),
        (
            prop_oneof![10 => Just(0u16), 1 => Just(1)],
            prop_oneof![10 => Just(0u16), 1 => Just(1)],
            (0..=2u16, 0..4u16, 2..8u16, 0..8u16, 0..8u16),
        ),
        (
            prop::collection::vec(any::<u8>(), SAVED_TACTICS),
            prop::collection::vec(any::<u8>(), LOOKUP),
        ),
    )
        .prop_map(
            |(
                (players, line_up, positions, saved),
                (shirts, modifiers, wages, divisor),
                (listed, count, selected, kept, accum),
                (national, sacked, (offers, swaps, swap_limit, pool, pool_limit)),
                (tactics, lookup),
            )| {
                let saved = saved.unwrap_or_else(|| {
                    let fielded = usize::from(players).min(CAREER_LINE_UP);
                    let mut saved = line_up.clone();
                    saved[fielded..].fill(0xAA);
                    saved
                });
                CareerScalars {
                    sel_team_number: CLUB,
                    career_num_players: players,
                    player_positions: positions.unwrap_or_else(|| line_up.clone()),
                    current_match_players: line_up,
                    training_match_saved_players: saved,
                    training_match_saved_shirt_nums: shirts,
                    player_form_modifiers: modifiers,
                    weekly_wage_by_player_index: wages,
                    wage_scaling_divisor: divisor,
                    players_on_transfer_market_ids: Some(listed),
                    num_players_on_transfer_market: count,
                    sel_team_selected_player_position: selected,
                    training_match_saved_player_pos: kept,
                    removed_player_stat_accum: vec![accum],
                    is_national_selector: national,
                    youre_sacked: sacked,
                    num_offers: offers,
                    offer_swap_slots_used: swaps,
                    offer_swap_slot_limit: swap_limit,
                    transfer_pool_slots_used: pool,
                    transfer_pool_slot_limit: pool_limit,
                    training_match_saved_tactics: tactics,
                    career_unavailable_player_lookup_table: lookup,
                    ..CareerScalars::default()
                }
            },
        )
}

/// A drawn call: its kind, position and place; a squad's readying's mode, bench, team and game.
type DrawnCall = ((u8, u16, usize), (i16, u16, u16, bool));

/// The call: the check after a match, a trialist joining (of a position drawn or given), a
/// player removed (mostly one the line-up fields: its place's, by a draw of the places), a
/// trialist joining for a match, the squad made ready for one (its availability's mode, its
/// bench, the team counted, a training game or not), a new player's place.
fn call() -> impl Strategy<Value = DrawnCall> {
    (
        (
            prop_oneof![
                1 => Just(0u8), 1 => Just(1), 3 => Just(2), 2 => Just(3), 3 => Just(4),
                1 => Just(5), 4 => Just(6), 1 => Just(7), 2 => Just(8), 2 => Just(9),
                3 => Just(10), 1 => Just(11), 1 => Just(12), 1 => Just(13), 1 => Just(14),
                2 => Just(15), 3 => Just(16), 3 => Just(17),
            ],
            0..8u16,
            prop_oneof![4 => 0..CAREER_LINE_UP, 1 => 32..64usize],
        ),
        (
            prop_oneof![2 => Just(0i16), 2 => Just(1), 2 => Just(-1), 1 => any::<i16>()],
            prop_oneof![6 => 0..=8u16, 2 => 11..=13u16, 1 => 9..=30u16, 1 => any::<u16>()],
            prop_oneof![6 => Just(0u16), 1 => Just(1), 1 => 2..8u16],
            prop::bool::weighted(0.3),
        ),
    )
}

/// The B team's call's kind, the training game's.
const B_TEAM_CALL: u8 = 16;

/// See [`B_TEAM_CALL`].
const TRAINING_CALL: u8 = 17;

/// A training game's friendly as ours' player was asked it: its game, its line-up's call, the
/// menus' current team, the sides' names.
#[derive(Default)]
struct Watched(Option<(FixtureGame, LineUpAsked, u16, SideNames)>);

impl TrainingPlayer for Watched {
    fn play(
        &mut self,
        (game, line_up): (&FixtureGame, &LineUpAsked),
        names: &SideNames,
        state: &mut CareerState,
    ) {
        self.0 = Some((*game, *line_up, state.scalars.current_team_number, *names));
        // The club's line-up changed as a player's menu would, as the oracle's stand-in does.
        state.scalars.current_match_players.swap(0, 1);
    }
}

/// A B team's club's squads drawn: reserves enough for eleven places now and then (from 24).
const B_TEAM_SQUADS: std::ops::RangeInclusive<u16> = 20..=32;

/// A B team's club's name's longest drawn (16 letters, then its end).
const B_TEAM_NAME: usize = 16;

/// The club's record's name's byte.
const CLUB_NAME_AT: usize = 5;

/// No team files: a B team reads none (the club's and the menus' current team only).
struct NoFiles;

impl TeamFiles for NoFiles {
    fn records(&self, _number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
        None
    }

    fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
}

/// A substitute's place in the line-up (the twelfth): a training game's change is not his.
const SUBSTITUTE: usize = 11;

/// The call of `kind` on `state`'s line-up.
fn roster_call(
    ((kind, position, place), (mode, bench, team, training)): DrawnCall,
    state: &CareerState,
) -> RosterCall {
    let players = usize::from(state.scalars.career_num_players).clamp(1, CAREER_LINE_UP);
    let slot = if place < CAREER_LINE_UP {
        u16::from(state.scalars.current_match_players[place % players])
    } else {
        u16::try_from(place - CAREER_LINE_UP).expect("a record")
    };
    match kind {
        0 => RosterCall::AddTrialPlayer,
        1 => RosterCall::AddTrialPlayerAt(position),
        2 => RosterCall::Remove(slot),
        3 => RosterCall::PickContestPlayer,
        5 => RosterCall::AddMatchTrialist(position),
        6 => {
            let teams = 2 + state.scalars.num_selected_teams_inner;
            RosterCall::Adjust {
                mode,
                bench,
                team: team % teams,
                training,
            }
        }
        7 => RosterCall::NewPlayerPlace,
        8 => RosterCall::TryAddTrialPlayerAt(position),
        9 => RosterCall::UseMatchTeam,
        10 => RosterCall::SeasonTrialists,
        11 => RosterCall::EmptyNationalSquad,
        12 => RosterCall::SaveLastMatch,
        13 => RosterCall::RestoreLastMatch,
        14 => RosterCall::RestoreTeamSelection,
        15 => RosterCall::TeamChanged,
        16 => RosterCall::BuildTrainingTeam(training),
        17 => RosterCall::PlayTraining,
        _ => RosterCall::LeavingComing,
    }
}

/// Whether ours refuses for a reason upstream reads or writes past, divides by zero, draws for
/// ever or reads its layout for.
fn legitimate(error: RosterError, state: &CareerState) -> bool {
    let scalars = &state.scalars;
    match error {
        RosterError::Players(players) => usize::from(players) >= CAREER_LINE_UP,
        RosterError::Record(record) | RosterError::Trialist(TrialistError::Record(record)) => {
            record >= CAREER_LINE_UP
        }
        RosterError::Insert { place, players } => place > players,
        RosterError::Starters(players) => usize::from(players) < STARTERS,
        RosterError::Wage(WageError::ShownModifier(_)) => state.club_players_in_current(),
        RosterError::Wage(WageError::Price { price, .. }) => price >= STEPS,
        RosterError::Wage(WageError::Divisor) => scalars.wage_scaling_divisor == 0,
        RosterError::Wage(WageError::LineUp { record, .. }) => {
            usize::from(record) >= CAREER_LINE_UP
        }
        RosterError::Wage(WageError::Player(record)) => record >= CAREER_LINE_UP,
        RosterError::Wage(WageError::Players(players)) => usize::from(players) > CAREER_LINE_UP,
        RosterError::Trialist(TrialistError::NoPlayers) => true,
        RosterError::Trialist(TrialistError::NoCountryTeam) => !state
            .teams
            .selected
            .iter()
            .any(|record| record[0] == COUNTRY),
        RosterError::Trialist(TrialistError::NoName) => true,
        RosterError::Market(MarketError::Offers(offers)) => usize::from(offers) > TRANSFER_OFFERS,
        RosterError::TransferList(count) => scalars
            .players_on_transfer_market_ids
            .as_ref()
            .is_none_or(|list| list.len() < usize::from(count)),
        RosterError::Count(
            SimError::LineUpPastOrder(_)
            | SimError::PlayerPastTeam(_)
            | SimError::RecordPastTeam(_),
        ) => true,
        RosterError::Halt(_)
        | RosterError::Entries(_)
        | RosterError::Wage(_)
        | RosterError::Trialist(_)
        | RosterError::Market(_)
        | RosterError::State(_)
        | RosterError::Count(_) => false,
    }
}

/// Whether ours refuses the contest's pick for a reason upstream reads past or draws for ever
/// for.
fn legitimate_pick(error: PickError, state: &CareerState) -> bool {
    match error {
        PickError::Players(players) => usize::from(players) > CAREER_LINE_UP,
        PickError::Record(record) => record >= CAREER_LINE_UP,
        PickError::NoPick => true,
        PickError::Market(MarketError::List(count)) => {
            usize::from(count) * CONTEST_ENTRY_LEN + CONTEST_ENTRY_LEN
                > state.scalars.home_market_players.len()
        }
        PickError::Team(_) | PickError::Market(_) | PickError::State(_) => false,
    }
}

/// Random offers' params, as a world's `career_params.json`.
fn params() -> impl Strategy<Value = Vec<u8>> {
    (
        prop_oneof![Just(0u16), Just(1)],
        400..600u16,
        15..=45u16,
        prop_oneof![Just(0u16), Just(1)],
    )
        .prop_map(|(mode, pool, listing, trialists)| {
            format!(
                "{{\"transfer_quota_mode\": {mode}, \"foreign_pool_capacity\": {pool}, \
                 \"foreign_listing_capacity\": {listing}, \"trialist_count_mode\": {trialists}}}"
            )
            .into_bytes()
        })
}

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_roster")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_club_s_players_leave_and_come_as_upstream_s(
        (club, scalars, (kind, primary)) in (club(), scalars(), primary()),
        (selected, tmd, current, shown) in (
            prop::collection::vec(team(country()), 1..6),
            prop::collection::vec(team(country()), 0..3),
            prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
            prop_oneof![4 => Just(false), 1 => Just(true)],
        ),
        (call, offers, text, squad_numbers) in (
            call(),
            prop::collection::vec(offer(), TRANSFER_OFFERS),
            params(),
            prop_oneof![3 => Just(false), 1 => Just(true)],
        ),
        (contest, club_selected, kinds, line_ups) in (
            prop::collection::vec((any::<prop::sample::Index>(), 0..16u8), 0..6),
            prop_oneof![2 => Just(false), 1 => Just(true)],
            prop::collection::vec(prop_oneof![8 => Just(0u8), 1 => 1..=CALL_UP_KINDS], CAREER_LINE_UP),
            prop::option::weighted(0.8, 0..16u8),
        ),
        (rand, rand2, edited) in (
            any::<(u8, u8, u8)>(),
            any::<(u8, u8, u8)>(),
            prop::option::weighted(0.3, 0..=32u16),
        ),
        (kept, coach) in (prop::option::of(0..4u8), any::<u16>()),
        (squad, name_len) in (B_TEAM_SQUADS, 0..=B_TEAM_NAME),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let mut scalars = scalars;
        let mut club = club;
        if call.0.0 == B_TEAM_CALL || call.0.0 == TRAINING_CALL {
            // A B team that can be built: a squad of reserves enough, the club's name ended.
            scalars.career_num_players = squad;
            club[CLUB_NAME_AT + name_len] = 0;
        }
        scalars.primary_slot_type = kind;
        scalars.primary_competition_context = primary;
        scalars.num_selected_teams_inner = u16::try_from(selected.len()).expect("few");
        scalars.tmd_team_count = u16::try_from(tmd.len()).expect("few");
        if shown {
            scalars.current_team_number = CLUB;
        }
        // The menus' edited team's players: mostly the club's, now and then others.
        scalars.num_players = edited.unwrap_or(scalars.career_num_players);
        // The club among the selected teams now and then, as its competitions hold it; their
        // line-ups and the menus' copy's mostly their 16 in turn.
        let mut selected = selected;
        let mut current: [u8; CAREER_RECORD_LEN] = current.try_into().expect("the copy's bytes");
        if let Some(turn) = line_ups {
            let line_up: Vec<u8> = (0..16).map(|at| (at + turn) % 16).collect();
            for record in selected.iter_mut().map(|record| &mut record[..]).chain([&mut current[..]]) {
                record[LINE_UP_AT..LINE_UP_AT + 16].copy_from_slice(&line_up);
            }
        }
        if club_selected {
            selected[0][..2].copy_from_slice(&CLUB.to_be_bytes());
        }
        // The career contest: players of the selected teams.
        let mut entries = vec![0; CONTEST_ENTRY_LEN * 25];
        for (at, &(team, player)) in contest.iter().enumerate() {
            let [country, ordinal] = [selected[team.index(selected.len())][0], selected[team.index(selected.len())][1]];
            entries[at * CONTEST_ENTRY_LEN..at * CONTEST_ENTRY_LEN + 3].copy_from_slice(&[country, ordinal, player]);
        }
        scalars.home_market_players = entries;
        scalars.num_home_market_players = u16::try_from(contest.len()).expect("few");
        let current = Box::new(current);
        let markets = Markets { transfer_offers: offers.try_into().expect("five offers"), ..Markets::default() };
        let drawn = CareerState {
            scalars,
            club: Box::new(club),
            season: SeasonTotals::default(),
            markets,
            teams: Teams { selected: selected.into(), tmd: tmd.into(), current, file: None, ..Teams::default() },
            contests: Contests::default(), seasons: Vec::new().into(),
            world: Default::default(),
        };
        let mut drawn = drawn;
        drawn.scalars.coach_or_player = coach;
        if let Some(changed) = kept {
            // The last match's line-up the club's now (a line-up unchanged comes), but its tactics
            // (1), its selected player's place (2) or a substitute's place (3, no change).
            let club = drawn.club_team().map_err(|error| TestCaseError::fail(error.to_string()))?;
            let scalars = &mut drawn.scalars;
            scalars.last_match_players.clone_from(&scalars.current_match_players);
            scalars.current_tactics = club.tactics();
            scalars.last_match_saved_player_pos = scalars.sel_team_selected_player_position;
            match changed {
                1 => scalars.current_tactics = scalars.current_tactics.wrapping_add(1),
                2 => {
                    scalars.last_match_saved_player_pos =
                        scalars.last_match_saved_player_pos.wrapping_add(1);
                }
                3 => scalars.last_match_players[SUBSTITUTE] =
                    scalars.last_match_players[SUBSTITUTE].wrapping_add(1),
                _ => {}
            }
        }
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let (seed, xor_index, xor_key) = rand;
        oracle.set_rand_state(RandState { seed, xor_index, xor_key });
        let (seed, xor_index, xor_key) = rand2;
        oracle.set_rand2_state(RandState { seed, xor_index, xor_key });
        let facts: Vec<OracleFacts> = kinds.iter().map(|&call_up| OracleFacts { own_extra: false, call_up }).collect();
        oracle.set_wage_facts(facts.try_into().expect("32 facts"));
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut numbering = WORLD.team_numbering().clone();
        numbering.squad_numbers = squad_numbers;
        let call = roster_call(call, &state);
        let mut built = None;
        let mut watched = Watched::default();
        let mut rng = Rng::default();
        let (seed, xor_index, xor_key) = rand;
        rng.primary = Generator { seed, xor_index, xor_key };
        let (seed, xor_index, xor_key) = rand2;
        rng.secondary = Generator { seed, xor_index, xor_key };
        let mut ours = state.clone();
        let mut told = Told(Vec::new(), kinds);
        let mut roster = Roster { params: &params, numbering: &numbering, world: &mut told };
        let mut answer = None;
        let outcome: Result<Vec<(u16, Vec<u8>)>, Refusal> = match call {
            RosterCall::LeavingComing => leaving_coming(&mut ours, &mut roster, &mut rng)
                .map(|news| news.into_iter().map(|news| (news.message.code(), news.name)).collect())
                .map_err(Refusal::Roster),
            RosterCall::AddTrialPlayer => add_trial_player(&mut ours, &mut roster, &mut rng)
                .map(|_| Vec::new())
                .map_err(Refusal::Roster),
            RosterCall::AddTrialPlayerAt(position) => {
                let position = u8::try_from(position).expect("a position");
                add_trial_player_at(&mut ours, &mut roster, position, &mut rng)
                    .map(|_| Vec::new())
                    .map_err(Refusal::Roster)
            }
            RosterCall::Remove(slot) => remove_player(&mut ours, &mut roster, usize::from(slot), &mut rng)
                .map(|()| Vec::new())
                .map_err(Refusal::Roster),
            RosterCall::PickContestPlayer => {
                pick_contest_player(&mut ours, (&params, &numbering), roster.world, &mut rng)
                    .map(|()| Vec::new())
                    .map_err(Refusal::Pick)
            }
            RosterCall::AddMatchTrialist(position) => {
                let position = u8::try_from(position).expect("a position");
                add_match_trialist(&mut ours, &mut roster, position, &mut rng)
                    .map(|_| Vec::new())
                    .map_err(Refusal::Roster)
            }
            RosterCall::Adjust { mode, bench, team, training } => {
                let team = match team {
                    0 => HeldTeam::Club,
                    1 => HeldTeam::Current,
                    selected => HeldTeam::Selected(usize::from(selected - 2)),
                };
                let rules = StatusRules { mode: mode.into(), training, no_injuries_cards: false };
                adjust_for_trialists(&mut ours, &mut roster, (team, rules, bench), &mut rng)
                    .map(|()| Vec::new())
                    .map_err(Refusal::Roster)
            }
            RosterCall::NewPlayerPlace => new_player_place(&ours)
                .map(|place| {
                    answer = Some(place);
                    Vec::new()
                })
                .map_err(Refusal::Roster),
            RosterCall::TryAddTrialPlayerAt(position) => {
                let position = u8::try_from(position).expect("a position");
                try_add_trial_player_at(&mut ours, &mut roster, position, &mut rng)
                    .map(|_| Vec::new())
                    .map_err(Refusal::Roster)
            }
            RosterCall::UseMatchTeam => use_match_team(&mut ours)
                .map(|()| Vec::new())
                .map_err(Refusal::Roster),
            RosterCall::SaveLastMatch => save_last_match(&mut ours)
                .map(|()| Vec::new())
                .map_err(Refusal::Training),
            RosterCall::RestoreLastMatch => restore_last_match(&mut ours)
                .map(|()| Vec::new())
                .map_err(Refusal::Training),
            RosterCall::RestoreTeamSelection => restore_team_selection(&mut ours)
                .map(|()| Vec::new())
                .map_err(Refusal::Training),
            RosterCall::BuildTrainingTeam(training) => {
                let tactics: Vec<TeamTactics> = oracle
                    .compiled_tactics()
                    .iter()
                    .map(|record| TeamTactics::read(&mut ByteReader::new(record)).expect("a tactics record"))
                    .collect();
                let reader = TeamReader { files: &NoFiles, numbering: &numbering, game: Game::Career, auto_advance: false };
                let rules = StatusRules { mode: StatusMode::Injuries, training, no_injuries_cards: false };
                build_b_team(&mut ours, (&reader, &tactics), &rules)
                    .map(|names| {
                        built = Some(names);
                        Vec::new()
                    })
                    .map_err(Refusal::Training)
            }
            RosterCall::PlayTraining => {
                let tactics: Vec<TeamTactics> = oracle
                    .compiled_tactics()
                    .iter()
                    .map(|record| TeamTactics::read(&mut ByteReader::new(record)).expect("a tactics record"))
                    .collect();
                let reader = TeamReader { files: &NoFiles, numbering: &numbering, game: Game::Career, auto_advance: false };
                let rules = StatusRules { mode: StatusMode::Injuries, training: false, no_injuries_cards: false };
                play_training_game(&mut ours, (&mut roster, &reader, &tactics), (&rules, &mut watched), &mut rng)
                    .map(|_| Vec::new())
                    .map_err(Refusal::Training)
            }
            RosterCall::TeamChanged => team_changed(&ours)
                .map(|changed| {
                    answer = Some(u16::from(changed));
                    Vec::new()
                })
                .map_err(Refusal::Training),
            RosterCall::SeasonTrialists => add_season_trialists(&mut ours, &mut roster, &mut rng)
                .map(|()| Vec::new())
                .map_err(Refusal::Roster),
            RosterCall::EmptyNationalSquad => empty_squad(&mut ours)
                .map(|()| Vec::new())
                .map_err(Refusal::Squad),
        };
        let shown = match outcome {
            Ok(shown) => shown,
            Err(Refusal::Roster(RosterError::Halt(code))) => {
                prop_assert_eq!(oracle.career_roster(call, squad_numbers).map(|_| ()), Err(code), "the halt");
                return Ok(());
            }
            Err(Refusal::Roster(error)) => {
                prop_assert!(legitimate(error, &state), "refused: {}", error);
                prop_assert_eq!(&ours, &state, "left");
                return Ok(());
            }
            Err(Refusal::Pick(error)) => {
                prop_assert!(legitimate_pick(error, &state), "refused: {}", error);
                prop_assert_eq!(&ours, &state, "left");
                return Ok(());
            }
            Err(Refusal::Squad(error)) => {
                prop_assert!(false, "refused: {}", error);
                return Ok(());
            }
            Err(Refusal::Training(TrainingError::Halt(code))) => {
                prop_assert_eq!(oracle.career_roster(call, squad_numbers).map(|_| ()), Err(code), "the halt");
                return Ok(());
            }
            Err(Refusal::Training(
                error @ (TrainingError::Player(_) | TrainingError::Tactics(_) | TrainingError::Name),
            )) => {
                // Upstream reads or writes past its tables or a name's buffer: a B team built
                // alone leaves the state, a training game's steps before it stay.
                if call != RosterCall::PlayTraining {
                    prop_assert_eq!(&ours, &state, "left: {}", error);
                }
                return Ok(());
            }
            Err(Refusal::Training(TrainingError::Roster(error))) => {
                prop_assert!(legitimate(error, &state), "refused: {}", error);
                return Ok(());
            }
            Err(Refusal::Training(
                error @ (TrainingError::State(_) | TrainingError::Entries(_) | TrainingError::Game(_)),
            )) => {
                prop_assert!(false, "refused: {}", error);
                return Ok(());
            }
        };
        let theirs = oracle.career_roster(call, squad_numbers);
        prop_assert_eq!(theirs, Ok(RosterOutcome { shown, leaving: told.0, answer }));
        if let Some((game, line_up, current_team, names)) = watched.0 {
            let theirs = oracle
                .training_friendly()
                .ok_or_else(|| TestCaseError::fail("upstream played no friendly"))?;
            let (by_season, season, pitch_type) = theirs.pitch;
            prop_assert_eq!(theirs.sides, (true, true), "the club against its B team");
            prop_assert_eq!(
                Ok(game),
                friendly_game((by_season, season, pitch_type.cast_signed()), theirs.substitutes),
                "the friendly's game"
            );
            prop_assert_eq!(line_up, friendly_line_up(theirs.substitutes.1), "its line-up's call");
            prop_assert_eq!(theirs.training, 1, "a training game");
            prop_assert_eq!(theirs.current_team, current_team, "the menus' current team");
            let ended = |name: &[u8]| -> Vec<u8> {
                name.iter().copied().take_while(|&byte| byte != 0).collect()
            };
            for (theirs, ours) in theirs.names.iter().zip(&names) {
                prop_assert_eq!(ended(theirs), ended(ours), "a side's name");
            }
        }
        if let Some(names) = built {
            // Each name to its end (upstream's buffers keep earlier bytes past it).
            let ended = |name: &[u8]| -> Vec<u8> {
                name.iter().copied().take_while(|&byte| byte != 0).collect()
            };
            let theirs = oracle.training_names();
            for (theirs, ours) in theirs.iter().zip(&names) {
                prop_assert_eq!(ended(theirs), ended(ours), "a side's name");
            }
        }

        let Generator { seed, xor_index, xor_key } = rng.primary;
        prop_assert_eq!(oracle.rand_state(), RandState { seed, xor_index, xor_key }, "the first generator");
        let Generator { seed, xor_index, xor_key } = rng.secondary;
        ours.scalars.seed_2 = seed;
        ours.scalars.rand_xor_index_2 = xor_index;
        ours.scalars.rand_xor_key_2 = xor_key;
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
