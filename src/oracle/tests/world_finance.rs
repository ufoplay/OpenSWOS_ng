//! `openswos_core::career::world_money` against upstream's src/world_finance.c: World 2026-27
//! (its completed package's money, numbering and league groups on our side; upstream's
//! constants and World 2026-27's tables on its), its associations' seeds or random ones or none,
//! league phases or not, random coefficients; a career or a season's game; the world mod's
//! settings on or off; random career money (the balance near its most or any, the wages and
//! charges, the sponsorship, the bonuses, the club's file and division, the season, a club
//! staying or new) and a random state of the money (the prizes paid, fair play, the period's TV
//! share, the season end's wage bill: now and then at fair play's limit or by one off it, the
//! season start judging it first) or a new career's; a run of operations (every function of
//! the file: the week's TV share, the period, a load, the statement's row; the league phase's
//! results with the club at its row or not, its end, the knockout stages, the cup won, the
//! season start's terms; fair play's gates, the season start's two halves and the chairman's
//! memo, the purchases, the ratio), each one's answer, the money's state and the career's
//! scalars after it alike. Without the completed package (`just world_complete_2627`) the
//! check is skipped; without upstream's checkout the oracle is not built and these tests are
//! not either.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use std::sync::LazyLock;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_common::{TeamFileNumber, TeamId, TeamOrdinal};
use openswos_core::World;
use openswos_core::career::finances::{MOST_BALANCE, WorldMoney};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::career::world_money::{
    FairPlay, MoneyState, PrizeState, Prizes, Switch, WorldFinance,
};
use openswos_core::competition::league_phase::CareerResult;
use openswos_core::competition::table::Line;
use openswos_core::competition::uefa_coef::{
    ClubCoef, CoefWorld, Coefficients, SeedAssociation, SeedClub, UefaSeeds,
};
use openswos_core::sim::CAREER_RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::uefa_coef::{CoefSetup, CoefState, PHASE_CLUBS, SEASONS, SeedsSetup};
use openswos_oracle::world_finance::{
    FairPlayRaw, FinanceAnswer, FinanceOp, FinanceSetup, FinanceState, PrizeRaw,
};
use openswos_test_utils::world_2026_27_completed_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use proptest::collection::vec;
use proptest::prelude::*;

/// The countries the clubs are of, besides the second files: Albania, the five media markets
/// (England, France, Germany, Italy, Spain), Argentina, and a file past the world's.
const COUNTRIES: [u8; 8] = [0, 8, 13, 14, 20, 35, 43, 250];

/// The ordinals the clubs are drawn of.
const ORDINALS: u8 = 6;

/// The competition ids drawn: the three cups and one past them.
const COMPETITIONS: u8 = 4;

/// The stages drawn: from before the play-offs to past the final.
const STAGES: std::ops::Range<i32> = -1..7;

/// A knockout stage's clubs at most drawn: past the round of 16.
const STAGE_CLUBS: usize = 18;

/// The season start's European terms' indices drawn: the cups', the ties', past them.
const TERMS: u16 = 9;

/// The chairman's memo of financial fair play: message 1's lines, the fine its sum.
const MEMO: u16 = 1;

/// A charge's wages past the ratio's halving (a season's bill past 400,000,000).
const LARGE_WAGES: std::ops::Range<u32> = 10_000_000..60_000_000;

/// Last season's income the ratio halves (past 40,000,000).
const LARGE_INCOME: i32 = 40_000_001;

/// The cases whose season start judges a wage bill at its limit or by one off it, of each
/// 100 (the first operation the season start's second half).
const AT_LIMIT: f64 = 0.15;

/// The world mod's settings drawn as on mostly.
const SETTING_ON: u32 = 3;

/// World 2026-27, completed, none without the package.
static WORLD: LazyLock<Option<World>> = LazyLock::new(|| {
    let path = world_2026_27_completed_path().ok()?;
    let files = PackageFiles::read_dir(&path).expect("the completed package reads");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    Some(World::from_package(&opened.package).expect("a valid world"))
});

/// The second team files' numbers.
fn second_files(world: &World) -> Vec<u8> {
    world
        .team_numbering()
        .second_files
        .iter()
        .map(|second| second.file.0)
        .collect()
}

/// A team file: a country of [`COUNTRIES`], or a second file.
fn file(seconds: Vec<u8>) -> BoxedStrategy<u8> {
    let countries = prop::sample::select(COUNTRIES.to_vec());
    if seconds.is_empty() {
        countries.boxed()
    } else {
        prop_oneof![3 => countries, 1 => prop::sample::select(seconds)].boxed()
    }
}

/// A team word.
fn team(seconds: Vec<u8>) -> BoxedStrategy<u16> {
    (file(seconds), 0..ORDINALS)
        .prop_map(|(file, ordinal)| u16::from_be_bytes([file, ordinal]))
        .boxed()
}

/// A season's thousandths of points: mostly real ones, now and then any.
fn thousandths() -> BoxedStrategy<u32> {
    prop_oneof![4 => 0u32..20_000, 1 => any::<u32>()].boxed()
}

/// The seeds: the world's own, random ones, or none.
fn seeds(world: Option<UefaSeeds>, seconds: Vec<u8>) -> BoxedStrategy<Option<UefaSeeds>> {
    let association = (
        file(seconds.clone()),
        [
            thousandths(),
            thousandths(),
            thousandths(),
            thousandths(),
            thousandths(),
        ],
    )
        .prop_map(|(country, seasons)| SeedAssociation {
            country: TeamFileNumber(country),
            seasons,
        });
    let club = (team(seconds), 0u16..30).prop_map(|(team, units)| {
        let [file, ordinal] = team.to_be_bytes();
        SeedClub {
            team: TeamId {
                file: TeamFileNumber(file),
                ordinal: TeamOrdinal(ordinal),
            },
            units,
        }
    });
    let random = (vec(association, 0..12), vec(club, 0..12), any::<u8>()).prop_map(
        |(associations, clubs, cup_only)| {
            Some(UefaSeeds {
                associations,
                clubs,
                cup_only: TeamFileNumber(cup_only),
            })
        },
    );
    prop_oneof![1 => Just(None), 2 => Just(world), 4 => random].boxed()
}

/// The coefficients: each association's seasons random, random clubs.
fn coefficients(seconds: Vec<u8>) -> BoxedStrategy<Coefficients> {
    let club = (
        team(seconds.clone()),
        any::<u16>(),
        prop::array::uniform5(prop_oneof![4 => 0u16..400, 1 => any::<u16>()]),
    )
        .prop_map(|(team, points, seasons)| ClubCoef {
            team,
            points,
            seasons,
        });
    (
        vec((file(seconds), 0..SEASONS, thousandths()), 0..24),
        vec(club, 0..24),
    )
        .prop_map(|(seasons, clubs)| {
            let mut coefficients = Coefficients::new();
            for (country, season, points) in seasons {
                coefficients.seasons[season][usize::from(country)] = points;
            }
            coefficients.clubs = clubs;
            coefficients
        })
        .boxed()
}

/// A balance: near its most, small, or any.
fn balance() -> BoxedStrategy<i32> {
    prop_oneof![
        MOST_BALANCE - 3_000_000..=MOST_BALANCE + 2000,
        -2_000_000..2_000_000i32,
        any::<i32>(),
    ]
    .boxed()
}

/// An amount of the season's money: a real one, or any.
fn amount() -> BoxedStrategy<i32> {
    prop_oneof![4 => 0..20_000_000i32, 1 => any::<i32>()].boxed()
}

/// The career's money, its club among `club`'s.
fn scalars(club: BoxedStrategy<u16>) -> impl Strategy<Value = CareerScalars> {
    (
        (
            balance(),
            balance(),
            prop_oneof![1 => Just(0), 3 => amount()],
            amount(),
            amount(),
        ),
        (
            prop_oneof![4 => 0..200_000u32, 1 => LARGE_WAGES, 1 => any::<u32>()],
            prop_oneof![1 => Just(0u16), 4 => 1u16..60, 1 => any::<u16>()],
            prop_oneof![4 => 0u16..8, 1 => any::<u16>()],
        ),
        (
            club,
            prop_oneof![2 => Just(1u16), 1 => Just(0), 1 => Just(u16::MAX), 1 => any::<u16>()],
            any::<u8>(),
        ),
    )
        .prop_map(
            |(
                (new_balance, old_balance, competition_bonuses, sponsorship, starting_balance),
                (weekly_player_wages, wage_scaling_divisor, current_division_index),
                (sel_team_number, staying_in_old_club, season_playing),
            )| CareerScalars {
                new_balance,
                old_balance,
                competition_bonuses,
                sensisoft_plc_sponsorship: sponsorship,
                starting_balance,
                weekly_player_wages,
                wage_scaling_divisor,
                current_division_index,
                sel_team_number,
                staying_in_old_club,
                season_playing,
                ..CareerScalars::default()
            },
        )
}

/// A saved switch: off, on, or another byte.
fn switch() -> BoxedStrategy<Switch> {
    prop_oneof![3 => Just(Switch::OFF), 3 => Just(Switch::ON), 1 => any::<u8>().prop_map(Switch)]
        .boxed()
}

/// The money's state: a new career's, or random.
fn money(season: u8) -> BoxedStrategy<MoneyState> {
    let prizes = (
        (
            switch(),
            0..COMPETITIONS,
            prop_oneof![Just(season.wrapping_add(1)), any::<u8>()],
        ),
        (0u8..8, 0u8..9, 0u8..9, 0u8..7, switch()),
    )
        .prop_map(
            |((ok, cup, season), (flags, wins, draws, stage, off))| PrizeState {
                ok,
                cup,
                season,
                flags,
                wins,
                draws,
                stage,
                off,
            },
        );
    let fair_play = (
        (switch(), switch(), switch()),
        (
            amount(),
            prop_oneof![3 => amount(), 1 => LARGE_INCOME..=i32::MAX],
            amount(),
        ),
        prop_oneof![Just(0u16), 1u16..60, any::<u16>()],
    )
        .prop_map(
            |((on, blocked, valid), (income, last_income, fine), charges)| FairPlay {
                on,
                blocked,
                valid,
                income,
                last_income,
                fine,
                charges,
            },
        );
    let random = (
        prizes,
        fair_play,
        (amount(), any::<bool>(), amount(), amount()),
    )
        .prop_map(
            |(prizes, fair_play, (tv_period, tv_period_known, wages_end, sponsorship_end))| {
                MoneyState {
                    prizes,
                    fair_play,
                    tv_period,
                    tv_period_known,
                    wages_end,
                    sponsorship_end,
                }
            },
        );
    let fresh = (any::<bool>(), any::<bool>()).prop_map(|(prizes, fair_play)| MoneyState {
        prizes: PrizeState::new_career(prizes),
        fair_play: FairPlay::new_career(fair_play),
        ..MoneyState::default()
    });
    prop_oneof![1 => fresh, 2 => random].boxed()
}

/// 36 clubs, the club at a random row now and then.
fn phase_clubs(club: u16, seconds: Vec<u8>) -> BoxedStrategy<[u16; PHASE_CLUBS]> {
    (
        vec(team(seconds), PHASE_CLUBS),
        prop::option::weighted(0.7, 0..PHASE_CLUBS),
    )
        .prop_map(move |(teams, at)| {
            let mut teams: [u16; PHASE_CLUBS] = teams.try_into().expect("36");
            if let Some(at) = at {
                teams[at] = club;
            }
            teams
        })
        .boxed()
}

/// A knockout stage's clubs: mostly a stage's count, the club among them now and then.
fn stage_clubs(club: u16, seconds: Vec<u8>) -> BoxedStrategy<Vec<u16>> {
    (
        prop_oneof![4 => prop::sample::select(vec![2usize, 4, 8, 16]), 1 => 0..=STAGE_CLUBS],
        vec(team(seconds), STAGE_CLUBS),
        prop::option::weighted(0.7, 0..STAGE_CLUBS),
    )
        .prop_map(move |(count, teams, at)| {
            let mut teams = teams[..count].to_vec();
            if let Some(at) = at.filter(|&at| at < count) {
                teams[at] = club;
            }
            teams
        })
        .boxed()
}

/// An operation, the club's word `club`.
fn op(club: u16, seconds: Vec<u8>) -> BoxedStrategy<FinanceOp> {
    let comp = || 0..COMPETITIONS;
    let small = || 0u16..8;
    prop_oneof![
        1 => Just(FinanceOp::On),
        6 => Just(FinanceOp::Charge),
        2 => Just(FinanceOp::PeriodStart),
        1 => Just(FinanceOp::Loaded),
        2 => amount().prop_map(FinanceOp::PeriodTv),
        1 => Just(FinanceOp::PrizesOn),
        1 => Just(FinanceOp::PrizesNewCareer),
        1 => Just(FinanceOp::PrizesLoadedWithout),
        6 => (comp(), prop_oneof![4 => 0..PHASE_CLUBS, 1 => PHASE_CLUBS..PHASE_CLUBS + 2], (small(), small(), small()), any::<[bool; 2]>(), phase_clubs(club, seconds.clone()))
            .prop_map(|(competition, row, (played, wins, draws), outcome, teams)| FinanceOp::Result {
                competition,
                row: i32::try_from(row).expect("a row"),
                line: [played, wins, draws],
                outcome,
                teams,
            }),
        2 => (comp(), phase_clubs(club, seconds.clone())).prop_map(|(comp, order)| FinanceOp::PhaseEnd(comp, order)),
        3 => (comp(), STAGES, stage_clubs(club, seconds.clone())).prop_map(|(comp, stage, teams)| FinanceOp::Stage(comp, stage, teams)),
        2 => (comp(), prop_oneof![3 => Just(club), 1 => team(seconds)]).prop_map(|(comp, winner)| FinanceOp::CupWon(comp, winner)),
        1 => (0..TERMS).prop_map(FinanceOp::SkipTerm),
        1 => Just(FinanceOp::ShowRow),
        1 => Just(FinanceOp::PrizesShown),
        1 => Just(FinanceOp::FairPlayNewCareer),
        1 => Just(FinanceOp::FairPlayLoadedWithout),
        3 => amount().prop_map(FinanceOp::Gate),
        2 => Just(FinanceOp::SeasonStartBefore),
        2 => Just(FinanceOp::SeasonStartAfter),
        2 => Just(FinanceOp::PurchasesBlocked),
        1 => Just(FinanceOp::FairPlayShown),
        2 => Just(FinanceOp::RatioText),
    ]
    .boxed()
}

/// A case: the world's seeds and coefficients, league phases or not, a career or not, the
/// settings, the career's money and its money's state, the operations.
#[derive(Debug, Clone)]
struct Case {
    /// The seeds.
    seeds: Option<UefaSeeds>,
    /// Whether the world plays league phases.
    phases: bool,
    /// The coefficients.
    coefficients: Coefficients,
    /// A career's game.
    career: bool,
    /// `uefa_prizes`, `financial_fair_play`.
    settings: [bool; 2],
    /// The career's money.
    scalars: CareerScalars,
    /// The money's state.
    money: MoneyState,
    /// The operations.
    ops: Vec<FinanceOp>,
}

/// A case in `world`.
fn case(world: Option<&World>) -> BoxedStrategy<Case> {
    let seconds = world.map(second_files).unwrap_or_default();
    let limit = world
        .and_then(World::finance)
        .map_or(0, |finance| finance.fair_play_limit);
    let own = world.and_then(|world| world.uefa_seeds().cloned());
    let setting = || prop::bool::weighted(f64::from(SETTING_ON) / f64::from(SETTING_ON + 1));
    (
        (
            seeds(own, seconds.clone()),
            prop::bool::weighted(0.85),
            coefficients(seconds.clone()),
            prop::bool::weighted(0.9),
            [setting(), setting()],
        ),
        scalars(team(seconds.clone())),
    )
        .prop_flat_map(
            move |((seeds, phases, coefficients, career, settings), scalars)| {
                let club = scalars.sel_team_number;
                (
                    money(scalars.season_playing),
                    vec(op(club, seconds.clone()), 1..30),
                    prop::option::weighted(AT_LIMIT, -1i64..=1),
                )
                    .prop_map(move |(mut money, mut ops, at_limit)| {
                        if let Some(off) = at_limit {
                            at_the_limit(&mut money, &scalars, limit, off);
                            ops.insert(0, FinanceOp::SeasonStartAfter);
                        }
                        Case {
                            seeds: seeds.clone(),
                            phases,
                            coefficients: coefficients.clone(),
                            career,
                            settings,
                            scalars: scalars.clone(),
                            money,
                            ops,
                        }
                    })
            },
        )
        .boxed()
}

/// `money`'s season end's wage bill set at fair play's limit `limit` (per cent) of the income
/// the season start counts, `off` off it, the rule on and the season counted.
fn at_the_limit(money: &mut MoneyState, scalars: &CareerScalars, limit: i32, off: i64) {
    /// A per cent's divisor.
    const PERCENT: i64 = 100;
    let income = (i64::from(money.sponsorship_end)
        + i64::from(money.fair_play.income)
        + i64::from(scalars.competition_bonuses)
        + i64::from(scalars.starting_balance))
    .clamp(0, i64::from(i32::MAX));
    let limit = i64::from(limit);
    let most = income / PERCENT * limit + income % PERCENT * limit / PERCENT;
    money.wages_end = i32::try_from(most + off).unwrap_or(i32::MAX);
    money.fair_play.on = Switch::ON;
    money.fair_play.valid = Switch::ON;
}

/// `coefficients` as the oracle's.
fn coef_state(coefficients: &Coefficients) -> CoefState {
    CoefState {
        init: coefficients.init,
        ring: coefficients.ring,
        done: coefficients.done,
        teams: coefficients.teams,
        points: coefficients.points,
        seasons: coefficients.seasons,
        clubs: coefficients
            .clubs
            .iter()
            .map(|club| (club.team, club.points, club.seasons))
            .collect(),
        previous_counts: coefficients.previous_counts,
        previous: coefficients.previous,
        finals: coefficients.finals,
        phase_ended: coefficients.phase_ended,
    }
}

/// `seeds` as the oracle's.
fn seeds_setup(seeds: &UefaSeeds) -> SeedsSetup {
    SeedsSetup {
        associations: seeds
            .associations
            .iter()
            .map(|association| (association.country.0, association.seasons))
            .collect(),
        clubs: seeds
            .clubs
            .iter()
            .map(|club| {
                (
                    u16::from_be_bytes([club.team.file.0, club.team.ordinal.0]),
                    club.units,
                )
            })
            .collect(),
        cup_only: seeds.cup_only.0,
    }
}

/// `money` as the oracle's.
fn mirrored(money: &MoneyState) -> FinanceState {
    let MoneyState {
        prizes,
        fair_play,
        tv_period,
        tv_period_known,
        wages_end,
        sponsorship_end,
    } = *money;
    FinanceState {
        prizes: PrizeRaw {
            ok: prizes.ok.0,
            cup: prizes.cup,
            season: prizes.season,
            flags: prizes.flags,
            wins: prizes.wins,
            draws: prizes.draws,
            stage: prizes.stage,
            off: prizes.off.0,
        },
        fair_play: FairPlayRaw {
            on: fair_play.on.0,
            block: fair_play.blocked.0,
            valid: fair_play.valid.0,
            income: fair_play.income,
            last_income: fair_play.last_income,
            fine: fair_play.fine,
            charges: fair_play.charges,
        },
        tv_period,
        tv_period_known: u8::from(tv_period_known),
        wages_end,
        sponsorship: sponsorship_end,
    }
}

/// A test's answer of a truth.
fn truth(on: bool) -> FinanceAnswer {
    FinanceAnswer::Number(i32::from(on))
}

/// Ours: `op` on `state` in `world`.
fn port(
    world: &World,
    (prizes, settings): (&Prizes<'_>, [bool; 2]),
    state: &mut CareerState,
    op: &FinanceOp,
) -> FinanceAnswer {
    let mut money = WorldFinance::of(world, prizes.career).expect("World 2026-27's money");
    let paid = &mut state.world.money.prizes;
    let scalars = &mut state.scalars;
    match op {
        FinanceOp::On => return truth(money.on()),
        FinanceOp::Charge => money.charge_week(state),
        FinanceOp::PeriodStart => money.start_period(state),
        FinanceOp::Loaded => state.world.money.loaded(),
        &FinanceOp::PeriodTv(rows) => {
            return money
                .period_tv(state, rows)
                .map_or(FinanceAnswer::PeriodTv(0, 0), |tv| {
                    FinanceAnswer::PeriodTv(1, tv)
                });
        }
        FinanceOp::PrizesOn => return truth(prizes.on(paid)),
        FinanceOp::PrizesNewCareer => *paid = PrizeState::new_career(settings[0]),
        FinanceOp::PrizesLoadedWithout => *paid = PrizeState::default(),
        FinanceOp::Result {
            competition,
            row,
            line: [played, won, drawn],
            outcome: [result_won, result_drawn],
            teams,
        } => {
            let result = CareerResult {
                competition: *competition,
                row: usize::try_from(*row).expect("a row of the table or past it"),
                line: Line {
                    played: *played,
                    won: *won,
                    drawn: *drawn,
                    ..Line::default()
                },
                won: *result_won,
                drawn: *result_drawn,
                teams,
            };
            prizes.result((paid, scalars), &result);
        }
        FinanceOp::PhaseEnd(competition, order) => {
            prizes.phase_end((paid, scalars), *competition, order);
        }
        FinanceOp::Stage(competition, stage, teams) => {
            let stage = i16::try_from(*stage).expect("a stage");
            prizes.stage((paid, scalars), (*competition, stage), teams);
        }
        &FinanceOp::CupWon(competition, winner) => {
            prizes.cup_won((paid, scalars), competition, winner);
        }
        &FinanceOp::SkipTerm(index) => return truth(prizes.skip_season_start_term(paid, index)),
        FinanceOp::ShowRow => return truth(prizes.show_row((paid, scalars))),
        FinanceOp::PrizesShown => return truth(prizes.shown()),
        FinanceOp::FairPlayNewCareer => {
            state.world.money.fair_play = FairPlay::new_career(settings[1]);
        }
        FinanceOp::FairPlayLoadedWithout => state.world.money.fair_play = FairPlay::default(),
        &FinanceOp::Gate(credited) => money.count_gate(state, credited),
        FinanceOp::SeasonStartBefore => money.season_start_before(state),
        FinanceOp::SeasonStartAfter => {
            let memo = money.season_start_after(state);
            return FinanceAnswer::Shown(
                memo.map(|fine| (MEMO, fine.to_string().into_bytes()))
                    .into_iter()
                    .collect(),
            );
        }
        FinanceOp::PurchasesBlocked => return truth(money.purchases_blocked(state)),
        FinanceOp::FairPlayShown => return truth(money.on()),
        FinanceOp::RatioText => return FinanceAnswer::Text(money.ratio_text(state).into_bytes()),
    }
    FinanceAnswer::None
}

/// The run of `case`'s operations alike on both sides.
fn check(world: &World, case: &Case) -> Result<(), TestCaseError> {
    let setup = FinanceSetup {
        career: case.career,
        coef: CoefSetup {
            seeds: case.seeds.as_ref().map(seeds_setup),
            phases: case.phases,
            second_files: world
                .team_numbering()
                .second_files
                .iter()
                .map(|second| (second.country.0, second.file.0))
                .collect(),
        },
        coef_state: coef_state(&case.coefficients),
        settings: case.settings,
    };
    let prizes = Prizes {
        finance: world.finance().expect("World 2026-27's money"),
        world: CoefWorld {
            seeds: case.seeds.as_ref(),
            phases: case.phases,
            numbering: world.team_numbering(),
        },
        coefficients: &case.coefficients,
        career: case.career,
    };
    let mut oracle = Oracle::lock();
    let fields = oracle.career_scalar_fields();
    let drawn = CareerState {
        scalars: case.scalars.clone(),
        club: Box::new([0; CAREER_RECORD_LEN]),
        season: SeasonTotals::default(),
        markets: Markets::default(),
        teams: Teams::default(),
        contests: Contests::default(),
        seasons: Vec::new().into(),
        world: Default::default(),
    };
    load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
    let mut ours = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
    ours.world.money = case.money;
    let mut upstream = mirrored(&case.money);
    for (step, op) in case.ops.iter().enumerate() {
        let (answer, after) = oracle.world_finance(&setup, &upstream, op);
        let mine = port(world, (&prizes, case.settings), &mut ours, op);
        prop_assert_eq!(&mine, &answer, "step {}: {:?}", step, op);
        prop_assert_eq!(
            mirrored(&ours.world.money),
            after,
            "step {}: {:?}: the money",
            step,
            op
        );
        let theirs = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        prop_assert_eq!(
            &theirs.scalars,
            &ours.scalars,
            "step {}: {:?}: the career",
            step,
            op
        );
        upstream = after;
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn a_world_s_club_money_is_upstream_s(case in case(WORLD.as_ref())) {
        let Some(world) = WORLD.as_ref() else {
            return Ok(());
        };
        check(world, &case)?;
    }
}

#[test]
fn the_completed_package_is_there_or_skipped() {
    openswos_test_utils::require!(world_2026_27_completed_path());
    let world = WORLD.as_ref().expect("the world");
    assert!(world.finance().is_some(), "World 2026-27's money");
}
