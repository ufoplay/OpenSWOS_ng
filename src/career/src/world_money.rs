//! A world's club money (docs/PLAN.md M8 #6c; upstream src/world_finance.c): a career's TV and
//! commercial income with each weekly charge, its gates past a word saturating, its UEFA prize
//! money in a league-phase European cup, and financial fair play at each season's start. None in
//! a world without `rules/finance.json` (World 1996-97: the original game's money).
//!
//! Copyright (c) 2026 Davide Lorigliola. MIT licence (the SWOS 96/97 Mod 4.1's finance.py,
//! uprize.c, uprize2.c, uprize.py and ffp.py, as upstream's world_finance.c ports them).

use openswos_career_save_resource::CareerScalars;
use openswos_common::TeamFileNumber;
use openswos_math::{PERCENT, THOUSAND};
use openswos_world_rules_resource::{CupPrizes, Finance};

use super::finances::{MOST_BALANCE, WorldMoney};
use super::state::CareerState;
use openswos_competition::league_phase::CLUBS;
use openswos_competition::league_phase::CareerResult;
use openswos_competition::uefa_coef::{CoefWorld, Coefficients, SEASONS};
use openswos_world::World;

/// The TV share's tenths of the wage bill (upstream `wages / 10 * 11 + …`: 1.1 times).
const WAGE_SHARE_TENTHS: u32 = 11;

/// Tenths' divisor.
const TENTHS: u32 = 10;

/// Half a thousand: the prizes' rounding (`+ 500u`).
const HALF_THOUSAND: u32 = 500;

/// A rank of no association (upstream `assoc_rank`'s 255).
const NO_RANK: u32 = 255;

/// The knockout play-offs' stage (upstream `UefaPrize_Stage`'s stage 1).
const PLAY_OFFS: i16 = 1;

/// The last knockout stage paid (stage 5).
const LAST_STAGE: i16 = 5;

/// The clubs of a round of 16.
const ROUND_OF_16: usize = 16;

/// Of the quarter-finals.
const QUARTER_FINALS: usize = 8;

/// Of the semi-finals.
const SEMI_FINALS: usize = 4;

/// Of the final.
const FINAL: usize = 2;

/// The league phase's places 1 to 8 (`P_TOP8`'s).
const TOP_8: usize = 8;

/// Its places 1 to 16 (`P_TOP16`'s).
const TOP_16: usize = 16;

/// Financial fair play's fine: half the excess (`x / 2`).
const FINE_SHARE: i32 = 2;

/// Financial fair play's fine is rounded down to thousands.
const FINE_ROUNDING: i32 = 1000;

/// The ratio's income at most before both halve (upstream `Ffp_RatioText`'s 40,000,000: the
/// remainder times 10 stays in 32 bits).
const RATIO_INCOME_MOST: u32 = 40_000_000;

/// The ratio's whole part at most shown (past it, 999).
const RATIO_WHOLE_MOST: u32 = 9;

/// The ratio shown past [`RATIO_WHOLE_MOST`].
const RATIO_PAST: u32 = 999;

/// The ratio's decimals: per cent.
const RATIO_DECIMALS: usize = 2;

/// A saved switch (upstream's `uint8_t` flags): on when not 0, kept as read (a save's 2 stays 2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Switch(pub u8);

impl Switch {
    /// Off.
    pub const OFF: Self = Self(0);
    /// On, as upstream sets it.
    pub const ON: Self = Self(1);

    /// On as `on` says.
    #[must_use]
    pub fn of(on: bool) -> Self {
        Self(u8::from(on))
    }

    /// Whether it is on.
    #[must_use]
    pub fn is_on(self) -> bool {
        self.0 != 0
    }
}

/// The UEFA prizes paid this season (upstream `UefaPrizeState`, `g_uefaPrize`: the career's,
/// saved).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct PrizeState {
    /// Kept since the career began (false: an older save's, whose first event counts as paid
    /// what its club has reached).
    pub ok: Switch,
    /// The cup paid (its competition id).
    pub cup: u8,
    /// The season paid, stamped one past `_seasonPlaying`.
    pub season: u8,
    /// What is paid: [`PrizeState::PARTICIPATION`], [`PrizeState::WON`],
    /// [`PrizeState::RANKED`].
    pub flags: u8,
    /// The league phase's wins paid.
    pub wins: u8,
    /// Its draws paid.
    pub draws: u8,
    /// The furthest knockout stage paid (1 the play-offs).
    pub stage: u8,
    /// The prizes switched off (the season start's European term paid again).
    pub off: Switch,
}

impl PrizeState {
    /// The participation paid (`F_PART`).
    pub const PARTICIPATION: u8 = 1;
    /// The cup won paid (`F_WON`).
    pub const WON: u8 = 1 << 1;
    /// The ranking pillar paid (`F_RANK`).
    pub const RANKED: u8 = 1 << 2;

    /// A new career's (upstream `UefaPrize_NewCareer`): nothing reached, the prizes on as
    /// `on` says.
    #[must_use]
    pub fn new_career(on: bool) -> Self {
        Self {
            ok: Switch::ON,
            off: Switch::of(!on),
            ..Self::default()
        }
    }
}

/// Financial fair play's state (upstream `FfpState`, `g_ffp`: the career's, saved).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct FairPlay {
    /// The rule on for this career.
    pub on: Switch,
    /// Sanctioned this season: purchases refused while over the limit.
    pub blocked: Switch,
    /// Its income covers the whole season (off: an older save loaded mid-season).
    pub valid: Switch,
    /// The season's gates and TV base so far.
    pub income: i32,
    /// Last season's income (0 none of the club's).
    pub last_income: i32,
    /// The fine taken at this season's start.
    pub fine: i32,
    /// The season's match charges: the season-end wage bill's.
    pub charges: u16,
}

impl FairPlay {
    /// A new career's (upstream `Ffp_NewCareer`): on as `on` says, counted from its first
    /// season.
    #[must_use]
    pub fn new_career(on: bool) -> Self {
        Self {
            on: Switch::of(on),
            valid: Switch::ON,
            ..Self::default()
        }
    }
}

/// A world's club money's state: what the career keeps (the prizes, fair play) and what a
/// session holds (the period's TV share, the season's end for fair play: not saved).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct MoneyState {
    /// The UEFA prizes paid.
    pub prizes: PrizeState,
    /// Financial fair play.
    pub fair_play: FairPlay,
    /// This statement period's TV share (upstream `s_tvPeriod`).
    pub tv_period: i32,
    /// Whether the period began in this session (upstream `s_tvPeriodKnown`).
    pub tv_period_known: bool,
    /// The wage bill at the season's end (upstream `s_ffpWagesEnd`).
    pub wages_end: i32,
    /// The ending season's sponsorship (upstream `s_ffpSponsorship`).
    pub sponsorship_end: i32,
}

impl MoneyState {
    /// A loaded career's (upstream `WorldFinance_Loaded`): the period's TV share unknown.
    pub fn loaded(&mut self) {
        self.tv_period = 0;
        self.tv_period_known = false;
    }
}

/// `amount` credited to the balance, at most [`MOST_BALANCE`] (upstream `credit`).
fn credit(scalars: &mut CareerScalars, amount: i32) {
    scalars.new_balance = if scalars.new_balance > MOST_BALANCE.wrapping_sub(amount) {
        MOST_BALANCE
    } else {
        scalars.new_balance.wrapping_add(amount)
    };
}

/// The weekly wages, none below 0 (upstream's `_weeklyPlayerWages > 0 ? … : 0`).
fn weekly_wages(scalars: &CareerScalars) -> i32 {
    scalars.weekly_player_wages.cast_signed().max(0)
}

/// A world's club money in a game (upstream src/world_finance.c's TV income and gate cap: the
/// world's `rules/finance.json`, `career` its career's).
#[derive(Debug, Clone, Copy)]
pub struct WorldFinance<'a> {
    /// The world's money.
    pub finance: &'a Finance,
    /// The world.
    pub world: &'a World,
    /// Whether the game is a career (upstream `_gameType == GAME_TYPE_CAREER`).
    pub career: bool,
}

impl<'a> WorldFinance<'a> {
    /// `world`'s club money in a game, `career` whether a career's: none in a world without it
    /// (upstream `world()`: World 1996-97's, the original game's money).
    #[must_use]
    pub fn of(world: &'a World, career: bool) -> Option<Self> {
        world.finance().map(|finance| Self {
            finance,
            world,
            career,
        })
    }
}

impl WorldFinance<'_> {
    /// Whether it pays (upstream `WorldFinance_On`, `Ffp_Shown`: CLUB BUSINESS shows the
    /// ratio): a career.
    #[must_use]
    pub fn on(&self) -> bool {
        self.career
    }

    /// The career club's division as a level of its league (upstream `tv_level`): a level of
    /// parallel groups one level, a league without groups its division.
    fn tv_level(&self, scalars: &CareerScalars) -> usize {
        let [_, file] = scalars.sel_team_number.to_le_bytes();
        let country = self
            .world
            .team_numbering()
            .file_country(TeamFileNumber(file));
        let division = usize::from(scalars.current_division_index);
        self.world
            .league_groups(country)
            .and_then(|league| {
                league.levels.iter().position(|level| {
                    let first = usize::from(level.first);
                    division >= first && division < first + level.sizes.len()
                })
            })
            .unwrap_or(division)
    }

    /// The statement period's SPONSORS + TV RIGHTS row (upstream `WorldFinance_PeriodTv`),
    /// `rows_total` the statement's other rows: this period's share, or for a period begun
    /// before a load what balances the statement; none outside a career.
    #[must_use]
    pub fn period_tv(&self, state: &CareerState, rows_total: i32) -> Option<i32> {
        if !self.on() {
            return None;
        }
        let money = &state.world.money;
        if money.tv_period_known {
            return Some(money.tv_period);
        }
        let scalars = &state.scalars;
        Some(
            scalars
                .new_balance
                .wrapping_sub(scalars.old_balance)
                .wrapping_sub(rows_total),
        )
    }

    /// The wage bill of `charges` charges, saturating (upstream `wage_bill`).
    fn wage_bill(scalars: &CareerScalars, charges: u16) -> i32 {
        weekly_wages(scalars).saturating_mul(i32::from(charges))
    }

    /// Financial fair play's limit on the wage bill (upstream `over_by`'s): its share of last
    /// season's income.
    fn wages_limit(&self, fair_play: &FairPlay) -> i32 {
        let income = fair_play.last_income;
        let limit = self.finance.fair_play_limit;
        (income / PERCENT.cast_signed())
            .wrapping_mul(limit)
            .wrapping_add(
                (income % PERCENT.cast_signed()).wrapping_mul(limit) / PERCENT.cast_signed(),
            )
    }

    /// The wage bill over financial fair play's limit (upstream `over_by`: above 0 over it).
    fn over_by(&self, fair_play: &FairPlay, wages: i32) -> i32 {
        wages.wrapping_sub(self.wages_limit(fair_play))
    }

    /// Financial fair play before the season's money (upstream `Ffp_SeasonStartBefore`): the
    /// wage bill at the season's end (its charges', a season of none the new one's), the
    /// ending season's sponsorship.
    pub fn season_start_before(&self, state: &mut CareerState) {
        if !self.on() {
            return;
        }
        let scalars = &state.scalars;
        let money = &mut state.world.money;
        let charges = match money.fair_play.charges {
            0 => scalars.wage_scaling_divisor,
            charges => charges,
        };
        money.wages_end = Self::wage_bill(scalars, charges);
        money.sponsorship_end = scalars.sensisoft_plc_sponsorship;
    }

    /// Financial fair play after the season's money (upstream `Ffp_SeasonStartAfter`): the
    /// ending season's income (its sponsorship, gates and TV base, the competition bonuses and
    /// the chairman's money just paid) kept as last season's for a club staying on; with the
    /// rule on and the wage bill past its limit, the purchases blocked and a fine of half the
    /// excess (down to thousands) taken: the fine, the chairman's memo's, returned.
    pub fn season_start_after(&self, state: &mut CareerState) -> Option<i32> {
        if !self.on() {
            return None;
        }
        let scalars = &mut state.scalars;
        let money = &mut state.world.money;
        let income = (i64::from(money.sponsorship_end)
            + i64::from(money.fair_play.income)
            + i64::from(scalars.competition_bonuses)
            + i64::from(scalars.starting_balance))
        .min(i64::from(i32::MAX));
        let fair_play = &mut money.fair_play;
        fair_play.income = 0;
        fair_play.fine = 0;
        fair_play.blocked = Switch::OFF;
        fair_play.last_income = 0;
        let mut memo = None;
        if scalars.staying_in_old_club.cast_signed() > 0 && fair_play.valid.is_on() && income > 0 {
            fair_play.last_income = i32::try_from(income).expect("at most i32::MAX");
            let excess = self.over_by(fair_play, money.wages_end);
            if fair_play.on.is_on() && excess > 0 {
                fair_play.blocked = Switch::ON;
                fair_play.fine = excess / FINE_SHARE / FINE_ROUNDING * FINE_ROUNDING;
                scalars.new_balance = scalars.new_balance.wrapping_sub(fair_play.fine);
                memo = Some(fair_play.fine);
            }
        }
        fair_play.valid = Switch::ON;
        fair_play.charges = scalars.wage_scaling_divisor;
        memo
    }

    /// Whether the club's purchases are refused (upstream `Ffp_PurchasesBlocked`): sanctioned
    /// and still over the limit.
    #[must_use]
    pub fn purchases_blocked(&self, state: &CareerState) -> bool {
        let fair_play = &state.world.money.fair_play;
        // Faithful to the original: `over_by(...) > 0`, whose 32-bit difference overflows for
        // a save's negative income under a saturated bill; the compiled C compares the bill
        // with the limit, as here.
        self.on()
            && fair_play.on.is_on()
            && fair_play.blocked.is_on()
            && Self::wage_bill(&state.scalars, state.scalars.wage_scaling_divisor)
                > self.wages_limit(fair_play)
    }

    /// CLUB BUSINESS's ratio (upstream `Ffp_RatioText`): "WAGES/INCOME 37% (MAX 40%)", the
    /// wage bill now per cent of last season's income, `--` with none.
    #[must_use]
    pub fn ratio_text(&self, state: &CareerState) -> String {
        let fair_play = &state.world.money.fair_play;
        let ratio = if fair_play.last_income > 0 {
            let mut wages =
                Self::wage_bill(&state.scalars, state.scalars.wage_scaling_divisor).cast_unsigned();
            let mut income = fair_play.last_income.cast_unsigned();
            while income > RATIO_INCOME_MOST {
                wages >>= 1;
                income >>= 1;
            }
            let mut ratio = wages / income;
            let mut rest = wages % income;
            if ratio > RATIO_WHOLE_MOST {
                ratio = RATIO_PAST;
            } else {
                for _ in 0..RATIO_DECIMALS {
                    rest *= TENTHS;
                    ratio = ratio * TENTHS + rest / income;
                    rest %= income;
                }
            }
            format!("{ratio}%")
        } else {
            "--".to_owned()
        };
        format!(
            "WAGES/INCOME {ratio} (MAX {}%)",
            self.finance.fair_play_limit
        )
    }
}

impl WorldMoney for WorldFinance<'_> {
    /// The week's TV and commercial share (upstream `WorldFinance_Charge`): the club's level's
    /// season's money a charge's share, 1.1 times the wage bill; counted in the period and, its
    /// base alone, in fair play's income.
    fn charge_week(&mut self, state: &mut CareerState) {
        if !self.on() {
            return;
        }
        let bases = &self.finance.tv_base;
        let level = self.tv_level(&state.scalars).min(bases.len() - 1);
        let scalars = &mut state.scalars;
        let base = match scalars.wage_scaling_divisor {
            0 => 0,
            divisor => bases[level] / i32::from(divisor),
        };
        let wages = weekly_wages(scalars).cast_unsigned();
        let share =
            wages / TENTHS * WAGE_SHARE_TENTHS + wages % TENTHS * WAGE_SHARE_TENTHS / TENTHS;
        let tv = base.wrapping_add(share.cast_signed());
        let money = &mut state.world.money;
        money.tv_period = money.tv_period.wrapping_add(tv);
        money.fair_play.income = money.fair_play.income.wrapping_add(base);
        credit(scalars, tv);
    }

    /// A statement period begun (upstream `WorldFinance_PeriodStart`).
    fn start_period(&mut self, state: &mut CareerState) {
        let money = &mut state.world.money;
        money.tv_period = 0;
        money.tv_period_known = true;
    }

    fn gate_saturates(&self) -> bool {
        self.on()
    }

    /// A gate credited, counted in fair play's income (upstream `Ffp_Gate`).
    fn count_gate(&mut self, state: &mut CareerState, credited: i32) {
        if self.on() {
            let fair_play = &mut state.world.money.fair_play;
            fair_play.income = fair_play.income.wrapping_add(credited);
        }
    }
}

/// A league-phase cup's payment (upstream's `P_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Payment {
    /// The participation.
    Participation,
    /// A win.
    Win,
    /// A draw.
    Draw,
    /// The play-offs reached.
    PlayOffs,
    /// The round of 16.
    RoundOf16,
    /// The quarter-finals.
    QuarterFinals,
    /// The semi-finals.
    SemiFinals,
    /// The final.
    Final,
    /// The cup won.
    Winner,
    /// A ranking pillar's share.
    RankingShare,
    /// Places 1 to 8.
    Top8,
    /// Places 9 to 16.
    Top16,
}

impl Payment {
    /// Its euros in `prizes`.
    fn euros(self, prizes: &CupPrizes) -> u32 {
        match self {
            Self::Participation => prizes.participation,
            Self::Win => prizes.win,
            Self::Draw => prizes.draw,
            Self::PlayOffs => prizes.play_offs,
            Self::RoundOf16 => prizes.round_of_16,
            Self::QuarterFinals => prizes.quarter_finals,
            Self::SemiFinals => prizes.semi_finals,
            Self::Final => prizes.final_reached,
            Self::Winner => prizes.winner,
            Self::RankingShare => prizes.ranking_share,
            Self::Top8 => prizes.top_8,
            Self::Top16 => prizes.top_16,
        }
    }
}

/// `amount` rounded to the nearest thousand (`(a + 500u) / 1000u * 1000u`), wrapping as the
/// C's.
fn to_thousands(amount: u32) -> u32 {
    amount.wrapping_add(HALF_THOUSAND) / THOUSAND * THOUSAND
}

/// What an older save's club has reached at its first prize event, counted as paid (upstream
/// `cur`'s arguments).
#[derive(Debug, Clone, Copy, Default)]
struct Reached {
    /// The participation.
    participation: bool,
    /// The league phase's wins (kept to a byte).
    wins: u32,
    /// Its draws (kept to a byte).
    draws: u32,
    /// The furthest knockout stage.
    stage: u8,
    /// The cup won.
    won: bool,
    /// The ranking pillar.
    ranked: bool,
}

/// What a world's UEFA prizes are paid by (upstream `UefaPrize_*`): its money, its
/// coefficients, whether the game is a career.
#[derive(Debug, Clone, Copy)]
pub struct Prizes<'a> {
    /// The world's money.
    pub finance: &'a Finance,
    /// The coefficients' world.
    pub world: CoefWorld<'a>,
    /// The coefficients now.
    pub coefficients: &'a Coefficients,
    /// Whether the game is a career.
    pub career: bool,
}

/// The money a prize moves: the prizes paid, the career's scalars (the balance, the
/// competition bonuses, the club, the season).
pub(crate) type PrizeMoney<'a> = (&'a mut PrizeState, &'a mut CareerScalars);

impl Prizes<'_> {
    /// Whether they are paid (upstream `UefaPrize_On`): a career in a world of coefficients,
    /// the prizes on.
    #[must_use]
    pub fn on(&self, state: &PrizeState) -> bool {
        self.career && self.world.on() && !state.off.is_on()
    }

    /// Whether CLUB BUSINESS shows the switch (upstream `UefaPrize_Shown`).
    #[must_use]
    pub fn shown(&self) -> bool {
        self.career && self.world.on()
    }

    /// Whether the statement shows a UEFA PRIZE MONEY row (upstream `UefaPrize_ShowRow`).
    #[must_use]
    pub fn show_row(&self, (state, scalars): (&PrizeState, &CareerScalars)) -> bool {
        scalars.competition_bonuses != 0 && self.on(state)
    }

    /// Whether the season start's European term of slot `index` is left to the prizes
    /// (upstream `UefaPrize_SkipSeasonStartTerm`: the three UEFA cups, a world's qualifying tie
    /// into one).
    #[must_use]
    pub fn skip_season_start_term(&self, state: &PrizeState, index: u16) -> bool {
        /// The UEFA cups' slots' last index.
        const LAST_CUP: u16 = 2;
        /// A world's qualifying ties' slots.
        const TIES: std::ops::RangeInclusive<u16> = 4..=6;
        self.on(state) && (index <= LAST_CUP || TIES.contains(&index))
    }

    /// The payment `payment` of cup `cup`'s prizes in the game's money (upstream `amount`): a
    /// ranking pillar's share as it is, every other rounded to thousands.
    fn amount(&self, cup: &CupPrizes, payment: Payment) -> u32 {
        let amount = payment.euros(cup) / self.finance.euros_per_unit;
        match payment {
            Payment::RankingShare => amount,
            Payment::Participation
            | Payment::Win
            | Payment::Draw
            | Payment::PlayOffs
            | Payment::RoundOf16
            | Payment::QuarterFinals
            | Payment::SemiFinals
            | Payment::Final
            | Payment::Winner
            | Payment::Top8
            | Payment::Top16 => to_thousands(amount),
        }
    }

    /// `amount` rounded to thousands paid as a competition bonus (upstream `pay_raw`), none
    /// for 0.
    fn pay_raw(scalars: &mut CareerScalars, amount: u32) {
        let amount = to_thousands(amount).cast_signed();
        if amount == 0 {
            return;
        }
        scalars.competition_bonuses = scalars.competition_bonuses.wrapping_add(amount);
        credit(scalars, amount);
    }

    /// `count` of payment `payment` of cup `cup` paid (upstream `pay`).
    fn pay(&self, scalars: &mut CareerScalars, (cup, payment): (&CupPrizes, Payment), count: u32) {
        Self::pay_raw(scalars, self.amount(cup, payment).wrapping_mul(count));
    }

    /// The prizes' state for cup `cup` this season (upstream `cur`): kept for the same cup and
    /// season; another's starts at nothing, an older save's at what its club has `reached`,
    /// counted as paid.
    fn current(
        state: &mut PrizeState,
        (cup, season): (u8, u8),
        reached: Reached,
    ) -> &mut PrizeState {
        let stamp = season.wrapping_add(1);
        if state.ok.is_on() && state.cup == cup && state.season == stamp {
            return state;
        }
        let Reached {
            participation,
            wins,
            draws,
            stage,
            won,
            ranked,
        } = if state.ok.is_on() {
            Reached::default()
        } else {
            reached
        };
        let [wins, ..] = wins.to_le_bytes();
        let [draws, ..] = draws.to_le_bytes();
        let flag = |reached: bool, flag: u8| if reached { flag } else { 0 };
        *state = PrizeState {
            ok: Switch::ON,
            cup,
            season: stamp,
            flags: flag(participation, PrizeState::PARTICIPATION)
                | flag(won, PrizeState::WON)
                | flag(ranked, PrizeState::RANKED),
            wins,
            draws,
            stage,
            off: state.off,
        };
        state
    }

    /// The rank of association `country` by its 5 seasons' coefficients (upstream
    /// `assoc_rank`): the associations better, the seeds' order on a tie; 255 for none.
    fn association_rank(&self, country: u8) -> u32 {
        let Some(seeds) = self.world.seeds else {
            return NO_RANK;
        };
        let total = |country: u8| {
            (0..SEASONS).fold(0u32, |sum, season| {
                sum.wrapping_add(self.coefficients.seasons[season][usize::from(country)])
            })
        };
        let mut found = None;
        let mut mine = 0u32;
        for (at, association) in seeds.associations.iter().enumerate() {
            if association.country.0 == country {
                found = Some(at);
                mine = mine.wrapping_add(total(country));
            }
        }
        let Some(own) = found else {
            return NO_RANK;
        };
        let better = seeds
            .associations
            .iter()
            .enumerate()
            .filter(|&(at, association)| {
                let theirs = total(association.country.0);
                theirs > mine || (theirs == mine && at < own)
            })
            .count();
        u32::try_from(better).expect("at most 256 associations")
    }

    /// The media market of the club of word `team` (upstream `market`): its association's
    /// place among the biggest, else past them by its coefficients' rank.
    fn market(&self, team: u16) -> u32 {
        let [file, _] = team.to_be_bytes();
        let country = self.world.numbering.file_country(TeamFileNumber(file)).0;
        let markets = &self.finance.media_markets;
        match markets.iter().position(|&market| market == country) {
            Some(at) => u32::try_from(at).expect("a few markets"),
            None => u32::try_from(markets.len())
                .expect("a few markets")
                .wrapping_add(self.association_rank(country)),
        }
    }

    /// The value pillar of the club of row `own` among the league phase's `teams` (upstream
    /// `value_pillar`, paid with the participation): its European rank by the market's and the
    /// coefficients' ranks summed (the coefficients' on a tie), its other rank by the
    /// coefficients'; each pillar's share times the places below it.
    fn value_pillar(
        &self,
        scalars: &mut CareerScalars,
        (cup, own): (&CupPrizes, usize),
        teams: &[u16; CLUBS],
    ) {
        let coefficients = teams.map(|team| self.coefficients.club_coefficient(&self.world, team));
        let markets = teams.map(|team| self.market(team));
        let mut by_market = [0u32; CLUBS];
        let mut by_coefficient = [0u32; CLUBS];
        for one in 0..CLUBS {
            for other in 0..CLUBS {
                let better = coefficients[other] > coefficients[one]
                    || (coefficients[other] == coefficients[one] && other < one);
                by_coefficient[one] += u32::from(better);
                by_market[one] += u32::from(
                    markets[other] < markets[one] || (markets[other] == markets[one] && better),
                );
            }
        }
        let summed = |at: usize| by_market[at] + by_coefficient[at];
        let european = (0..CLUBS)
            .filter(|&other| {
                summed(other) < summed(own)
                    || (summed(other) == summed(own) && by_coefficient[other] < by_coefficient[own])
            })
            .count();
        let clubs = u32::try_from(CLUBS).expect("36");
        let european = u32::try_from(european).expect("at most 36");
        let [european_share, other_share] = cup.value_shares;
        let unit = self.finance.euros_per_unit;
        Self::pay_raw(
            scalars,
            (european_share / unit)
                .wrapping_mul(clubs.wrapping_sub(european))
                .wrapping_add(
                    (other_share / unit).wrapping_mul(clubs.wrapping_sub(by_coefficient[own])),
                ),
        );
    }

    /// The career club's league-phase result paid (upstream `UefaPrize_Result`): the
    /// participation with the value pillar once, each win and draw not paid yet.
    pub fn result(&self, (state, scalars): PrizeMoney<'_>, result: &CareerResult<'_>) {
        let Some(cup) = self.finance.prizes.get(usize::from(result.competition)) else {
            return;
        };
        if !self.on(state) || result.row >= CLUBS {
            return;
        }
        let line = result.line;
        // The result is in the line: an older save counts what came before it as paid.
        let reached = Reached {
            participation: line.played > 1,
            wins: u32::from(line.won).wrapping_sub(u32::from(result.won)),
            draws: u32::from(line.drawn).wrapping_sub(u32::from(result.drawn)),
            stage: 0,
            won: false,
            ranked: false,
        };
        let paid = Self::current(state, (result.competition, scalars.season_playing), reached);
        if paid.flags & PrizeState::PARTICIPATION == 0 {
            paid.flags |= PrizeState::PARTICIPATION;
            self.pay(scalars, (cup, Payment::Participation), 1);
            self.value_pillar(scalars, (cup, result.row), result.teams);
        }
        let (wins, draws) = (u32::from(line.won), u32::from(line.drawn));
        if wins > u32::from(paid.wins) {
            self.pay(scalars, (cup, Payment::Win), wins - u32::from(paid.wins));
            [paid.wins, ..] = wins.to_le_bytes();
        }
        if draws > u32::from(paid.draws) {
            self.pay(scalars, (cup, Payment::Draw), draws - u32::from(paid.draws));
            [paid.draws, ..] = draws.to_le_bytes();
        }
    }

    /// The league phase's end paid (upstream `UefaPrize_PhaseEnd`): the ranking pillar once,
    /// a share for each place below the club's, places 1 to 8 or 9 to 16 their own.
    pub fn phase_end(
        &self,
        (state, scalars): PrizeMoney<'_>,
        competition: u8,
        order: &[u16; CLUBS],
    ) {
        let Some(cup) = self.finance.prizes.get(usize::from(competition)) else {
            return;
        };
        if !self.on(state) {
            return;
        }
        let Some(place) = order
            .iter()
            .position(|&team| team == scalars.sel_team_number)
        else {
            return;
        };
        let paid = Self::current(
            state,
            (competition, scalars.season_playing),
            Reached {
                participation: true,
                ..Reached::default()
            },
        );
        if paid.flags & PrizeState::RANKED != 0 {
            return;
        }
        paid.flags |= PrizeState::RANKED;
        let below = u32::try_from(CLUBS - place).expect("at most 36");
        self.pay(scalars, (cup, Payment::RankingShare), below);
        if place < TOP_16 {
            let top = if place < TOP_8 {
                Payment::Top8
            } else {
                Payment::Top16
            };
            self.pay(scalars, (cup, top), 1);
        }
    }

    /// A knockout stage reached paid (upstream `UefaPrize_Stage`): the play-offs (stage 1),
    /// the round of 16, the quarter-finals, the semi-finals or the final by its clubs `teams`,
    /// each stage once.
    pub fn stage(
        &self,
        (state, scalars): PrizeMoney<'_>,
        (competition, stage): (u8, i16),
        teams: &[u16],
    ) {
        let Some(cup) = self.finance.prizes.get(usize::from(competition)) else {
            return;
        };
        if !(PLAY_OFFS..=LAST_STAGE).contains(&stage) || !self.on(state) {
            return;
        }
        if !teams.contains(&scalars.sel_team_number) {
            return;
        }
        let payment = if stage == PLAY_OFFS {
            Payment::PlayOffs
        } else {
            match teams.len() {
                ROUND_OF_16 => Payment::RoundOf16,
                QUARTER_FINALS => Payment::QuarterFinals,
                SEMI_FINALS => Payment::SemiFinals,
                FINAL => Payment::Final,
                _ => return,
            }
        };
        let [stage, ..] = stage.to_le_bytes();
        let paid = Self::current(
            state,
            (competition, scalars.season_playing),
            Reached {
                participation: true,
                stage,
                ranked: true,
                ..Reached::default()
            },
        );
        if stage > paid.stage {
            paid.stage = stage;
            self.pay(scalars, (cup, payment), 1);
        }
    }

    /// The cup won by the club of word `winner` paid, the career club's once (upstream
    /// `UefaPrize_CupWon`).
    pub fn cup_won(&self, (state, scalars): PrizeMoney<'_>, competition: u8, winner: u16) {
        let Some(cup) = self.finance.prizes.get(usize::from(competition)) else {
            return;
        };
        if winner != scalars.sel_team_number || !self.on(state) {
            return;
        }
        let paid = Self::current(
            state,
            (competition, scalars.season_playing),
            Reached {
                participation: true,
                won: true,
                ranked: true,
                ..Reached::default()
            },
        );
        if paid.flags & PrizeState::WON == 0 {
            paid.flags |= PrizeState::WON;
            self.pay(scalars, (cup, Payment::Winner), 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{FinanceSettings, GroupLeague, GroupLevel, LeagueGroups};

    use super::*;
    use crate::state::{Contests, Markets, SeasonTotals, Teams, WorldParts};
    use openswos_competition::table::Line;
    use openswos_competition::uefa_coef::{SeedAssociation, UefaSeeds};
    use openswos_sim::CAREER_RECORD_LEN;
    use openswos_world::fixture::{ALBANIA, ENGLAND, package};

    /// A season's TV money by level (World 2026-27's).
    const TV_BASE: [i32; 4] = [3_000_000, 1_200_000, 500_000, 200_000];

    /// The game's money is a twentieth of the euros.
    const EUROS_PER_UNIT: u32 = 20;

    /// Financial fair play's limit, per cent.
    const LIMIT: i32 = 40;

    /// The Champions League's prizes (World 2026-27's), in euros.
    const CUP: CupPrizes = CupPrizes {
        participation: 18_620_000,
        win: 2_100_000,
        draw: 700_000,
        play_offs: 1_000_000,
        round_of_16: 11_000_000,
        quarter_finals: 12_500_000,
        semi_finals: 15_000_000,
        final_reached: 18_500_000,
        winner: 6_500_000,
        ranking_share: 275_000,
        top_8: 2_000_000,
        top_16: 1_000_000,
        value_shares: [935_000, 346_000],
    };

    /// A season's charges.
    const CHARGES: u16 = 40;

    /// A week's wages, its last digit not 0.
    const WAGES: i32 = 1005;

    /// [`WAGES`]' TV share: 1.1 times, the tenth of the last digit down (1100 + 5).
    const WAGES_SHARE: i32 = 1105;

    /// The career's season (`_seasonPlaying`).
    const SEASON: u8 = 3;

    /// The career club: England's first.
    const CLUB: u16 = u16::from_be_bytes([ENGLAND.0, 0]);

    /// The test world's money: both switches on.
    fn finance() -> Finance {
        Finance {
            tv_base: TV_BASE.to_vec(),
            prizes: vec![CUP],
            euros_per_unit: EUROS_PER_UNIT,
            media_markets: vec![ENGLAND.0],
            fair_play_limit: LIMIT,
            defaults: FinanceSettings {
                uefa_prizes: true,
                financial_fair_play: true,
            },
        }
    }

    /// A level of `groups` groups from division `first`.
    fn level(first: u8, groups: usize) -> GroupLevel {
        GroupLevel {
            first,
            sizes: vec![0; groups],
            name: None,
        }
    }

    /// The small world with [`finance`], England's league a division, two groups, a division.
    fn world() -> World {
        let mut package = package();
        package.rules.finance = Some(finance());
        package.rules.league_groups = Some(LeagueGroups {
            leagues: vec![GroupLeague {
                country: ENGLAND.0,
                levels: vec![level(0, 1), level(1, 2), level(3, 1)],
                clubs: Vec::new(),
            }],
        });
        World::from_package(&package).expect("a valid world")
    }

    /// A career of the England club in division `division`, its wages and charges.
    fn career(division: u16) -> CareerState {
        CareerState {
            scalars: CareerScalars {
                sel_team_number: CLUB,
                current_division_index: division,
                wage_scaling_divisor: CHARGES,
                weekly_player_wages: WAGES.cast_unsigned(),
                season_playing: SEASON,
                ..CareerScalars::default()
            },
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams::default(),
            contests: Contests::default(),
            seasons: Vec::new().into(),
            world: WorldParts::default(),
        }
    }

    #[test]
    fn a_switch_is_on_when_not_zero() {
        assert!(Switch(2).is_on(), "a save's 2");
        assert!(!Switch::OFF.is_on());
        assert_eq!(Switch::of(true), Switch::ON);
        assert_eq!(Switch::of(false), Switch::OFF);
    }

    #[test]
    fn a_new_career_has_reached_nothing() {
        assert_eq!(
            PrizeState::new_career(false),
            PrizeState {
                ok: Switch::ON,
                off: Switch::ON,
                ..PrizeState::default()
            }
        );
        assert_eq!(PrizeState::new_career(true).off, Switch::OFF);
        let fair_play = FairPlay::new_career(true);
        assert_eq!((fair_play.on, fair_play.valid), (Switch::ON, Switch::ON));
        assert_eq!(FairPlay::new_career(false).on, Switch::OFF);
    }

    #[test]
    fn a_load_forgets_the_period_s_tv_share_alone() {
        let mut money = MoneyState {
            tv_period: WAGES,
            tv_period_known: true,
            wages_end: WAGES,
            ..MoneyState::default()
        };
        money.loaded();
        assert_eq!((money.tv_period, money.tv_period_known), (0, false));
        assert_eq!(money.wages_end, WAGES, "kept");
    }

    #[test]
    fn the_week_s_tv_share_is_the_level_s_money_and_more_than_the_wages() {
        let world = world();
        let mut money = WorldFinance::of(&world, true).expect("its money");
        // Division 2 is the second group of level 1.
        let mut state = career(2);
        money.charge_week(&mut state);
        let base = TV_BASE[1] / i32::from(CHARGES);
        assert_eq!(state.scalars.new_balance, base + WAGES_SHARE);
        assert_eq!(state.world.money.tv_period, base + WAGES_SHARE);
        assert_eq!(state.world.money.fair_play.income, base, "the base alone");
        // Division 3 is level 2; a level past the money's last its last's.
        let mut lower = career(3);
        money.charge_week(&mut lower);
        assert_eq!(
            lower.scalars.new_balance,
            TV_BASE[2] / i32::from(CHARGES) + WAGES_SHARE
        );
        let mut far = career(9);
        money.charge_week(&mut far);
        assert_eq!(
            far.scalars.new_balance,
            TV_BASE[3] / i32::from(CHARGES) + WAGES_SHARE
        );
        // A league without groups: its division; no charges, no base; wages below 0 none.
        let mut albania = career(1);
        albania.scalars.sel_team_number = u16::from_be_bytes([ALBANIA.0, 0]);
        albania.scalars.wage_scaling_divisor = 0;
        albania.scalars.weekly_player_wages = (-WAGES).cast_unsigned();
        money.charge_week(&mut albania);
        assert_eq!(albania.scalars.new_balance, 0);
        // The balance at most its most.
        let mut rich = career(0);
        rich.scalars.new_balance = MOST_BALANCE - 1;
        money.charge_week(&mut rich);
        assert_eq!(rich.scalars.new_balance, MOST_BALANCE);
        // Outside a career: nothing.
        let mut season = career(0);
        WorldFinance::of(&world, false)
            .expect("its money")
            .charge_week(&mut season);
        assert_eq!(season, career(0));
    }

    #[test]
    fn the_statement_s_tv_row_is_the_period_s_or_what_balances_it() {
        let world = world();
        let mut money = WorldFinance::of(&world, true).expect("its money");
        let mut state = career(0);
        state.scalars.old_balance = WAGES;
        state.scalars.new_balance = WAGES * 3;
        assert_eq!(
            money.period_tv(&state, WAGES),
            Some(WAGES),
            "begun before a load"
        );
        money.start_period(&mut state);
        assert_eq!(money.period_tv(&state, WAGES), Some(0));
        money.charge_week(&mut state);
        assert_eq!(
            money.period_tv(&state, WAGES),
            Some(state.world.money.tv_period)
        );
        let season = WorldFinance::of(&world, false).expect("its money");
        assert_eq!(season.period_tv(&state, WAGES), None);
    }

    #[test]
    fn a_career_s_gates_saturate_and_count() {
        let world = world();
        let mut money = WorldFinance::of(&world, true).expect("its money");
        assert!(money.gate_saturates());
        let mut state = career(0);
        money.count_gate(&mut state, WAGES);
        assert_eq!(state.world.money.fair_play.income, WAGES);
        let mut season = WorldFinance::of(&world, false).expect("its money");
        assert!(!season.gate_saturates());
        season.count_gate(&mut state, WAGES);
        assert_eq!(state.world.money.fair_play.income, WAGES, "not counted");
    }

    #[test]
    fn a_wage_bill_stops_at_the_most_money() {
        let bill = |wages: i32, charges: u16| {
            let scalars = CareerScalars {
                weekly_player_wages: wages.cast_unsigned(),
                ..CareerScalars::default()
            };
            WorldFinance::wage_bill(&scalars, charges)
        };
        assert_eq!(bill(WAGES, CHARGES), WAGES * i32::from(CHARGES));
        assert_eq!(bill(i32::MAX / 2, CHARGES), i32::MAX);
        assert_eq!(bill(-WAGES, CHARGES), 0, "no wages below none");
    }

    #[test]
    fn a_wage_bill_over_its_limit_is_fined_half_the_excess() {
        /// Last season's income past its sponsorship: the limit 40% of 1,000,000.
        const INCOME: i32 = 1_000_000;
        /// A charge's wages: a bill of 500,480 over 40 charges, 100,480 past the limit.
        const WEEKLY: i32 = 12_512;
        let world = world();
        let money = WorldFinance::of(&world, true).expect("its money");
        let mut state = career(0);
        state.scalars.weekly_player_wages = WEEKLY.cast_unsigned();
        state.scalars.staying_in_old_club = 1;
        state.world.money.fair_play = FairPlay::new_career(true);
        state.world.money.fair_play.income = INCOME;
        // The season's charges none kept: the new season's.
        money.season_start_before(&mut state);
        let bill = WEEKLY * i32::from(CHARGES);
        assert_eq!(state.world.money.wages_end, bill);
        let fine = money.season_start_after(&mut state);
        let excess = bill - INCOME / PERCENT.cast_signed() * LIMIT;
        let expected = excess / FINE_SHARE / FINE_ROUNDING * FINE_ROUNDING;
        assert_eq!(fine, Some(expected));
        assert_eq!(state.scalars.new_balance, -expected);
        let fair_play = state.world.money.fair_play;
        assert_eq!(fair_play.last_income, INCOME);
        assert_eq!((fair_play.blocked, fair_play.fine), (Switch::ON, expected));
        assert_eq!((fair_play.income, fair_play.charges), (0, CHARGES));
        assert!(money.purchases_blocked(&state));
        assert_eq!(money.ratio_text(&state), "WAGES/INCOME 50% (MAX 40%)");
        // The wages cut under the limit: purchases open again.
        state.scalars.weekly_player_wages = 0;
        assert!(!money.purchases_blocked(&state));
        assert_eq!(money.ratio_text(&state), "WAGES/INCOME 0% (MAX 40%)");
    }

    #[test]
    fn a_new_club_an_older_save_or_the_rule_off_is_not_fined() {
        let world = world();
        let money = WorldFinance::of(&world, true).expect("its money");
        let over = |state: &mut CareerState| {
            state.scalars.weekly_player_wages = i32::MAX.cast_unsigned();
            state.world.money.fair_play.income = WAGES;
            money.season_start_before(state);
            money.season_start_after(state)
        };
        let mut new_club = career(0);
        new_club.world.money.fair_play = FairPlay::new_career(true);
        new_club.scalars.staying_in_old_club = u16::MAX;
        assert_eq!(over(&mut new_club), None);
        assert_eq!(new_club.world.money.fair_play.last_income, 0);
        let mut older = career(0);
        older.scalars.staying_in_old_club = 1;
        assert_eq!(over(&mut older), None, "not valid");
        assert_eq!(older.world.money.fair_play.valid, Switch::ON, "from now");
        let mut off = career(0);
        off.scalars.staying_in_old_club = 1;
        off.world.money.fair_play = FairPlay::new_career(false);
        assert_eq!(over(&mut off), None);
        assert_eq!(
            off.world.money.fair_play.last_income, WAGES,
            "still counted"
        );
        assert!(!money.purchases_blocked(&off));
        // The wage bill saturates; past 9 times the income the ratio shows 999%.
        assert_eq!(off.world.money.wages_end, i32::MAX);
        assert_eq!(money.ratio_text(&off), "WAGES/INCOME 999% (MAX 40%)");
        assert_eq!(money.ratio_text(&career(0)), "WAGES/INCOME -- (MAX 40%)");
        let mut season = career(0);
        let outside = WorldFinance::of(&world, false).expect("its money");
        outside.season_start_before(&mut season);
        assert_eq!(outside.season_start_after(&mut season), None);
        assert_eq!(season, career(0));
    }

    #[test]
    fn a_wage_bill_at_its_limit_is_not_fined() {
        /// Last season's income past its sponsorship: the limit 40% of 1,000,000.
        const INCOME: i32 = 1_000_000;
        /// A charge's wages: a bill of 400,000 over 40 charges, the limit itself.
        const WEEKLY: u32 = 10_000;
        let world = world();
        let money = WorldFinance::of(&world, true).expect("its money");
        let mut state = career(0);
        state.scalars.weekly_player_wages = WEEKLY;
        state.scalars.staying_in_old_club = 1;
        state.world.money.fair_play = FairPlay::new_career(true);
        state.world.money.fair_play.income = INCOME;
        money.season_start_before(&mut state);
        assert_eq!(money.season_start_after(&mut state), None);
        assert_eq!(state.world.money.fair_play.blocked, Switch::OFF);
        assert!(!money.purchases_blocked(&state));
        assert_eq!(money.ratio_text(&state), "WAGES/INCOME 40% (MAX 40%)");
        // Sanctioned, the bill at the limit: still open.
        state.world.money.fair_play.blocked = Switch::ON;
        assert!(!money.purchases_blocked(&state));
    }

    #[test]
    fn a_saturated_bill_over_a_save_s_negative_income_is_blocked() {
        let world = world();
        let money = WorldFinance::of(&world, true).expect("its money");
        let mut state = career(0);
        state.scalars.weekly_player_wages = i32::MAX.cast_unsigned();
        state.world.money.fair_play = FairPlay {
            on: Switch::ON,
            blocked: Switch::ON,
            last_income: i32::MIN,
            ..FairPlay::default()
        };
        // The bill less the limit would pass 32 bits: compared, it is over.
        assert!(
            money
                .over_by(&state.world.money.fair_play, i32::MAX)
                .is_negative()
        );
        assert!(money.purchases_blocked(&state));
    }

    #[test]
    fn a_large_income_s_ratio_is_halved_to_stay_in_32_bits() {
        /// Last season's income halved five times (past 40,000,000); unhalved, the ratio's
        /// remainder times 10 would pass 32 bits.
        const INCOME: i32 = 1_073_741_825;
        let world = world();
        let money = WorldFinance::of(&world, true).expect("its money");
        let mut state = career(0);
        state.scalars.weekly_player_wages = i32::MAX.cast_unsigned();
        state.world.money.fair_play.last_income = INCOME;
        // The bill saturates; both halved: 67,108,863 of 33,554,432.
        assert_eq!(money.ratio_text(&state), "WAGES/INCOME 199% (MAX 40%)");
    }

    /// The coefficients' world: England's and Albania's associations, league phases.
    fn seeds() -> UefaSeeds {
        let association = |country: TeamFileNumber, points: u32| SeedAssociation {
            country,
            seasons: [points; SEASONS],
        };
        UefaSeeds {
            associations: vec![association(ENGLAND, 2), association(ALBANIA, 1)],
            clubs: Vec::new(),
            cup_only: ALBANIA,
        }
    }

    /// The league phase's 36 clubs: England's first `english`, the rest Albania's.
    fn teams(english: u8) -> [u16; CLUBS] {
        std::array::from_fn(|at| {
            let ordinal = u8::try_from(at).expect("36");
            let file = if ordinal < english { ENGLAND } else { ALBANIA };
            u16::from_be_bytes([file.0, ordinal])
        })
    }

    /// `euros` in the game's money, to thousands.
    fn money(euros: u32) -> i32 {
        to_thousands(euros / EUROS_PER_UNIT).cast_signed()
    }

    #[test]
    fn a_league_phase_pays_its_participation_once_and_each_result() {
        let world = world();
        let (finance, seeds) = (finance(), seeds());
        let coefficients = Coefficients::new();
        let prizes = Prizes {
            finance: &finance,
            world: CoefWorld {
                seeds: Some(&seeds),
                phases: true,
                numbering: world.team_numbering(),
            },
            coefficients: &coefficients,
            career: true,
        };
        let mut paid = PrizeState::new_career(true);
        let mut state = career(0);
        let teams = teams(1);
        let line = Line {
            played: 1,
            won: 1,
            ..Line::default()
        };
        let result = |line: Line, won: bool, drawn: bool| CareerResult {
            competition: 0,
            row: 0,
            line,
            won,
            drawn,
            teams: &teams,
        };
        prizes.result((&mut paid, &mut state.scalars), &result(line, true, false));
        // The club alone England's, the biggest market and best by coefficient: first of 36 in
        // both pillars.
        let clubs = u32::try_from(CLUBS).expect("36");
        let value = to_thousands(
            CUP.value_shares[0] / EUROS_PER_UNIT * clubs
                + CUP.value_shares[1] / EUROS_PER_UNIT * clubs,
        )
        .cast_signed();
        let first = money(CUP.participation) + value + money(CUP.win);
        assert_eq!(state.scalars.competition_bonuses, first);
        assert_eq!(state.scalars.new_balance, first);
        assert_eq!(
            (paid.flags, paid.wins, paid.season),
            (PrizeState::PARTICIPATION, 1, SEASON + 1)
        );
        // A draw next: the draw alone.
        let drawn = Line {
            played: 2,
            drawn: 1,
            ..line
        };
        prizes.result((&mut paid, &mut state.scalars), &result(drawn, false, true));
        assert_eq!(state.scalars.competition_bonuses, first + money(CUP.draw));
        // Another cup's or a row past the 36: nothing.
        let before = (paid, state.scalars.clone());
        let mut other = result(drawn, false, true);
        other.competition = 1;
        prizes.result((&mut paid, &mut state.scalars), &other);
        other.competition = 0;
        other.row = CLUBS;
        prizes.result((&mut paid, &mut state.scalars), &other);
        assert_eq!((paid, state.scalars.clone()), before);
        assert!(prizes.on(&paid) && prizes.shown());
        assert!(prizes.show_row((&paid, &state.scalars)));
        assert!(
            !prizes.show_row((&paid, &career(0).scalars)),
            "no bonuses, no row"
        );
        assert!(prizes.skip_season_start_term(&paid, 2));
        assert!(!prizes.skip_season_start_term(&paid, 3));
        assert!(prizes.skip_season_start_term(&paid, 6));
        assert!(!prizes.on(&PrizeState::new_career(false)));
    }

    #[test]
    fn an_older_save_counts_what_its_club_reached_as_paid() {
        let world = world();
        let (finance, seeds) = (finance(), seeds());
        let coefficients = Coefficients::new();
        let prizes = Prizes {
            finance: &finance,
            world: CoefWorld {
                seeds: Some(&seeds),
                phases: true,
                numbering: world.team_numbering(),
            },
            coefficients: &coefficients,
            career: true,
        };
        let mut paid = PrizeState::default();
        let mut state = career(0);
        let teams = teams(1);
        let line = Line {
            played: 3,
            won: 2,
            drawn: 1,
            ..Line::default()
        };
        let result = CareerResult {
            competition: 0,
            row: 0,
            line,
            won: true,
            drawn: false,
            teams: &teams,
        };
        prizes.result((&mut paid, &mut state.scalars), &result);
        assert_eq!(
            state.scalars.competition_bonuses,
            money(CUP.win),
            "this win alone"
        );
        assert_eq!(paid.ok, Switch::ON);
    }

    #[test]
    fn the_ranking_the_stages_and_the_cup_are_paid_once() {
        let world = world();
        let (finance, seeds) = (finance(), seeds());
        let coefficients = Coefficients::new();
        let prizes = Prizes {
            finance: &finance,
            world: CoefWorld {
                seeds: Some(&seeds),
                phases: true,
                numbering: world.team_numbering(),
            },
            coefficients: &coefficients,
            career: true,
        };
        let mut paid = PrizeState::new_career(true);
        let mut state = career(0);
        // Ninth of the 36: 28 shares and places 9 to 16's.
        let mut order = teams(0);
        order[8] = CLUB;
        prizes.phase_end((&mut paid, &mut state.scalars), 0, &order);
        let shares = u32::try_from(CLUBS - 8).expect("28");
        let ranking = to_thousands((CUP.ranking_share / EUROS_PER_UNIT) * shares).cast_signed()
            + money(CUP.top_16);
        assert_eq!(state.scalars.competition_bonuses, ranking);
        prizes.phase_end((&mut paid, &mut state.scalars), 0, &order);
        assert_eq!(state.scalars.competition_bonuses, ranking, "once");
        // The round of 16 (stage 2 of 16 clubs), then the play-offs too late.
        let mut sixteen = vec![CLUB];
        sixteen.resize(ROUND_OF_16, 0);
        prizes.stage((&mut paid, &mut state.scalars), (0, 2), &sixteen);
        let staged = ranking + money(CUP.round_of_16);
        assert_eq!(state.scalars.competition_bonuses, staged);
        prizes.stage((&mut paid, &mut state.scalars), (0, PLAY_OFFS), &sixteen);
        prizes.stage((&mut paid, &mut state.scalars), (0, 2), &sixteen);
        // A stage of no prize's clubs, or one the club is not in: nothing.
        prizes.stage((&mut paid, &mut state.scalars), (0, 3), &[CLUB; 3]);
        prizes.stage(
            (&mut paid, &mut state.scalars),
            (0, 3),
            &[0; QUARTER_FINALS],
        );
        assert_eq!(state.scalars.competition_bonuses, staged);
        prizes.stage((&mut paid, &mut state.scalars), (0, LAST_STAGE), &[CLUB, 0]);
        let finalist = staged + money(CUP.final_reached);
        assert_eq!(state.scalars.competition_bonuses, finalist);
        prizes.cup_won((&mut paid, &mut state.scalars), 0, CLUB);
        prizes.cup_won((&mut paid, &mut state.scalars), 0, CLUB);
        prizes.cup_won((&mut paid, &mut state.scalars), 0, 0);
        assert_eq!(
            state.scalars.competition_bonuses,
            finalist + money(CUP.winner)
        );
        assert_eq!(paid.flags, PrizeState::RANKED | PrizeState::WON);
        // Next season's state starts again.
        state.scalars.season_playing += 1;
        prizes.cup_won((&mut paid, &mut state.scalars), 0, CLUB);
        assert_eq!(paid.season, SEASON + 2);
        assert_eq!(paid.flags, PrizeState::WON);
    }

    #[test]
    fn a_market_past_the_biggest_is_its_association_s_rank() {
        let world = world();
        let seeds = seeds();
        let finance = finance();
        let mut coefficients = Coefficients::new();
        coefficients.seasons[0][usize::from(ALBANIA.0)] = 1;
        let prizes = Prizes {
            finance: &finance,
            world: CoefWorld {
                seeds: Some(&seeds),
                phases: true,
                numbering: world.team_numbering(),
            },
            coefficients: &coefficients,
            career: true,
        };
        assert_eq!(prizes.market(CLUB), 0, "the biggest");
        let albanian = u16::from_be_bytes([ALBANIA.0, 0]);
        // Albania's 1 better than England's 0: first of the rest.
        assert_eq!(prizes.market(albanian), 1);
        assert_eq!(prizes.association_rank(ENGLAND.0), 1);
        assert_eq!(prizes.association_rank(1), NO_RANK, "no association");
        let none = Prizes {
            world: CoefWorld {
                seeds: None,
                ..prizes.world
            },
            ..prizes
        };
        assert_eq!(none.association_rank(ALBANIA.0), NO_RANK);
        assert!(!none.on(&PrizeState::new_career(true)));
    }
}
