//! `openswos_core::career::season_record` against upstream's src/statistics.c, and
//! `job_offers::accept` against src/job_offers.c: a random career at a season's end (its four
//! slots random competitions of the club's, `slot_harness`, each won by the club or not; the
//! competitions in play by random ids of upstream's or none; a national team's manager now and
//! then; the club's players' goals often alike, their names ended; the manager's record of each
//! season random, the season shown any of upstream's rows, its lines named or not; a world's
//! components' answers random): the season shown's record filled
//! (`Career_FillCurrentSeasonInfo`, a career's game or a season's), a promotion or a relegation
//! stored (`Career_StorePromotionRelegationInSeasonInfo`) and a job offer accepted
//! (`AcceptJobOffer`, a new one or a shown one) alike, each halt alike. Cases ours refuses
//! (upstream reads past its arrays, a review's verdicts, a league of no teams, a wild
//! competition's index) are left out, as the trophies' test leaves them.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod class_harness;
mod slot_harness;

use career_harness::{load, read};
use class_harness::{class_of, id};
use openswos_career_save_resource::{CareerScalars, SeasonInformation};
use openswos_common::BugFixes;
use openswos_core::career::job_offers::{Queue, accept};
use openswos_core::career::match_stats::Game;
use openswos_core::career::params::CareerParams;
use openswos_core::career::season_record::{
    RecordComponents, SeasonRecordError, fill_current_season, store_promotion,
};
use openswos_core::career::state::{
    CareerState, Contests, JOB_OFFER_LEN, Markets, SeasonTotals, Teams,
};
use openswos_core::career::trophies::{Class, Played, TrophyError};
use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::league_phase::PhaseContests;
use openswos_core::competition::place::{PlaceError, Zones};
use openswos_core::competition::super_cup::TieKind;
use openswos_core::sim::CAREER_RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::career::RecordHooks;
use openswos_save_json_resource::SaveString;
use proptest::prelude::*;
use slot_harness::{
    CLUB_COUNTRY, Drawn, FIRST, Kind, PLAYER, PRICE, RECORD, VALUED, drawn, loaded, record,
};

/// The rows of the manager's record upstream holds (`CAREER_MAX_SEASONS`).
const ROWS: usize = 40;

/// The text a tie of three or more scorers gives (upstream's `_aSeveral`,
/// src/swos_amiga_strings.c).
const SEVERAL: &[u8] = b"SEVERAL";

/// A season's game's type (`GAME_TYPE_SEASON`): upstream's record fills none.
const SEASON_GAME: u16 = 3;

/// A slot's tournament header's winner (`winnerTeam`, a word at 62).
const WINNER_AT: usize = 62;

/// A league's fewest substitutes (`minSubstitutes`, a word at 104): none, its matches ended.
const MIN_SUBSTITUTES_AT: usize = 104;

/// A player's name's offset and bytes (`playerName[23]`, its last the terminator).
const NAME_AT: usize = 3;

/// See [`NAME_AT`].
const NAME_LEN: usize = 23;

/// A player's goals' offset (`goalStats[4]`), and their columns.
const GOALS_AT: usize = 33;

/// See [`GOALS_AT`].
const GOAL_COLUMNS: usize = 4;

/// The club's players' records (`CareerTeamEx`'s 32).
const CLUB_PLAYERS: usize = 32;

/// A world's components' answers, as ours takes them.
struct Hooks(RecordHooks);

impl RecordComponents for Hooks {
    fn super_cup_won(&self, cup: TieKind) -> bool {
        self.0.super_cups[usize::from(cup == TieKind::Uefa)]
    }

    fn title_won(&self) -> bool {
        self.0.title_won
    }

    fn league_phases(&self) -> bool {
        self.0.league_phases
    }

    fn conti_trophy_bit(&self) -> Option<u8> {
        u8::try_from(self.0.trophy_bit).ok()
    }
}

/// A world's components' answers: mostly World 1996-97's (none).
fn hooks() -> impl Strategy<Value = RecordHooks> {
    (
        prop::bool::weighted(0.3),
        any::<[bool; 2]>(),
        any::<(bool, bool)>(),
        prop_oneof![Just(-1i32), 0..20i32],
    )
        .prop_map(|(own, super_cups, (title_won, league_phases), bit)| {
            if own {
                RecordHooks {
                    super_cups,
                    title_won,
                    league_phases,
                    trophy_bit: bit,
                }
            } else {
                RecordHooks {
                    super_cups: [false; 2],
                    title_won: false,
                    league_phases: false,
                    trophy_bit: -1,
                }
            }
        })
}

/// A name: none, or a few letters.
fn name() -> impl Strategy<Value = SaveString> {
    prop_oneof![
        Just(SaveString::default()),
        prop::collection::vec(b'A'..=b'Z', 1..12).prop_map(SaveString),
    ]
}

/// A row of the manager's record.
fn season() -> impl Strategy<Value = SeasonInformation> {
    (
        (
            any::<(u16, u16, u16)>(),
            name(),
            [name(), name(), name(), name()],
        ),
        (name(), name(), any::<[i8; 4]>(), any::<(u16, u16)>()),
        (any::<[u8; 10]>(), any::<u8>(), any::<i8>()),
    )
        .prop_map(
            |(
                (
                    (club_no, trophy_flags, best_scorer_goals),
                    club_name,
                    [league, cup_1, cup_2, cup_3],
                ),
                (best_scorer_name, second_scorer_name, results, (scored, taken)),
                (counts, tournament_status, manager_status),
            )| {
                let [r1, r2, r3, r4] = results;
                let [games, wins, drawn, lost, fw, fd, fl, tw, td, tl] = counts;
                SeasonInformation {
                    club_no,
                    club_name,
                    trophy_flags,
                    league,
                    cup_1,
                    cup_2,
                    cup_3,
                    best_scorer_goals,
                    best_scorer_name,
                    second_scorer_name,
                    comp_1_result: r1,
                    comp_2_result: r2,
                    comp_3_result: r3,
                    comp_4_result: r4,
                    total_goals_scored: scored,
                    total_goals_taken: taken,
                    total_games: games,
                    total_wins: wins,
                    total_drawn: drawn,
                    total_lost: lost,
                    friendly_wins: fw,
                    friendly_draws: fd,
                    friendly_lost: fl,
                    tour_wins: tw,
                    tour_draws: td,
                    tour_lost: tl,
                    tournament_status,
                    manager_status,
                }
            },
        )
}

/// A shuffle of the club's 32 records.
fn order() -> impl Strategy<Value = Vec<u8>> {
    Just((0..32u8).collect::<Vec<u8>>()).prop_shuffle()
}

/// The career at a season's end.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    (
        (
            prop::bool::weighted(0.3),
            any::<u8>(),
            any::<u8>(),
            prop_oneof![10 => 0..10u16, 1 => any::<u16>()],
        ),
        (
            prop::array::uniform8(prop_oneof![Just(0u16), Just(1)]),
            any::<[u16; 10]>(),
            any::<(u16, u16)>(),
            (0..ROWS).prop_map(|row| u16::try_from(row).expect("a row")),
        ),
        (
            prop::array::uniform4(prop_oneof![Just(0u16), Just(1)]),
            0..3u16,
            prop_oneof![10 => 0..=32u16, 1 => 33..40u16],
            prop::bool::weighted(0.2),
        ),
        (order(), order()),
    )
        .prop_map(
            |(
                (national, flags, ordinal, slot_index),
                (won, mods, (scored, taken), showing),
                ([finished, sacked, promoted, relegated], division, players, current),
                (line_up, positions),
            )| {
                let club = u16::from_be_bytes([CLUB_COUNTRY, ordinal]);
                let [
                    world,
                    continental,
                    invitation,
                    win,
                    minor,
                    title,
                    major,
                    cups,
                ] = won;
                let [m0, m1, m2, m3, m4, m5, m6, m7, m8, m9] = mods;
                CareerScalars {
                    is_national_selector: u16::from(national),
                    some_team_flags: flags,
                    world_cup_qualifying_team: 0x1234,
                    world_cup_host_team: 0x1234,
                    euro_championship_qual_team: 0x1234,
                    euro_cup_slot_index: slot_index,
                    won_world_cup: world,
                    won_continental_cup: continental,
                    won_invitation_tournament: invitation,
                    play_win_cup_animation: win,
                    minor_trophy_bonus_active: minor,
                    league_title_bonus_active: title,
                    major_trophy_bonus_active: major,
                    cup_bonus_1_active: cups,
                    cup_bonus_2_active: cups ^ 1,
                    board_confidence_mod_0: m0,
                    board_confidence_mod_1: m1,
                    board_confidence_mod_2: m2,
                    board_confidence_mod_3: m3,
                    board_confidence_mod_4: m4,
                    board_confidence_mod_5: m5,
                    board_confidence_mod_6: m6,
                    board_confidence_mod_7: m7,
                    board_confidence_mod_8: m8,
                    board_confidence_mod_9: m9,
                    board_confidence_value_0: scored,
                    board_confidence_value_1: taken,
                    current_season_showing: showing,
                    season_finished: finished,
                    youre_sacked: sacked,
                    play_promoted_animation: promoted,
                    play_relegated_animation: relegated,
                    current_division_index: division,
                    career_num_players: players,
                    sel_team_number: club,
                    current_team_number: if current { club } else { 0x4321 },
                    current_match_players: line_up,
                    player_positions: positions,
                    ..CareerScalars::default()
                }
            },
        )
}

/// A drawn competition holding the club, as a slot's image, won by the club or not, its matches
/// ended or not.
fn slot_with(drawn: &mut Drawn, at: usize, club: u16, (won, ended): (bool, bool)) -> Vec<u8> {
    let place = at % drawn.numbers.len();
    drawn.numbers[place] = club.to_be_bytes();
    let (slot, _, _, _) = slot_harness::searched(drawn, false);
    let mut image = slot.image().to_vec();
    if won {
        image[WINNER_AT..WINNER_AT + 2].copy_from_slice(&club.to_le_bytes());
    }
    if ended {
        image[MIN_SUBSTITUTES_AT..MIN_SUBSTITUTES_AT + 2].fill(0);
    }
    image
}

/// The club's record of `bytes`: each player's goals few (ties often), his name ended at a
/// random length within its bytes.
fn club_record(bytes: &[u8], names: &[u8]) -> [u8; CAREER_RECORD_LEN] {
    let mut club: [u8; CAREER_RECORD_LEN] = bytes.try_into().expect("the club's bytes");
    for (player, &length) in names.iter().enumerate().take(CLUB_PLAYERS) {
        let base = FIRST + player * PLAYER;
        for column in 0..GOAL_COLUMNS {
            club[base + GOALS_AT + column] %= 3;
        }
        let end = usize::from(length) % NAME_LEN;
        club[base + NAME_AT + end] = 0;
    }
    club
}

/// Whether ours refuses for a reason upstream reads past or divides by zero for.
fn legitimate(error: SeasonRecordError, state: &CareerState, slots: &[Drawn]) -> bool {
    let primary = &slots[0];
    let wild = slots.iter().any(|drawn| drawn.wild);
    match error {
        SeasonRecordError::Trophies(error) => match error {
            TrophyError::Review(_) => false,
            TrophyError::Standing => primary.kind != Kind::League || primary.wild,
            TrophyError::Place(PlaceError::PastImage) | TrophyError::Teams => primary.wild,
            TrophyError::Gate(_) => {
                let total: u16 = (0..VALUED)
                    .map(|slot| u16::from(state.club[FIRST + slot * PLAYER + PRICE]))
                    .sum();
                total / 16 >= 0x80
            }
            TrophyError::Slot(_)
            | TrophyError::State(_)
            | TrophyError::Place(
                PlaceError::Halt(_)
                | PlaceError::NotLoaded(_)
                | PlaceError::Working
                | PlaceError::Zones(_),
            ) => false,
        },
        SeasonRecordError::Player(_) => state.scalars.career_num_players > 32,
        SeasonRecordError::Place(PlaceError::PastImage) | SeasonRecordError::Stage => wild,
        SeasonRecordError::State(_)
        | SeasonRecordError::Slot(_)
        | SeasonRecordError::Name
        | SeasonRecordError::Place(
            PlaceError::Halt(_)
            | PlaceError::NotLoaded(_)
            | PlaceError::Working
            | PlaceError::Zones(_),
        ) => false,
    }
}

/// The halt ours gives, if any.
fn halt_of(error: SeasonRecordError) -> Option<u16> {
    match error {
        SeasonRecordError::Place(PlaceError::Halt(code))
        | SeasonRecordError::Trophies(TrophyError::Place(PlaceError::Halt(code))) => Some(code),
        SeasonRecordError::Place(_)
        | SeasonRecordError::Trophies(_)
        | SeasonRecordError::State(_)
        | SeasonRecordError::Slot(_)
        | SeasonRecordError::Player(_)
        | SeasonRecordError::Name
        | SeasonRecordError::Stage => None,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_season_s_record_is_upstream_s(
        (scalars, club, names) in (scalars(), prop::collection::vec(prop_oneof![10 => 0..50u8, 1 => any::<u8>()], CAREER_RECORD_LEN), prop::collection::vec(any::<u8>(), CLUB_PLAYERS)),
        (slots, places, won) in (prop::collection::vec(drawn(), 4), prop::array::uniform4(0..24usize), prop::array::uniform4(any::<(bool, bool)>())),
        (ids, tier) in (prop::array::uniform4(prop::option::weighted(0.8, id())), prop_oneof![Just(-1i32), 0..4i32]),
        records in prop::collection::vec(record(), 4 * slot_harness::MOST_TEAMS),
        seasons in prop::collection::vec(season(), ROWS),
        (hooks, season_game) in (hooks(), prop::bool::weighted(0.05)),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let club_number = scalars.sel_team_number;
        let mut slots = slots;
        let images: Vec<Vec<u8>> = slots
            .iter_mut()
            .zip(places)
            .zip(won)
            .map(|((drawn, at), won)| slot_with(drawn, at, club_number, won))
            .collect();
        let mut scalars = scalars;
        scalars.primary_competition_context = images[0].clone();
        scalars.competition_context = images[1].clone();
        scalars.tertiary_competition_context = images[2].clone();
        scalars.euro_cups_competition_context = images[3].clone();
        let club = club_record(&club, &names);
        let current = if scalars.current_team_number == club_number { club } else { [0; CAREER_RECORD_LEN] };
        let teams = Teams { current: Box::new(current), ..Teams::default() };
        let drawn_state = CareerState { scalars, club: Box::new(club), season: SeasonTotals::default(), markets: Markets::default(), teams, contests: Contests::default(), seasons: seasons.into(), world: Default::default() };
        load(&mut oracle, &fields, &drawn_state).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut numbers: Vec<[u8; 2]> = slots.iter().flat_map(|drawn| drawn.numbers.iter().copied()).filter(|number| number[0] != CLUB_COUNTRY).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let teams: Vec<([u8; 2], [u8; RECORD])> = numbers.into_iter().zip(records).collect();
        let club_record = state.club.clone();
        let prices = |number: u16| {
            if number.to_be_bytes()[0] == CLUB_COUNTRY {
                Some(std::array::from_fn(|slot| club_record[FIRST + slot * PLAYER + PRICE]))
            } else {
                Some(loaded(&teams, number))
            }
        };
        let played = Played {
            current: ids[0].map_or(Class::Other, class_of),
            secondary: ids[1].map(class_of),
            tertiary: ids[2].map(class_of),
            european: ids[3].map(class_of),
            conti_tier: u16::try_from(tier).ok(),
            fixes: BugFixes::UPSTREAM_RIGS,
        };
        let game = if season_game { Game::Season } else { Game::Career };
        let mut ours = state.clone();
        let mut split = SplitState::default();
        let outcome = fill_current_season(
            &mut ours,
            (game, &CareerParams::default(), &played),
            (&Hooks(hooks), SEVERAL),
            Zones { splits: &[], state: &mut split, phases: &PhaseContests::none() },
            &prices,
        );
        let halt = match outcome {
            Ok(()) => None,
            Err(error) => match halt_of(error) {
                Some(code) => Some(code),
                None => {
                    prop_assert!(legitimate(error, &state, &slots), "refused: {}", error);
                    return Ok(());
                }
            },
        };
        let theirs = oracle.fill_season_record((season_game.then_some(SEASON_GAME), ids, tier), hooks, &teams);
        prop_assert_eq!(theirs.err(), halt, "the halt");
        if halt.is_none() {
            prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// A promotion or a relegation stored, a job offer accepted.
    #[test]
    fn the_season_s_movement_and_an_accepted_job_are_upstream_s(
        scalars in scalars(),
        seasons in prop::collection::vec(season(), ROWS),
        (offers, new, ordinal, counts) in (prop::collection::vec(any::<[u8; JOB_OFFER_LEN]>(), 10), any::<bool>(), 0..5usize, any::<[u8; 2]>()),
        accepting in any::<bool>(),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let mut scalars = scalars;
        // The queues' counts: their records' at most.
        let [new_count, shown_count] = counts.map(|count| u16::from(count % 6));
        scalars.num_new_job_offers = new_count;
        scalars.num_job_offers = shown_count;
        let mut markets = Markets::default();
        let (new_offers, shown) = offers.split_at(5);
        markets.new_job_offers[..5].copy_from_slice(new_offers);
        markets.job_offers[..5].copy_from_slice(shown);
        let drawn_state = CareerState { scalars, club: Box::new([0; CAREER_RECORD_LEN]), season: SeasonTotals::default(), markets, teams: Teams::default(), contests: Contests::default(), seasons: seasons.into(), world: Default::default() };
        load(&mut oracle, &fields, &drawn_state).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut ours = state.clone();
        let place = u16::try_from(ordinal).expect("a place");
        if accepting {
            let queue = if new { Queue::New } else { Queue::Shown };
            accept(&mut ours, (queue, ordinal)).map_err(|error| TestCaseError::fail(error.to_string()))?;
            prop_assert_eq!(oracle.accept_job_offer((new.then_some(place), place)), Ok(()));
        } else {
            store_promotion(&mut ours).map_err(|error| TestCaseError::fail(error.to_string()))?;
            prop_assert_eq!(oracle.store_promotion_record(), Ok(()));
        }
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
