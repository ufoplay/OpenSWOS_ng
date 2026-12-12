//! src/diy_competition.c's league play over `_diyCompetitionStart`: the next fixture, the
//! progress, a match's result recorded, the qualifiers, the season's moves; the teams named
//! and numbered in `_selectedTeams` and `_careerTeam`.

use super::bindings::diy_competition_c::{self as diy, TeamFileEx};
use super::bindings::{swos_amiga_data_imports_c as data, swos_data_bulk_imports_c as bulk};
use super::draw::loaded;
use super::league::image;
use super::running::IMAGE_LEN;
use super::stubs;
use super::tournament::{STATE_LEN, read, write};

/// The bytes of a slot (`sizeof(CompetitionSlotBuffer)`).
pub(crate) const SLOT_BYTES: usize = STATE_LEN + IMAGE_LEN;

/// The bytes of a team record (`TeamFileEx`).
pub(crate) const RECORD_LEN: usize = 684;
use crate::play::{MovesCounted, ResultSetup, Teams, team_word};

/// The bytes of a standings row: a team's record is its row's offset.
const ROW_BYTES: usize = 18;

/// The bytes of a team's name field (`TeamFile.teamName`).
const NAME_BYTES: usize = 17;

/// The elements of the array `_array` points at.
pub(super) fn len_of<T, const N: usize>(_array: *const [T; N]) -> usize {
    N
}

/// `image` written into `_diyCompetitionStart`.
pub(super) fn write_competition(image: &[u8; IMAGE_LEN]) {
    // SAFETY: a plain write of the struct's size to a global the lock's holder owns.
    unsafe {
        (&raw mut diy::_diyCompetitionStart)
            .cast::<u8>()
            .copy_from_nonoverlapping(image.as_ptr(), IMAGE_LEN);
    }
}

/// The address of standings row `row`'s team record (the competition's start, 18 bytes a row).
fn record_of(row: usize) -> *mut u8 {
    (&raw mut diy::_diyCompetitionStart)
        .cast::<u8>()
        .wrapping_add(row * ROW_BYTES)
}

/// The row of the team record at `address`.
pub(super) fn row_of(address: *const u8) -> usize {
    let base = (&raw const diy::_diyCompetitionStart).cast::<u8>();
    (address.addr() - base.addr()) / ROW_BYTES
}

/// `team`'s name and global number set.
fn set_team(team: *mut TeamFileEx, name: &[u8], number: u16) {
    // SAFETY: plain writes to a team record of a global the lock's holder owns, the name
    // within its field, ended by a 0.
    unsafe {
        let field = (&raw mut (*team).team.teamName).cast::<u8>();
        field.write_bytes(0, NAME_BYTES);
        field.copy_from_nonoverlapping(name.as_ptr(), name.len().min(NAME_BYTES - 1));
        (*team).team.globalTeamNumber = number.cast_signed();
    }
}

/// `team`'s team word set to [`team_word`] of `number`.
fn set_word(team: *mut TeamFileEx, number: u16) {
    let [country, ordinal] = team_word(number).to_be_bytes();
    // SAFETY: plain writes to a team record of a global the lock's holder owns.
    unsafe {
        (*team).team.countryNumber = country;
        (*team).team.teamOrdinal = ordinal;
    }
}

/// The selected teams' records' team words set to `words`, in their order.
pub(crate) fn set_words(teams: &Teams, words: &[u16]) {
    for (ordinal, &word) in words.iter().enumerate().take(teams.selected.len()) {
        let [country, ordinal_byte] = word.to_be_bytes();
        let team = loaded(ordinal);
        // SAFETY: plain writes to a team record of a global the lock's holder owns.
        unsafe {
            (*team).team.countryNumber = country;
            (*team).team.teamOrdinal = ordinal_byte;
        }
    }
}

/// The teams' records' team words set ([`team_word`] of each one's number).
pub(crate) fn set_team_words(teams: &Teams) {
    for (ordinal, (_, number)) in teams.selected.iter().enumerate() {
        set_word(loaded(ordinal), *number);
    }
    set_word((&raw mut diy::_careerTeam).cast(), teams.career.1);
}

/// The teams' names and numbers set.
pub(crate) fn set_teams(teams: &Teams) {
    for (ordinal, (name, number)) in teams.selected.iter().enumerate() {
        set_team(loaded(ordinal), name, *number);
    }
    let (name, number) = &teams.career;
    set_team((&raw mut diy::_careerTeam).cast(), name, *number);
}

/// `DIY_GetCurrentFixtureTeamPtrs` of `image`, the teams `teams`: the image after, the two
/// sides' rows.
pub(crate) fn fixture(
    before: &[u8; IMAGE_LEN],
    teams: &Teams,
) -> (Box<[u8; IMAGE_LEN]>, (usize, usize)) {
    set_teams(teams);
    write_competition(before);
    // SAFETY: the function reads and writes the globals just set and upstream's round robins;
    // it writes the two pointers, read by value after it.
    let rows = unsafe {
        diy::DIY_GetCurrentFixtureTeamPtrs();
        (
            row_of(diy::_fixtureTeam1CompPtr),
            row_of(diy::_fixtureTeam2CompPtr),
        )
    };
    (image(), rows)
}

/// `DIY_AdvanceLeagueProgressAfterMatch` of `image` after rows `home` and `away`'s match.
pub(crate) fn advance(before: &[u8; IMAGE_LEN], home: usize, away: usize) -> Box<[u8; IMAGE_LEN]> {
    write_competition(before);
    // SAFETY: the two records are rows of the global just written.
    unsafe { diy::DIY_AdvanceLeagueProgressAfterMatch(record_of(home), record_of(away)) };
    image()
}

/// `DIY_PlayOrSimulateLeagueFixture` of `setup`, simulated (selector 0): its result cached, or
/// upstream's simulation armed.
pub(crate) fn play_result(setup: &ResultSetup) -> (Box<[u8; IMAGE_LEN]>, Box<[u8; STATE_LEN]>) {
    set_up_result(setup);
    // SAFETY: plain writes to globals the lock's holder owns: the cached result the match takes
    // (a signed word: 0 and up).
    unsafe {
        if let Some((home, away)) = setup.goals {
            data::_cachedViewResultTeam1Goals = [home];
            data::_cachedViewResultTeam2Goals = [away];
        }
    }
    if setup.goals.is_none() {
        super::sim_play::arm();
    }
    // SAFETY: the function reads and writes the globals just set; its externs are the compiled
    // data's and the stubs.
    let played = super::halting(|| unsafe {
        diy::DIY_PlayOrSimulateLeagueFixture(0, 0);
    });
    super::sim_play::disarm();
    played.expect("a league match does not halt");
    (image(), read())
}

/// The session of `setup` set: its teams, competition and tournament's state, no career game.
pub(crate) fn set_up_result(setup: &ResultSetup) {
    set_teams(&setup.teams);
    write_competition(&setup.competition);
    write(&setup.state);
    // SAFETY: plain writes to globals the stubs own.
    unsafe {
        stubs::_gameType = 0;
        stubs::_careerLoadedFlag = 0;
    }
}

/// `DIY_UpdateLeagueQualifiers` of `image`, the tournament's state `state`, the teams `teams`.
pub(crate) fn update_qualifiers(
    image_before: &[u8; IMAGE_LEN],
    state: &[u8; STATE_LEN],
    teams: &Teams,
) -> Box<[u8; IMAGE_LEN]> {
    set_teams(teams);
    write_competition(image_before);
    write(state);
    // SAFETY: the function reads and writes the globals just set.
    unsafe { diy::DIY_UpdateLeagueQualifiers() };
    image()
}

/// `DIY_UpdatePromotionRelegationScratchCounts` of `image`, the teams `teams`: each team's
/// change in the scratch, from 0, and the career club's flags.
pub(crate) fn season_moves(image_before: &[u8; IMAGE_LEN], teams: &Teams) -> MovesCounted {
    set_teams(teams);
    write_competition(image_before);
    let numbers: Vec<u16> = teams.selected.iter().map(|&(_, number)| number).collect();
    let career = teams.career.1;
    // SAFETY: plain writes and reads of globals the lock's holder owns, each number within the
    // scratch (`GLOBAL_TEAM_NUMBERS` bytes); the function reads the image just written.
    unsafe {
        let scratch = (&raw mut bulk::_diyLeagueScratchBuffer).cast::<u8>();
        let len = len_of(&raw const bulk::_diyLeagueScratchBuffer);
        for &number in numbers.iter().chain(std::iter::once(&career)) {
            assert!(usize::from(number) < len, "a number of the scratch");
            scratch.add(usize::from(number)).write(0);
        }
        stubs::_playPromotedAnimation = 0;
        stubs::_playRelegatedAnimation = 0;
        diy::DIY_UpdatePromotionRelegationScratchCounts();
        let change = |number: u16| scratch.add(usize::from(number)).read().cast_signed();
        MovesCounted {
            selected: numbers.iter().map(|&number| change(number)).collect(),
            career: change(career),
            promoted: stubs::_playPromotedAnimation != 0,
            relegated: stubs::_playRelegatedAnimation != 0,
        }
    }
}

/// Upstream's auto-advance of `setup`'s competition (`Career_AutoAdvanceLeagueFixtures`,
/// `Career_AutoAdvanceCupMatches`, `Career_AutoAdvanceCompetitionSlots`), its matches simulated
/// by upstream's simulation (as armed), the career a loaded one: the competition, the
/// tournament's state and the menus shown; or its halt.
pub(crate) fn auto_advance(
    setup: &crate::play::AdvanceSetup,
) -> Result<crate::play::Advanced, u16> {
    set_teams(&setup.teams);
    write_competition(&setup.competition);
    write(&setup.state);
    super::sim_play::arm();
    let menus = run_advance(setup.call, setup.running, setup.teams.selected.len())?;
    Ok((image(), read(), menus))
}

/// Upstream's auto-advance `call` of the competition, the state and the teams set (`selected`
/// of them), the simulation armed, what `running`: the menus shown; or its halt. The simulation
/// is disarmed and the flags cleared after.
pub(super) fn run_advance(
    call: crate::play::AdvanceCall,
    running: (bool, bool, bool, bool),
    selected: usize,
) -> Result<Vec<(u8, u16)>, u16> {
    use super::bindings::career_status_c as status;
    use crate::play::AdvanceCall;
    run_with(running, selected, || {
        // SAFETY: upstream's functions on the globals set; their externs the compiled data's
        // and the stubs.
        unsafe {
            match call {
                AdvanceCall::League => status::Career_AutoAdvanceLeagueFixtures(),
                AdvanceCall::Cup => status::Career_AutoAdvanceCupMatches(),
                AdvanceCall::Stages => status::Career_AutoAdvanceCompetitionSlots(),
            }
        }
    })
}

/// Upstream's advance from a compiled record (`Career_AutoAdvanceCupCompetitionFromRecord`,
/// `…LeagueCompetitionFromRecord`, `Career_AutoAdvanceInternationalCompetitionFixtures`), its
/// matches simulated (as armed), the career's held teams its teams' loads, the session's pitch
/// type `pitch_type`, the competition under way and the tournament's state cleared first: the
/// competition, the tournament's state and the menus shown; or its halt; none when the tables
/// have no such record.
pub(crate) fn from_record(
    record: crate::league::CompiledRecord,
    call: crate::play::FromRecordCall,
    (running, pitch_type): ((bool, bool, bool, bool), u16),
) -> Option<Result<crate::play::Advanced, u16>> {
    use super::bindings::career_status_c as status;
    use crate::play::FromRecordCall;
    // SAFETY: plain writes of globals the lock's holder owns (the competition under way cleared
    // within its size, the tournament's state cleared).
    unsafe {
        stubs::CAREER_TEAMS = true;
        stubs::_pitchType = pitch_type;
        (&raw mut diy::_diyCompetitionStart)
            .cast::<u8>()
            .write_bytes(0, IMAGE_LEN);
    }
    write(&[0; STATE_LEN]);
    super::sim_play::arm();
    let outcome = super::league::with_compiled(record, |pointer| {
        run_with(running, 0, || {
            // SAFETY: upstream's functions on the record and the globals set.
            unsafe {
                match call {
                    FromRecordCall::Cup => {
                        status::Career_AutoAdvanceCupCompetitionFromRecord(pointer)
                    }
                    FromRecordCall::League => {
                        status::Career_AutoAdvanceLeagueCompetitionFromRecord(pointer);
                    }
                    FromRecordCall::International(index) => {
                        status::Career_AutoAdvanceInternationalCompetitionFixtures(pointer, index);
                    }
                }
            }
        })
    });
    super::sim_play::disarm();
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { stubs::CAREER_TEAMS = false };
    outcome.map(|outcome| outcome.map(|menus| (image(), read(), menus)))
}

/// `call` with what `running` set (and `selected` teams counted), the simulation armed: the
/// menus shown; or its halt. The simulation is disarmed and the flags cleared after.
pub(super) fn run_with(
    running: (bool, bool, bool, bool),
    selected: usize,
    call: impl FnOnce(),
) -> Result<Vec<(u8, u16)>, u16> {
    // SAFETY: a plain write to a global the lock's holder owns.
    unsafe { stubs::_careerLoadedFlag = 1 };
    run_kept(running, selected, call)
}

/// [`run_with`], the career's loaded flag as the career set it (a season end's calls).
pub(super) fn run_kept(
    (career, season_update, international, highlighted): (bool, bool, bool, bool),
    selected: usize,
    call: impl FnOnce(),
) -> Result<Vec<(u8, u16)>, u16> {
    use super::bindings::swos_data_typed_stubs_c as typed;
    /// None (`_highlightedLeagueTeamId`'s 0xFFFF).
    const NONE: u16 = u16::MAX;
    stubs::DIY_MENUS.lock().expect("the menus").clear();
    // SAFETY: plain writes to globals the lock's holder owns.
    unsafe {
        data::_careerAutoAdvanceInProgress = [u16::from(career)];
        typed::_seasonUpdateInProgress = u16::from(season_update);
        typed::_internationalAutoAdvanceFlag = u16::from(international);
        typed::_highlightedLeagueTeamId = if highlighted { 0 } else { NONE };
        // The selected teams the advance's bounds check its rows' teams against.
        stubs::_numSelectedTeams = u16::try_from(selected).expect("160 teams");
    }
    let advanced = super::halting(call);
    super::sim_play::disarm();
    // SAFETY: plain writes to globals the lock's holder owns.
    unsafe {
        data::_careerAutoAdvanceInProgress = [0];
        typed::_seasonUpdateInProgress = 0;
        typed::_internationalAutoAdvanceFlag = 0;
    }
    advanced?;
    Ok(std::mem::take(
        &mut *stubs::DIY_MENUS.lock().expect("the menus"),
    ))
}

/// Upstream's season end's scratch `call` (0 the league's moves counted, 1 a play-off's
/// `weights` applied, 2 the checks, 3 the qualified teams' indices gathered, 4 the scratch made
/// from the career's table, 5 written back) on the competition under way `image` and the scratch
/// `scratch`, the career's held teams its loads: the competition, the scratch and the indices
/// gathered after; or its halt. `second_files` are the countries over two files (country,
/// second) the call sees.
pub(crate) fn scratch_call(
    call: u8,
    image: &[u8; IMAGE_LEN],
    (scratch, weights, second_files): (&[u8], &[u8], &[(u8, u8)]),
) -> Result<crate::play::ScratchOutcome, u16> {
    /// The indices' buffer's words: the most upstream's loop runs (a signed word's count).
    const GATHERED: usize = 0x8000;
    write_competition(image);
    // SAFETY: plain reads and writes of the lock's holder's globals, each within its array;
    // upstream's functions on them, the weights and the buffer arrays of their sizes.
    unsafe {
        let buffer = (&raw mut bulk::_diyLeagueScratchBuffer).cast::<u8>();
        let len = len_of(&raw const bulk::_diyLeagueScratchBuffer);
        buffer.copy_from_nonoverlapping(scratch.as_ptr(), scratch.len().min(len));
        stubs::CAREER_TEAMS = true;
        stubs::set_second_files(second_files);
        let mut gathered = vec![0u16; GATHERED];
        let mut written = 0;
        let called = super::halting(|| match call {
            0 => diy::DIY_UpdatePromotionRelegationScratchCounts(),
            1 => diy::DIY_ApplyPromotionRelegationWeightsToScratch(weights.as_ptr()),
            2 => diy::DIY_ValidateLeagueScratchBuffer(),
            3 => {
                let start = gathered.as_mut_ptr().cast::<u8>();
                let end = diy::DIY_CopyCompetitionTeamIndexTable(start);
                written = (end.addr() - start.addr()) / 2;
            }
            4 => diy::DIY_LoadLeagueScratchFromTable(),
            _ => diy::DIY_SaveLeagueScratchToTable(),
        });
        stubs::CAREER_TEAMS = false;
        stubs::set_second_files(&[]);
        called?;
        let after = std::slice::from_raw_parts(buffer, len).to_vec();
        Ok((
            super::league::image(),
            after,
            gathered[..written.min(GATHERED)].to_vec(),
        ))
    }
}

/// Upstream's season end of country `country`'s competitions (src/career_season.c
/// `Career_ProcessCompetitionForNextSeason`), the career's own those `own` names (its
/// competitions' pointers, the others none; their slots and the parked selection the career's
/// set), its matches simulated (as armed), the career's held teams its teams' loads,
/// the session's pitch type `pitch_type`, the scratch `scratch`, the competition under way and
/// the tournament's state cleared first: the competition, the tournament's state, the menus
/// shown, the scratch and the competitions' finishes told after; or its halt.
pub(crate) fn end_country(
    country: u8,
    (running, pitch_type): ((bool, bool, bool, bool), u16),
    (scratch, own): (&[u8], crate::play::OwnRecords),
) -> Result<crate::play::CountryEnded, u16> {
    use super::bindings::career_season_c as season;
    use super::bindings::competition_data_c as data;
    use super::bindings::swos_data_typed_stubs_c as typed;
    let crate::play::OwnRecords {
        league,
        cup,
        league_cup,
        playoff,
    } = own;
    // The career's own records: the country's league and cups, a division's play-off.
    let league = league
        .then(|| {
            super::league::with_compiled(
                crate::league::CompiledRecord::CountryLeague(country),
                |record| record,
            )
        })
        .flatten();
    let cup_of = |own: bool, slot| {
        own.then(|| {
            super::league::with_compiled(
                crate::league::CompiledRecord::CountryCup { country, slot },
                |record| record,
            )
        })
        .flatten()
    };
    let (cup, league_cup) = (cup_of(cup, 0), cup_of(league_cup, 1));
    // The play-offs' addresses, statics upstream defines.
    let playoff = playoff.map(|division| match division {
        1 => (&raw mut data::_div1Playoffs).cast::<u8>(),
        2 => (&raw mut data::_div2Playoffs).cast::<u8>(),
        _ => (&raw mut data::_div3Playoffs).cast::<u8>(),
    });
    // SAFETY: plain writes of globals the lock's holder owns (the competition under way cleared
    // within its size, the scratch within its), the career's competitions none.
    unsafe {
        stubs::CAREER_TEAMS = true;
        stubs::_pitchType = pitch_type;
        (&raw mut diy::_diyCompetitionStart)
            .cast::<u8>()
            .write_bytes(0, IMAGE_LEN);
        let buffer = (&raw mut bulk::_diyLeagueScratchBuffer).cast::<u8>();
        let len = len_of(&raw const bulk::_diyLeagueScratchBuffer);
        buffer.copy_from_nonoverlapping(scratch.as_ptr(), scratch.len().min(len));
        typed::_currentCompetitionPtr = league.unwrap_or(std::ptr::null_mut());
        typed::_secondaryCompetitionPtr = cup.unwrap_or(std::ptr::null_mut());
        typed::_tertiaryCompetitionPtr = league_cup.unwrap_or(std::ptr::null_mut());
        typed::_diyCompetitionPtr = playoff.unwrap_or(std::ptr::null_mut());
    }
    write(&[0; STATE_LEN]);
    stubs::FINISHED.lock().expect("the finishes").clear();
    super::sim_play::arm();
    let outcome = run_kept(running, 0, || {
        // SAFETY: upstream's function on the globals set.
        unsafe { season::Career_ProcessCompetitionForNextSeason(u16::from(country)) }
    });
    super::sim_play::disarm();
    // SAFETY: plain reads and a write of globals the lock's holder owns, within their sizes.
    let after = unsafe {
        stubs::CAREER_TEAMS = false;
        let buffer = (&raw const bulk::_diyLeagueScratchBuffer).cast::<u8>();
        let len = len_of(&raw const bulk::_diyLeagueScratchBuffer);
        std::slice::from_raw_parts(buffer, len).to_vec()
    };
    let finished = std::mem::take(&mut *stubs::FINISHED.lock().expect("the finishes"));
    outcome.map(|menus| ((super::league::image(), read(), menus), after, finished))
}

/// Upstream's season's update (src/career_season.c
/// `Career_AdvanceToNextSeason_UpdateCompetitions`) on the career set, the career's own
/// competitions `own` in play (a club coach's country `country`'s records; a national coach's
/// primary slot, the European cups' slot: career contests' copies), its matches simulated (as
/// armed), the career's held teams its loads, the session's pitch type `pitch_type`, the scratch
/// `scratch` (upstream loads its own from the career's table), the competition under way and the
/// tournament's state cleared first: the last competition, the tournament's state, the menus
/// shown, the scratch and the competitions' finishes told after; or its halt.
pub(crate) fn update_season(
    session: ((bool, bool, bool, bool), u16),
    own: (u8, crate::play::SeasonOwn),
    scratch: &[u8],
) -> Result<crate::play::CountryEnded, u16> {
    use super::bindings::career_season_c as season;
    season_end_run(session, own, scratch, || {
        // SAFETY: upstream's function on the globals set.
        unsafe { season::Career_AdvanceToNextSeason_UpdateCompetitions() }
    })
}

/// Upstream's career's next season (src/career_init.c `ContinueCareerNextSeason`) as
/// [`update_season`] runs the update, the career's slots' buffers upstream's: the last
/// competition, the tournament's state, the menus shown, the scratch and the competitions'
/// finishes told after, the chairman's messages shown; or its halt.
pub(crate) fn continue_next_season(
    session: ((bool, bool, bool, bool), u16),
    own: (u8, crate::play::SeasonOwn),
    scratch: &[u8],
) -> Result<(crate::play::CountryEnded, crate::play::Messages), u16> {
    continue_run(session, own, scratch, || {
        // SAFETY: upstream's function on the globals set.
        unsafe { super::bindings::career_init_c::ContinueCareerNextSeason() }
    })
}

/// Upstream's CONTINUE CAREER (src/career_init.c `ContinueCareer`): after the career's last
/// season the manager retired (`ShowRetirementMessage`, `InitCareerVariables`), else the next
/// season, run as [`continue_next_season`]'s; as it.
pub(crate) fn continue_career(
    session: ((bool, bool, bool, bool), u16),
    own: (u8, crate::play::SeasonOwn),
    scratch: &[u8],
) -> Result<(crate::play::CountryEnded, crate::play::Messages), u16> {
    continue_run(session, own, scratch, || {
        // SAFETY: upstream's function on the globals set.
        unsafe { super::bindings::career_init_c::ContinueCareer() }
    })
}

/// Upstream's `call` of a career's continuation run as the season's update (see
/// [`season_end_run`]), the career's slots' buffers upstream's, the friendly named as in the
/// game (the next season begins with it): as it, and the chairman's messages shown.
fn continue_run(
    session: ((bool, bool, bool, bool), u16),
    own: (u8, crate::play::SeasonOwn),
    scratch: &[u8],
    call: impl FnOnce(),
) -> Result<(crate::play::CountryEnded, crate::play::Messages), u16> {
    use super::bindings::swos_data_typed_stubs_c as typed;
    super::career::clear_shown();
    super::match_day::name_friendly();
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { typed::_careerCompetitionSlotPtrTable = super::match_day::slot_buffers() };
    let outcome = season_end_run(session, own, scratch, call);
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { typed::_careerCompetitionSlotPtrTable = [std::ptr::null_mut(); 5] };
    let shown = super::career::take_shown();
    outcome.map(|ended| (ended, shown))
}

/// Upstream's `call` of the season's end on the career set (see [`update_season`]; a career in
/// lockstep, `match_day::pointers_kept`: its competitions' pointers its own, `own` unread).
fn season_end_run(
    (running, pitch_type): ((bool, bool, bool, bool), u16),
    (country, own): (u8, crate::play::SeasonOwn),
    scratch: &[u8],
    call: impl FnOnce(),
) -> Result<crate::play::CountryEnded, u16> {
    use super::bindings::competition_data_c as data;
    use super::bindings::swos_data_typed_stubs_c as typed;
    let crate::play::SeasonOwn {
        country: own_country,
        primary,
        quaternary,
    } = own;
    let crate::play::OwnRecords {
        league,
        cup,
        league_cup,
        playoff,
    } = own_country;
    let league = league
        .then(|| {
            super::league::with_compiled(
                crate::league::CompiledRecord::CountryLeague(country),
                |record| record,
            )
        })
        .flatten();
    let cup_of = |own: bool, slot| {
        own.then(|| {
            super::league::with_compiled(
                crate::league::CompiledRecord::CountryCup { country, slot },
                |record| record,
            )
        })
        .flatten()
    };
    let (cup, league_cup) = (cup_of(cup, 0), cup_of(league_cup, 1));
    let playoff = playoff.map(|division| match division {
        1 => (&raw mut data::_div1Playoffs).cast::<u8>(),
        2 => (&raw mut data::_div2Playoffs).cast::<u8>(),
        _ => (&raw mut data::_div3Playoffs).cast::<u8>(),
    });
    let current = league.or_else(|| primary.map(contest_copy));
    // A career in lockstep: its competitions' pointers upstream's own.
    let live = super::match_day::pointers_kept();
    // SAFETY: plain writes of globals the lock's holder owns (the competition under way cleared
    // within its size, the scratch within its), the career's competitions its own.
    unsafe {
        stubs::CAREER_TEAMS = true;
        stubs::_pitchType = pitch_type;
        (&raw mut diy::_diyCompetitionStart)
            .cast::<u8>()
            .write_bytes(0, IMAGE_LEN);
        let buffer = (&raw mut bulk::_diyLeagueScratchBuffer).cast::<u8>();
        let len = len_of(&raw const bulk::_diyLeagueScratchBuffer);
        buffer.copy_from_nonoverlapping(scratch.as_ptr(), scratch.len().min(len));
        if !live {
            typed::_currentCompetitionPtr = current.unwrap_or(std::ptr::null_mut());
            typed::_secondaryCompetitionPtr = cup.unwrap_or(std::ptr::null_mut());
            typed::_tertiaryCompetitionPtr = league_cup.unwrap_or(std::ptr::null_mut());
            typed::_quaternaryCompetitionPtr =
                quaternary.map_or(std::ptr::null_mut(), contest_copy);
            typed::_diyCompetitionPtr = playoff.unwrap_or(std::ptr::null_mut());
        }
    }
    write(&[0; STATE_LEN]);
    stubs::FINISHED.lock().expect("the finishes").clear();
    super::sim_play::arm();
    // The selection in play the career's (the update parks it).
    // SAFETY: a plain read of a global the lock's holder owns.
    let selected = usize::from(unsafe { stubs::_numSelectedTeams });
    let outcome = run_kept(running, selected, call);
    super::sim_play::disarm();
    // SAFETY: plain reads and writes of globals the lock's holder owns, within their sizes.
    let after = unsafe {
        stubs::CAREER_TEAMS = false;
        if !live {
            typed::_currentCompetitionPtr = std::ptr::null_mut();
            typed::_secondaryCompetitionPtr = std::ptr::null_mut();
            typed::_tertiaryCompetitionPtr = std::ptr::null_mut();
            typed::_quaternaryCompetitionPtr = std::ptr::null_mut();
            typed::_diyCompetitionPtr = std::ptr::null_mut();
        }
        let buffer = (&raw const bulk::_diyLeagueScratchBuffer).cast::<u8>();
        let len = len_of(&raw const bulk::_diyLeagueScratchBuffer);
        std::slice::from_raw_parts(buffer, len).to_vec()
    };
    let finished = std::mem::take(&mut *stubs::FINISHED.lock().expect("the finishes"));
    outcome.map(|menus| ((super::league::image(), read(), menus), after, finished))
}

/// Upstream's season-end update of European cup `cup`'s slot (src/career_eurocups.c: 0
/// `Career_UpdateEuroCupCompetitionSlot`, 1 `…CupWinnersCup…`, 2 `…UefaCup…`), not the
/// career's own (`_quaternaryCompetitionPtr` none), its matches simulated (as armed), the
/// career's held teams its loads, the session's pitch type `pitch_type`, the competition under
/// way and the tournament's state cleared first: the competition, the tournament's state and
/// the menus shown; or its halt.
pub(crate) fn update_european_slot(
    cup: u8,
    (running, pitch_type): ((bool, bool, bool, bool), u16),
    own: Option<usize>,
) -> Result<crate::play::Advanced, u16> {
    use super::bindings::career_eurocups_c as eurocups;
    use super::bindings::swos_data_typed_stubs_c as typed;
    // SAFETY: plain writes of globals the lock's holder owns (the competition under way cleared
    // within its size), the career's European cup none.
    unsafe {
        stubs::CAREER_TEAMS = true;
        stubs::_pitchType = pitch_type;
        (&raw mut diy::_diyCompetitionStart)
            .cast::<u8>()
            .write_bytes(0, IMAGE_LEN);
        typed::_quaternaryCompetitionPtr = own.map_or(std::ptr::null_mut(), contest_copy);
    }
    write(&[0; STATE_LEN]);
    super::sim_play::arm();
    let outcome = run_kept(running, 0, || {
        // SAFETY: upstream's functions on the globals set.
        unsafe {
            match cup {
                0 => eurocups::Career_UpdateEuroCupCompetitionSlot(),
                1 => eurocups::Career_UpdateCupWinnersCupCompetitionSlot(),
                _ => eurocups::Career_UpdateUefaCupCompetitionSlot(),
            }
        }
    });
    super::sim_play::disarm();
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { stubs::CAREER_TEAMS = false };
    outcome.map(|menus| (super::league::image(), read(), menus))
}

/// Upstream's season-end update of a national coach's finals' qualifiers (src/career_eurocups.c:
/// 0 `Career_UpdateEuropeanChampionshipCompetitions`, 1 `Career_UpdateWorldCupCompetitions`),
/// none of them the career's own (`_currentCompetitionPtr` none), its matches simulated (as
/// armed), the career's held teams its loads, the session's pitch type `pitch_type`, the
/// competition under way and the tournament's state cleared first: the competition, the
/// tournament's state and the menus shown; or its halt.
pub(crate) fn update_national(
    call: u8,
    (running, pitch_type): ((bool, bool, bool, bool), u16),
    own: Option<usize>,
) -> Result<crate::play::Advanced, u16> {
    use super::bindings::career_eurocups_c as eurocups;
    use super::bindings::swos_data_typed_stubs_c as typed;
    // SAFETY: plain writes of globals the lock's holder owns (the competition under way cleared
    // within its size), the career's competition none.
    unsafe {
        stubs::CAREER_TEAMS = true;
        stubs::_pitchType = pitch_type;
        (&raw mut diy::_diyCompetitionStart)
            .cast::<u8>()
            .write_bytes(0, IMAGE_LEN);
        typed::_currentCompetitionPtr = own.map_or(std::ptr::null_mut(), contest_copy);
    }
    write(&[0; STATE_LEN]);
    super::sim_play::arm();
    let outcome = run_kept(running, 0, || {
        // SAFETY: upstream's functions on the globals set.
        unsafe {
            if call == 0 {
                eurocups::Career_UpdateEuropeanChampionshipCompetitions();
            } else {
                eurocups::Career_UpdateWorldCupCompetitions();
            }
        }
    });
    super::sim_play::disarm();
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { stubs::CAREER_TEAMS = false };
    outcome.map(|menus| (super::league::image(), read(), menus))
}

/// Upstream's `Career_LoadCompetitionSlotStateFromBuffer` (or with `store` its
/// `Career_StoreCompetitionSlotStateToBuffer`) of slot `slot`, the competition under way
/// `image` and the tournament's state `state` set first: the slot, the competition and the
/// tournament's state after.
pub(crate) fn slot_call(
    store: bool,
    slot: &[u8; SLOT_BYTES],
    (image, state): (&[u8; IMAGE_LEN], &[u8; STATE_LEN]),
) -> crate::play::SlotOutcome {
    use super::bindings::career_teams_c as teams;
    write_competition(image);
    write(state);
    let mut buffer = Box::new(*slot);
    // SAFETY: upstream's functions on a slot of its size and the globals set.
    unsafe {
        if store {
            teams::Career_StoreCompetitionSlotStateToBuffer(buffer.as_mut_ptr());
        } else {
            teams::Career_LoadCompetitionSlotStateFromBuffer(buffer.as_mut_ptr());
        }
    }
    (buffer, super::league::image(), read())
}

/// The copy career contest `contest` is played in (`_careerContests[contest].competitionCopy`),
/// none for a contest past the index.
pub(super) fn contest_copy(contest: usize) -> *mut u8 {
    use super::bindings::competition_data_c as data;
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { data::_careerContests }
        .get(contest)
        .map_or(std::ptr::null_mut(), |contest| {
            contest.competitionCopy.cast()
        })
}

/// Upstream's Copa Libertadores' qualification (src/career_copa.c): prepared
/// (`Career_PrepareCopaLibertadoresQualificationState`), then each step's country
/// (`_currentCompetitionIndex`) processed, its primary grid's champion and runner-up the step's
/// records (`Career_ProcessCompetitionForCopaLibertadoresQualification`): the teams qualified
/// and expected; or a halt.
pub(crate) fn copa_qualify(steps: &[(u8, [[u8; RECORD_LEN]; 2])]) -> Result<(u16, u16), u16> {
    use super::bindings::career_copa_c as copa;
    use super::bindings::swos_data_typed_stubs_c as typed;
    super::halting(|| {
        // SAFETY: upstream's functions on the globals set, the grids written within them.
        unsafe {
            copa::Career_PrepareCopaLibertadoresQualificationState();
            for (country, grid) in steps {
                let (mut records, primary, secondary, tertiary, holders) =
                    super::career::entrants();
                records[..2].copy_from_slice(grid);
                super::career::set_entrants(&(records, primary, secondary, tertiary, holders));
                typed::_currentCompetitionIndex = *country;
                copa::Career_ProcessCompetitionForCopaLibertadoresQualification();
            }
        }
    })?;
    // SAFETY: upstream's counts.
    unsafe {
        Ok((
            copa::Career_CopaLibertadoresQualifiedTeamCount(),
            copa::Career_CopaLibertadoresExpectedTeamCount(),
        ))
    }
}

/// Upstream's season-end update of the Copa's slot (src/career_copa.c
/// `Career_UpdateCopaLibertadoresCompetitionSlot`), the career's own when `own`
/// (`_quaternaryCompetitionPtr` its copy, career contest `contest`), as
/// [`update_european_slot`]'s.
pub(crate) fn update_copa(
    (running, pitch_type): ((bool, bool, bool, bool), u16),
    (contest, own): (usize, bool),
) -> Result<crate::play::Advanced, u16> {
    use super::bindings::career_copa_c as copa;
    use super::bindings::swos_data_typed_stubs_c as typed;
    // SAFETY: plain writes of globals the lock's holder owns (the competition under way cleared
    // within its size).
    unsafe {
        stubs::CAREER_TEAMS = true;
        stubs::_pitchType = pitch_type;
        (&raw mut diy::_diyCompetitionStart)
            .cast::<u8>()
            .write_bytes(0, IMAGE_LEN);
        typed::_quaternaryCompetitionPtr = if own {
            contest_copy(contest)
        } else {
            std::ptr::null_mut()
        };
    }
    write(&[0; STATE_LEN]);
    super::sim_play::arm();
    let outcome = run_kept(running, 0, || {
        // SAFETY: upstream's function on the globals set.
        unsafe { copa::Career_UpdateCopaLibertadoresCompetitionSlot() }
    });
    super::sim_play::disarm();
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { stubs::CAREER_TEAMS = false };
    outcome.map(|menus| (super::league::image(), read(), menus))
}
