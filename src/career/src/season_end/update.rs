//! The season's update at its end (docs/PLAN.md M7 #8i3b; upstream src/career_season.c
//! `Career_AdvanceToNextSeason_UpdateCompetitions`): the divisions' scratch loaded, the European
//! cups' and the Copa's qualifications set up and the selection parked; a national coach's
//! finals' qualifiers, the European cups' slots (their holders' finishes told) and the Copa's;
//! the transfer market's pool emptied, then each country's season ended (a club coach's own
//! first), its clubs qualifying for the European cups and the Copa; the pool's entrants checked,
//! the European cups' entrants drawn, the selection back, the entrants checked again, the
//! promotion or the relegation stored.
//!
//! What the season update reads of the world is its data ([`SeasonUpdate`]: World 1996-97's
//! `rules/season.json`). A world playing league phases qualifies for them by its qualifying
//! rounds, the components' (`SeasonEndComponents::uefa_country`, `uefa_fill`, `uefa_post`:
//! upstream's `lp` branch): each European country seen, the rounds' entrants listed before the
//! check of the pool, the title holders joining after it (none drawn), 36 entrants a cup, the
//! career club's possible opponents' records into the pool at the end. A classic world's
//! knockouts (`rules/european_knockouts.json`: upstream's `ko` branch) qualify each European
//! country's clubs by its places, the holders each joining its own cup after the check of the
//! pool (none drawn), each cup's entrants its record's teams. Every country's records go to a
//! world's other confederations' cups first (`SeasonEndComponents::continental_country`), their
//! next editions after the last country (`continental_season_end`).

use openswos_common::{BugFixes, TeamFileNumber};
use openswos_competitions_json_resource::Continent;
use openswos_rng::Rng;

use super::copa::{CopaQualification, CopaWorld, expected_entrants, update_copa};
use super::country::{
    CountryEnd, EndRecords, Finished, FinishedKind, Own, SeasonEndComponents, SeasonEndError,
    end_country,
};
use super::europe::{EuropeanSlot, update_european_cup};
use super::national::{Finals, NationalEnd, Qualifier, update_championship, update_world_cup};
use crate::auto_advance::{Running, Show};
use crate::europe::{CUPS, EuropeWorld, EuropeanSeeds, prepare_qualification};
use crate::european_entries::{
    Entrants, EntrantsWorld, append_to_pool, draw_holders, enter_holders, enter_own_holders,
    enter_qualified, qualify_country, qualify_knockouts,
};
use crate::from_record::{CareerLoads, RecordPlay};
use crate::match_stats::Game;
use crate::national_cycles::NationalCycles;
use crate::season_record::store_promotion;
use crate::season_scratch::Scratch;
use crate::state::{CareerState, NONE};
use crate::team_file::TeamFiles;
use openswos_competition::running::RunningCompetition;
use openswos_competition::start::Pitch;
use openswos_competition::tournament::TournamentState;
use openswos_world::{CompetitionRef, World};

/// Upstream's halt for a transfer market's pool of other than the European cups' entrants and
/// the Copa's before the draw (`0x8999`); for entrants or a pool other than due after it
/// (`0x8998`).
const POOL_BEFORE_DRAW: u16 = 0x8999;

/// See [`POOL_BEFORE_DRAW`].
const ENTRANTS_AFTER_DRAW: u16 = 0x8998;

/// A league phase's entrants after the draw, each cup's (upstream's `lp ? 36`).
const PHASE_ENTRANTS: u16 = 36;

/// The league phases' entrants in the pool after the draw (upstream's `lp ? 108`).
const PHASES_ENTRANTS: u16 = 108;

/// The career's competitions in play this season, played in its slots (upstream's
/// `_currentCompetitionPtr`… its slots' competitions): a club coach's own country's ([`Own`]),
/// the career contest a national coach's primary slot plays (a qualifier's copy), the contest
/// the European cups' slot plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InPlay {
    /// A club coach's own country's competitions in play.
    pub country: Own,
    /// The career contest the primary slot plays, a national coach's.
    pub primary: Option<usize>,
    /// The contest the European cups' slot plays (`_quaternaryCompetitionPtr`).
    pub quaternary: Option<Quaternary>,
}

/// The contest the European cups' slot plays (`_quaternaryCompetitionPtr`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quaternary {
    /// A career contest's copy (a European cup's, the Copa's).
    Contest(usize),
    /// A contest a world's component built (a qualifying tie): none of the career's copies.
    Built,
}

/// What the season update reads: the world, which team files are national teams' (upstream
/// 0x50 to 0x55), the pitch its competitions play on, the career's competitions in play.
pub struct SeasonUpdate<'a, N> {
    /// The world.
    pub world: &'a World,
    /// Whether a team file is a national teams'.
    pub national: N,
    /// The pitch.
    pub pitch: Pitch,
    /// The career's competitions in play.
    pub in_play: InPlay,
    /// The world's own national competitions' cycles (none: the finals' qualifiers').
    pub cycles: Option<NationalCycles<'a>>,
    /// The original's bugs fixed.
    pub fixes: BugFixes,
}

/// What the season update keeps between seasons: the European cups' seed groups (their order
/// the draws'), the qualified teams' caches.
pub struct UpdateRecords<'a> {
    /// The European cups' seed groups.
    pub seeds: &'a mut EuropeanSeeds,
    /// The qualified teams' caches.
    pub entrants: &'a mut Entrants,
}

/// The entrants a European cup's competition takes: a cup's teams, a tournament's first stage's
/// (none of another).
fn entrants_of(world: &World, competition: CompetitionRef) -> u16 {
    match competition {
        CompetitionRef::Cup(cup) => u16::from(world.cup(cup).record.teams.byte()),
        CompetitionRef::Tournament(tournament) => world
            .tournament(tournament)
            .record
            .rounds
            .first()
            .map_or(0, |round| u16::from(round.team_count.byte())),
        CompetitionRef::League(_) | CompetitionRef::Playoff(_) => 0,
    }
}

/// The career contest of competition `id`, else no record.
fn contest_of(
    world: &World,
    id: &openswos_competitions_json_resource::SymbolId,
) -> Result<usize, SeasonEndError> {
    world.career_contest(id).ok_or(SeasonEndError::Record)
}

/// The qualifiers of a finals' rules, each its career contest.
fn qualifiers_of(
    world: &World,
    rules: &openswos_world_rules_resource::FinalsQualifying,
) -> Result<(usize, Vec<Qualifier>), SeasonEndError> {
    let qualifiers = rules
        .qualifiers
        .iter()
        .map(|qualifier| {
            Ok(Qualifier {
                contest: contest_of(world, &qualifier.competition)?,
                places: qualifier.places,
                counted: qualifier.counted.map(usize::from),
            })
        })
        .collect::<Result<_, SeasonEndError>>()?;
    Ok((contest_of(world, &rules.finals)?, qualifiers))
}

/// The season's update at its end (`Career_AdvanceToNextSeason_UpdateCompetitions`): its
/// steps in upstream's order (see the module's), the season update running from the selection
/// parked to its draw; the scratch of the season's moves returned (the next season's start saves
/// it).
///
/// # Errors
///
/// [`SeasonEndError`]'s, [`SeasonEndError::Halt`] for upstream's checks of the pool and the
/// entrants: the state is left part changed, as upstream's halts leave it.
#[allow(clippy::too_many_lines)]
pub fn update_season<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads, N: Fn(u8) -> bool>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    (update, records): (&SeasonUpdate<'_, N>, UpdateRecords<'_>),
    (play, results, components): (
        &mut RecordPlay<'_, F, S>,
        &mut R,
        &mut dyn SeasonEndComponents,
    ),
    (running, game): (Running, Game),
    show: Show<'_>,
    rng: &mut Rng,
) -> Result<Scratch, SeasonEndError> {
    let world = update.world;
    let end = world.season_end();
    let european = end.european.as_ref().ok_or(SeasonEndError::Record)?;
    let [champions, winners, uefa] = european.cups.as_slice() else {
        return Err(SeasonEndError::Record);
    };
    let cups = [
        contest_of(world, champions)?,
        contest_of(world, winners)?,
        contest_of(world, uefa)?,
    ];
    let mut cup_contests = [0; CUPS];
    let mut competitions = Vec::with_capacity(CUPS);
    for (byte, &contest) in cup_contests.iter_mut().zip(&cups) {
        *byte = u8::try_from(contest).map_err(|_| SeasonEndError::Record)?;
        competitions.push(
            world
                .career()
                .get(contest)
                .and_then(|contest| contest.competition)
                .ok_or(SeasonEndError::Record)?,
        );
    }
    let mut due = [0; CUPS];
    for (count, &competition) in due.iter_mut().zip(&competitions) {
        *count = entrants_of(world, competition);
    }
    let pooled: u16 = due.iter().sum();
    let is_european =
        |country: u8| world.continent(TeamFileNumber(country)) == Some(Continent::Europe);
    let numbering = world.team_numbering();
    let copa_countries: Vec<u8> = world
        .copa()
        .map(|(_, copa)| copa.countries.iter().map(|country| country.0).collect())
        .unwrap_or_default();
    let copa = CopaWorld {
        contest: world.copa().map(|(contest, _)| contest),
        countries: &copa_countries,
        expected: world.copa().map_or(0, |(_, copa)| copa.entrants),
    };
    let UpdateRecords { seeds, entrants } = records;

    let mut scratch = Scratch::load(state);
    state.scalars.play_promoted_animation = 0;
    state.scalars.play_relegated_animation = 0;
    let mut qualification = prepare_qualification(
        state,
        seeds,
        &EuropeWorld {
            national: &update.national,
            european: is_european,
            numbering,
        },
        rng,
    );
    let mut copa_qualification = CopaQualification::prepare(&copa);
    state.park_selected();
    let updating = Running {
        season_update: true,
        ..running
    };

    let in_play = update.in_play;
    let national = state.scalars.is_national_selector != 0;
    let phases = world.league_phases().plays_any();
    let knockouts = world.european_knockouts();
    if national {
        let championship = end
            .championship
            .as_ref()
            .map(|rules| qualifiers_of(world, rules))
            .transpose()?;
        let world_cup = end
            .world_cup
            .as_ref()
            .map(|rules| qualifiers_of(world, rules))
            .transpose()?;
        let none = (0, Vec::new());
        let (championship_contest, championship_qualifiers) =
            championship.as_ref().unwrap_or(&none);
        let (world_cup_contest, world_cup_qualifiers) = world_cup.as_ref().unwrap_or(&none);
        let finals = NationalEnd {
            world,
            championship: Finals {
                contest: *championship_contest,
                qualifiers: championship_qualifiers,
            },
            world_cup: Finals {
                contest: *world_cup_contest,
                qualifiers: world_cup_qualifiers,
            },
            pitch: update.pitch,
            own: in_play.primary,
            cycles: update.cycles,
            national: &update.national,
        };
        let [file, _] = state.scalars.sel_team_number.to_be_bytes();
        let plays_championship = end
            .championship
            .as_ref()
            .is_some_and(|rules| rules.file.is_none_or(|own| own.0 == file));
        if plays_championship {
            update_championship(
                state,
                (&mut *competition, &mut *tournament),
                &finals,
                (&mut *play, &mut *results),
                (updating, game),
                &mut *show,
                rng,
            )?;
        }
        if end.world_cup.is_some() {
            update_world_cup(
                state,
                (&mut *competition, &mut *tournament),
                &finals,
                (&mut *play, &mut *results),
                (updating, game),
                &mut *show,
                rng,
            )?;
        }
    }

    for (cup, &contest) in cups.iter().enumerate() {
        let slot = EuropeanSlot {
            world,
            contest,
            cup,
            pitch: update.pitch,
            own: in_play.quaternary == Some(Quaternary::Contest(contest)),
        };
        update_european_cup(
            state,
            (&mut *competition, &mut *tournament),
            (&slot, &mut *entrants),
            (&mut *play, &mut *results),
            (updating, game),
            &mut *show,
            rng,
        )?;
    }
    let holders = state.world.title_holders;
    for (&holder, &competition) in holders.iter().zip(&competitions) {
        if holder != NONE {
            components.competition_finished(Finished {
                comp_id: world.header(competition).comp_id.byte(),
                kind: FinishedKind::Continental,
                division: 0,
                winner: holder,
            });
        }
    }
    components.holders_ended(state, holders);
    let own_copa = copa
        .contest
        .is_some_and(|contest| in_play.quaternary == Some(Quaternary::Contest(contest)));
    update_copa(
        state,
        (&mut *competition, &mut *tournament),
        (world, &copa, update.pitch, own_copa),
        (&mut *play, &mut *results),
        (updating, game),
        &mut *show,
        rng,
    )?;

    state.scalars.tmd_team_count = 0;
    let entrants_world = EntrantsWorld {
        european: is_european,
        numbering,
        cups: cup_contests,
    };
    let [club_file, _] = state.scalars.sel_team_number.to_be_bytes();
    let own_country = numbering.file_country(TeamFileNumber(club_file));
    let mut countries: Vec<(TeamFileNumber, Own)> = Vec::new();
    if !national && end.own_country_first {
        countries.push((own_country, in_play.country));
    }
    for &country in &end.countries {
        if !national && end.own_country_first && country == own_country {
            continue;
        }
        let own = if !national && country == own_country {
            in_play.country
        } else {
            Own::default()
        };
        countries.push((country, own));
    }
    for (country, own) in countries {
        let country_end = CountryEnd {
            world,
            country,
            pitch: update.pitch,
            own,
            fixes: update.fixes,
        };
        end_country(
            state,
            (&mut *competition, &mut *tournament),
            (
                &country_end,
                EndRecords {
                    entrants: &mut *entrants,
                    scratch: &mut scratch,
                },
            ),
            (&mut *play, &mut *results, &mut *components),
            (updating, game),
            &mut *show,
            rng,
        )?;
        components.continental_country(state, &entrants.records);
        if phases {
            if is_european(country.0) {
                let holders = state.world.title_holders;
                components.uefa_country(state, &entrants.records, holders)?;
            }
        } else if knockouts.is_some() {
            let places = world
                .knockout_places(country)
                .filter(|_| is_european(country.0));
            if let Some(places) = places {
                qualify_knockouts(
                    state,
                    (&mut qualification, &*entrants),
                    (places, competition.num_teams()),
                    cup_contests,
                )?;
            }
        } else {
            qualify_country(
                state,
                (&mut qualification, &mut *entrants),
                country.0,
                &entrants_world,
            )?;
        }
        copa_qualification.process(state, (&copa, &*entrants), country.0)?;
    }
    let filled = if phases {
        let club = (!national).then_some(state.scalars.sel_team_number);
        let holders = state.world.title_holders;
        let filled = components.uefa_fill(state, holders, club)?;
        enter_qualified(state, &mut qualification, cup_contests, &filled.entrants)?;
        Some(filled)
    } else {
        None
    };
    components.continental_season_end(state, entrants);

    let copa_entrants = copa_qualification.qualified();
    let (before, due, after) = match (&filled, knockouts) {
        (Some(filled), _) => (
            u16::try_from(filled.entrants.len()).map_err(|_| SeasonEndError::Past)?,
            [PHASE_ENTRANTS; CUPS],
            PHASES_ENTRANTS,
        ),
        (None, Some(knockouts)) => {
            let places = knockouts
                .places
                .iter()
                .flat_map(|entry| entry.places)
                .fold(0_u16, |sum, places| sum.wrapping_add(u16::from(places)));
            let holders = state
                .world
                .title_holders
                .iter()
                .fold(0_u16, |sum, &holder| sum + u16::from(holder != NONE));
            (places, due, places.wrapping_add(holders))
        }
        (None, None) => (pooled, due, pooled),
    };
    if state.scalars.tmd_team_count != before.wrapping_add(copa_entrants) {
        return Err(SeasonEndError::Halt(POOL_BEFORE_DRAW));
    }
    match &filled {
        Some(filled) => enter_holders(
            state,
            (&mut qualification, &*entrants),
            cup_contests,
            filled.keeps_conference_holder,
        )?,
        None if knockouts.is_some() => {
            enter_own_holders(state, (&mut qualification, &*entrants), cup_contests)?;
        }
        None => draw_holders(state, (&qualification, &*entrants), &entrants_world, rng)?,
    }
    state.restore_selected()?;
    let drawn = qualification.qualified == due
        && copa_entrants == expected_entrants(&copa)
        && state.scalars.tmd_team_count == after.wrapping_add(copa_entrants);
    if !drawn {
        return Err(SeasonEndError::Halt(ENTRANTS_AFTER_DRAW));
    }
    store_promotion(state)?;
    components.cups_season_ended(state);
    if phases {
        for record in components.uefa_post(state) {
            append_to_pool(state, &record)?;
        }
    }
    Ok(scratch)
}

#[cfg(test)]
mod tests {
    use openswos_competitions_json_resource::SymbolId;
    use openswos_world_rules_resource::{FinalsQualifier, FinalsQualifying};

    use super::*;
    use openswos_world::fixture::package;

    /// The small world.
    fn world() -> World {
        World::from_package(&package()).expect("a valid world")
    }

    /// An id of the small world's.
    fn id(name: &str) -> SymbolId {
        SymbolId(name.to_owned())
    }

    #[test]
    fn a_european_cup_takes_its_cup_s_teams_or_its_first_stage_s() {
        let world = world();
        let cup = world.competition(&id("_cupWinnersCup")).expect("a cup");
        let tournament = world.competition(&id("_euroCup")).expect("a tournament");
        let league = world.competition(&id("_albanianLeague")).expect("a league");
        assert_eq!(entrants_of(&world, cup), 2);
        assert_eq!(entrants_of(&world, tournament), 2);
        assert_eq!(entrants_of(&world, league), 0);
    }

    #[test]
    fn a_finals_qualifiers_are_their_career_contests() {
        let world = world();
        let rules = FinalsQualifying {
            file: None,
            finals: id("_euroCup"),
            qualifiers: vec![FinalsQualifier {
                competition: id("_friendly"),
                places: 2,
                counted: Some(1),
            }],
        };
        let (finals, qualifiers) = qualifiers_of(&world, &rules).expect("resolved");
        assert_eq!(finals, 0);
        assert_eq!(
            qualifiers,
            [Qualifier {
                contest: 1,
                places: 2,
                counted: Some(1),
            }]
        );
        let unknown = FinalsQualifying {
            finals: id("_albanianCup"),
            ..rules
        };
        assert_eq!(
            qualifiers_of(&world, &unknown).err(),
            Some(SeasonEndError::Record)
        );
    }
}
