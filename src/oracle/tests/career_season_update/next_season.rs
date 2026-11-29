//! `openswos_core::career::continue_career::next_season` against upstream's src/career_init.c
//! `ContinueCareerNextSeason`: over the season update's world, England's clubs coached, their
//! top division under way their own league; the chairman's opinion of the season, an offer of a
//! second division's club accepted (the manager sacked now and then): the chairman's messages,
//! the update's finishes told, the seed groups' orders, the career and both generators after
//! alike; each halt alike.

use openswos_core::career::continue_career::{NextSeasonError, NextSeasonWorld, next_season};
use openswos_core::career::finances::NoWorldMoney;
use openswos_core::career::init_career::NoCareerComponents;
use openswos_core::career::national::NationalTeam;
use openswos_core::career::new_season::{NewSeasonWorld, NoNewSeasonComponents};
use openswos_core::career::params::CareerParams;
use openswos_core::career::roster::NoWorldSquad;
use openswos_core::career::season_start::StartPlay;
use openswos_core::career::slots::CareerSlot;
use openswos_core::career::state::{
    MARKET_PLAYER_LEN, ORIGINAL_FOREIGN_POOL, POOL_RECORD_LEN, POOL_RECORDS,
};
use openswos_core::career::trophies::{Class, Played};
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::sim::{MatchTeam, PLAYER_LEN};
use openswos_oracle::rng::RandState;
use openswos_rng::Generator;
use openswos_save_json_resource::SaveString;

use super::*;

/// The cases: the chairman's opinion (last season's animations due), an offer accepted, an
/// offer accepted by a sacked manager, the chairman's opinion in a finals' season.
const NEXT_CASES: usize = 4;

/// The cases of an offer accepted; of the manager sacked.
const OFFER_CASES: [usize; 2] = [1, 2];

/// See [`OFFER_CASES`].
const SACKED_CASE: usize = 2;

/// The clubs of England's top division the cases' clubs are among, the second division's the
/// offers' are.
const CLUBS: u8 = 20;

/// The offer's funds' steps (pounds).
const FUNDS: i32 = 1_234_567;

/// A new club (`_stayingInOldClub` the season's start takes to 0), one staying.
const NEW_CLUB: u16 = u16::MAX;

/// See [`NEW_CLUB`].
const STAYING: u16 = 1;

/// The club's records, its line-up's places.
const LINE_UP: usize = 32;

/// The arrays' bytes upstream holds: the unavailable players' list, their lookup, the
/// competitions' last matches, the calendar.
const UNAVAILABLE_LIST: usize = 16;

/// See [`UNAVAILABLE_LIST`].
const UNAVAILABLE_LOOKUP: usize = 80;

/// See [`UNAVAILABLE_LIST`].
const LAST_MATCHES: usize = 256;

/// See [`UNAVAILABLE_LIST`].
const KEY_CACHE: usize = 8192;

/// The training match's saved tactics' bytes.
const SAVED_TACTICS: usize = 2;

/// Another country's file, the transfer pool's players'.
const ABROAD: u8 = 9;

/// A pool record's player's price's offset (his record at 20, its price at 32); the steps.
const POOL_PRICE_AT: usize = 52;

/// See [`POOL_PRICE_AT`].
const STEPS: u8 = 50;

/// The transfer pool of case `index`: records of a seeded draw, of another country, their
/// prices within the steps.
fn pool_of(index: usize) -> Vec<[u8; POOL_RECORD_LEN]> {
    let mut seed = u64::try_from(index).expect("small") + 1;
    (0..POOL_RECORDS)
        .map(|_| {
            let mut record = [0; POOL_RECORD_LEN];
            for byte in &mut record {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                *byte = (seed >> 56).to_le_bytes()[0];
            }
            record[0] = ABROAD;
            record[POOL_PRICE_AT] %= STEPS;
            record
        })
        .collect()
}

/// The second division's clubs past the offers' whose players the career changed (each of
/// them, in the career pool), from the first's place.
const POOLED_CLUBS: std::ops::Range<u8> = 5..8;

/// A team's players.
const TEAM_PLAYERS: u8 = 16;

/// A team record's players' offset.
const PLAYERS_AT: usize = 76;

/// A career pool record's player's offset (after his team's number, his place, the phase).
const ENTRY_PLAYER_AT: usize = 4;

/// The career pool of case `index`: every player of England's second division's pooled clubs
/// the career club's of his place, of no skill (a career's game puts them on their clubs, a
/// season game's not), changed in the view's phase of the case's.
fn career_pool_of(club: &[u8; RECORD_LEN], index: usize) -> Vec<[u8; MARKET_PLAYER_LEN]> {
    let mut team = MatchTeam::selected(club);
    for place in 0..usize::from(TEAM_PLAYERS) {
        team.set_skills(place, [0, 0, 0, 0]);
    }
    let phase = u8::try_from(index).expect("small");
    let mut pool = vec![[0; MARKET_PLAYER_LEN]; ORIGINAL_FOREIGN_POOL];
    let entries = POOLED_CLUBS.flat_map(|club| (0..TEAM_PLAYERS).map(move |place| (club, place)));
    for (entry, (pooled, place)) in pool.iter_mut().zip(entries) {
        let ordinal = ORDINAL_OFFSET + CLUBS + pooled;
        entry[..ENTRY_PLAYER_AT].copy_from_slice(&[ENGLAND, ordinal, place, phase]);
        let at = PLAYERS_AT + usize::from(place) * PLAYER_LEN;
        entry[ENTRY_PLAYER_AT..].copy_from_slice(&team.image()[at..at + PLAYER_LEN]);
    }
    pool
}

/// The club of case `index`: one of England's top division's.
fn next_club_of(index: usize) -> u16 {
    let ordinal = u8::try_from(index * 7).expect("small") % CLUBS + ORDINAL_OFFSET;
    u16::from_be_bytes([ENGLAND, ordinal])
}

/// The club case `index`'s offer is of: one of England's second division's.
fn offer_of(index: usize) -> u16 {
    let ordinal = ORDINAL_OFFSET + CLUBS + u8::try_from(index).expect("small");
    u16::from_be_bytes([ENGLAND, ordinal])
}

/// The career of case `index` prepared on ours for its next season: the season's update's
/// (its league its own), the new season's lists of upstream's lengths, the other slots none; an
/// offer accepted (by a sacked manager), else the chairman's opinion, the manager staying; the
/// transfer pool loaded, the career pool some second division clubs' players.
fn prepare_next(ours: &mut Ours<'_, '_>, index: usize) {
    for slot in [
        CareerSlot::Secondary,
        CareerSlot::Tertiary,
        CareerSlot::EuroCups,
        CareerSlot::Diy,
    ] {
        slot.store(&mut ours.state, &SlotBuffer::from_image(&[0; SLOT_LEN]));
    }
    prepare_update(ours, index, true);
    ours.state.markets.transfer_pool = pool_of(index);
    let club: [u8; RECORD_LEN] = ours.state.club[..RECORD_LEN].try_into().expect("a record");
    ours.state.markets.foreign_pool = career_pool_of(&club, index);
    ours.state.scalars.num_foreign_market_players_2 =
        u16::try_from(POOLED_CLUBS.len() * usize::from(TEAM_PLAYERS)).expect("few");
    let scalars = &mut ours.state.scalars;
    scalars.career_unavailable_player_list = vec![0; UNAVAILABLE_LIST];
    scalars.career_unavailable_player_lookup_table = vec![0; UNAVAILABLE_LOOKUP];
    scalars.career_last_match_index_by_competition_slot = vec![0; LAST_MATCHES];
    scalars.removed_player_stat_accum = vec![0];
    scalars.team_selection_key_cache = vec![0; KEY_CACHE];
    scalars.player_positions = (0..32).collect();
    scalars.training_match_saved_players = (0..32).collect();
    scalars.training_match_saved_shirt_nums = (1..=32).collect();
    scalars.training_match_saved_tactics = vec![0; SAVED_TACTICS];
    scalars.weekly_wage_by_player_index = vec![0; LINE_UP];
    scalars.player_form_modifiers = vec![0; LINE_UP];
    scalars.wage_scaling_divisor = 1;
    scalars.manager_name_buffer = SaveString(b"ALEX".to_vec());
    scalars.manager_surname_buffer = SaveString(b"BROWN".to_vec());
    if OFFER_CASES.contains(&index) {
        scalars.team_no_offer_accepted = offer_of(index);
        scalars.team_funds_accepted = FUNDS * i32::try_from(index).expect("small");
        scalars.youre_sacked = u16::from(index == SACKED_CASE);
        scalars.staying_in_old_club = NEW_CLUB;
    } else {
        scalars.staying_in_old_club = STAYING;
    }
}

/// Upstream's first generator as ours starts (the harness sets the second).
fn reset_primary(oracle: &mut Oracle) {
    let Generator {
        seed,
        xor_index,
        xor_key,
    } = Generator::default();
    oracle.set_rand_state(RandState {
        seed,
        xor_index,
        xor_key,
    });
}

/// Case `index`'s next season on both sides, each side alike after.
fn check_next(oracle: &mut Oracle, index: usize, national: &[NationalTeam]) -> Ended {
    let world = &*WORLD;
    let mut files = files();
    let contests = contests(&mut files);
    let setting = Setting {
        contests,
        files,
        index,
        club: next_club_of(index),
        adjust: no_adjust,
    };
    let seeds = EuropeanSeeds::of_world(world).expect("the seed groups");
    oracle.set_european_seeds(
        &seeds
            .cups
            .clone()
            .map(|groups| groups.into_iter().map(|group| group.countries).collect()),
    );
    let mut ours_seeds = seeds;
    let mut components = Recorded::default();
    let is_national = |file: u8| NATIONAL.contains(&file);
    let update = SeasonUpdate {
        world,
        national: is_national,
        pitch: Pitch::Seasonal,
        in_play: InPlay {
            country: Own {
                league: true,
                ..Own::default()
            },
            ..InPlay::default()
        },
    };
    let params = CareerParams::default();
    let season = NewSeasonWorld {
        world,
        params: &params,
        pitch: Pitch::Seasonal,
        national: is_national,
        national_teams: national,
        national_tables: None,
        pool: &[],
        splits: world.splits(),
    };
    // The career's league its only competition in play.
    let played_classes = Played {
        current: Class::Other,
        secondary: None,
        tertiary: None,
        european: None,
        conti_tier: None,
    };
    let next = NextSeasonWorld {
        update: &update,
        season: &season,
        played: &played_classes,
    };
    reset_primary(oracle);
    let prepare = |ours: &mut Ours<'_, '_>| prepare_next(ours, index);
    let (outcome, played) = play_prepared(oracle, &setting, prepare, |ours| {
        let shown = &mut ours.shown;
        let mut show = |_: &mut RunningCompetition, menu| shown.push(menu);
        let none = |_: &RunningCompetition| false;
        let mut play = StartPlay {
            play: &mut *ours.play,
            cups: &[],
            friendly: &none,
        };
        next_season(
            &mut ours.state,
            (&mut ours.competition, &mut ours.tournament),
            (
                &next,
                UpdateRecords {
                    seeds: &mut ours_seeds,
                    entrants: &mut ours.entrants,
                },
            ),
            (
                &mut play,
                &mut *ours.simulation,
                &mut NoWorldSquad,
                &mut NoWorldMoney,
            ),
            (
                &mut components,
                &mut NoNewSeasonComponents,
                &mut NoCareerComponents,
            ),
            (ours.running, &mut show),
            &mut ours.rng,
        )
    });
    let id = format!("case {index}");
    let flags = session_flags(season_harness::running(index));
    let own = SeasonOwn {
        country: OwnRecords {
            league: true,
            ..OwnRecords::default()
        },
        ..SeasonOwn::default()
    };
    let mut theirs = || oracle.continue_next_season((flags, SEASONAL), (ENGLAND, own), &[]);
    let next = match outcome {
        Ok(next) => next,
        Err(NextSeasonError::Update(
            SeasonEndError::Halt(code)
            | SeasonEndError::Entrants(EntrantsError::Halt(code))
            | SeasonEndError::Scratch(ScratchError::Halt(code)),
        )) => {
            assert_eq!(theirs().err(), Some(code), "{id}: upstream's halt");
            return Ended::Halted(code);
        }
        Err(error) => panic!("{id}: refused: {error}"),
    };
    let ((advanced, _, finished), shown) =
        theirs().unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    let said: Vec<(u16, Vec<u8>)> = next
        .said
        .into_iter()
        .chain([next.begun.message])
        .map(|message| (message.code(), Vec::new()))
        .collect();
    assert_eq!(said, shown, "{id}: the chairman's messages");
    let ours_finished: Vec<(u8, u8, u8, u16)> = components
        .finished
        .iter()
        .map(|finished| {
            (
                finished.comp_id,
                kind_code(finished.kind),
                finished.division,
                finished.winner,
            )
        })
        .collect();
    let their_finished: Vec<(u8, u8, u8, u16)> = finished
        .iter()
        .map(|&(_, comp_id, kind, division, winner)| (comp_id, kind, division, winner))
        .collect();
    assert_eq!(ours_finished, their_finished, "{id}: the finishes told");
    let theirs_seeds: [Vec<Vec<u8>>; 3] = oracle
        .european_seeds()
        .map(|groups| groups.into_iter().map(|(countries, _)| countries).collect());
    let ours_orders: [Vec<Vec<u8>>; 3] = ours_seeds
        .cups
        .map(|groups| groups.into_iter().map(|group| group.countries).collect());
    assert_eq!(ours_orders, theirs_seeds, "{id}: the seed groups' orders");
    let primary = played.rng.primary;
    compare(oracle, &id, played, advanced);
    assert_eq!(
        oracle.rand_state(),
        RandState {
            seed: primary.seed,
            xor_index: primary.xor_index,
            xor_key: primary.xor_key,
        },
        "{id}: the first generator"
    );
    Ended::Alike
}

#[test]
fn the_next_season_is_upstream_s() {
    let mut oracle = Oracle::lock();
    let (records, (_, counted), _) = oracle.national_jobs();
    let national: Vec<NationalTeam> = records
        .into_iter()
        .take(usize::from(counted))
        .map(|(team, nationality, club_file, skill)| NationalTeam {
            team,
            nationality,
            club_file,
            skill,
        })
        .collect();
    let ended: Vec<Ended> = (0..NEXT_CASES)
        .map(|index| check_next(&mut oracle, index, &national))
        .collect();
    assert_eq!(
        ended,
        [Ended::Alike; NEXT_CASES],
        "every case begins its season"
    );
}
