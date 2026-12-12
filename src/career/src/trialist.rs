//! The career club's trialists (docs/PLAN.md M7 #6d; upstream src/transfer_market.c
//! `pickRandomTeamRecordAvoidingTeam`, `pickRandomTrialistOriginValue`,
//! `careerInitTrialistAttributes`, `Career_GenerateTrialistForTeamPlayer`,
//! `Career_ConvertPlayerToTrialistFromName`'s club path): a trialist's origin drawn from the
//! players of the career's other teams of his country (a name, made of one player's and another's
//! last word, his nationality and his face), his skills by his club's prices or a random player's
//! (the second generator draws them all).
//!
//! Upstream's mods may change a new player (`ModHooks_PlayerCreated`): the mods are not the
//! game's.

use thiserror::Error;

use openswos_common::TeamFileNumber;
use openswos_rng::Rng;

use super::pool::{PoolError, add_pool_player};
use super::state::{CareerState, CareerStateError, HeldTeam};
use super::tables::{TRIALIST_DISTRIBUTION, TRIALIST_MASKS, TRIALIST_TEMPLATES};
use super::team_file::{TeamFileError, TeamFiles, TeamReader, player_at, player_of, player_record};
use openswos_competition::value::average_price;
use openswos_sim::{CAREER_LINE_UP, MatchTeam, PLAYER_LEN, RECORD_LEN};
use openswos_world::TeamNumbering;

/// The draws a team's pick makes before it takes the last drawn (`retries = 100`).
const RETRIES: u16 = 100;

/// A draw's shift (`>> 8`).
const DRAW_SHIFT: u32 = 8;

/// The players a team's record holds, a draw's mask (`& 0xF`).
const PLAYER_MASK: u16 = 0xF;

/// A player's record's offsets: his name (23 bytes), his position and face.
const NAME_AT: usize = 3;

/// See [`NAME_AT`].
const FACE_AT: usize = 26;

/// A player's record's price's offset.
const PRICE_AT: usize = 32;

/// The first player's record's offset in a team's.
const FIRST_PLAYER: usize = RECORD_LEN - PLAYER_LEN * 16;

/// The face's bits of a player's position and face (`PF_FACE_MASK`).
const FACE_MASK: u8 = 0x18;

/// A name's bytes at most, its end's 0 aside (`TRIALIST_NAME_BUF_END`: 22 of the buffer's 23).
const NAME_MOST: usize = 22;

/// A removed player's name's first byte (`*ERR*`), which a trialist's name is never made from.
const REMOVED: u8 = b'*';

/// A name's word break.
const SPACE: u8 = b' ';

/// The skill levels (the templates' 16), and a level's bytes (8 positions of 4).
const LEVELS: u16 = 15;

/// See [`LEVELS`].
const LEVEL_LEN: usize = 32;

/// A position's bytes in a level's template.
const POSITION_LEN: usize = 4;

/// The divisor of a price into a skill level.
const PRICE_STEPS: u16 = 3;

/// The skill draw's percent: its least, its step.
const DRAW_PERCENT: (i16, i16) = (-90, 10);

/// A percent's whole.
const PERCENT: u32 = 100;

/// The most a skill factor is, in percent.
const MOST_FACTOR: i16 = 100;

/// A trialist's form byte (`PLAYER_FORM_TRIALIST`).
const TRIALIST: u8 = 0x9B;

/// The bits of a player's position and face a trialist of his own club clears: on loan
/// (`PF_LOAN`), a trialist's mark (`PF_TRIALIST`), in form (`PF_INFORM`).
const OWN_TRIALIST_CLEARED: u8 = 0x02 | 0x04 | 0x01;

/// A player's position-and-face bit of being on loan (`PF_LOAN`), a generated trialist's.
const ON_LOAN: u8 = 0x02;

/// A player's goals' columns (`goalStats[4]`).
const GOALS_COLUMNS: usize = 4;

/// The skills' nibbles a price sums (seven: `passing`'s high one always 0), a nibble's bits and
/// mask.
const SKILL_NIBBLES: u32 = 7;

/// See [`SKILL_NIBBLES`].
const NIBBLE_BITS: u32 = 4;

/// See [`SKILL_NIBBLES`].
const NIBBLE: u8 = 0xF;

/// The position bits' shift (`PF_POSITION_SHIFT`).
const POSITION_SHIFT: u8 = 5;

/// The restarts a name's draw makes at most before it is refused (upstream's never ends).
const MOST_RESTARTS: u32 = 100_000;

/// The places another club's trialist's level is reckoned over (`numPl = 16`), the records a
/// team's record holds.
const PLACES: u16 = 16;

/// See [`PLACES`].
const PLACES_RECORDS: usize = 16;

/// Another club's trialist's level's draw (`(Rand2() & 3) - 1`: -1 to 2).
const LEVEL_DRAW: u16 = 3;

/// Why a trialist cannot be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TrialistError {
    /// A team drawn past the records held (upstream reads past them).
    #[error("team {0} past the records held")]
    Team(usize),
    /// A drawn player's name runs past his team's record (upstream reads on).
    #[error("a name past its record")]
    Name,
    /// No name could be made (upstream draws for ever).
    #[error("no name made")]
    NoName,
    /// A player's record past the club's.
    #[error("the club's record {0} is past its records")]
    Record(usize),
    /// The club's players of the trialist's group are none (upstream divides by them).
    #[error("no players to price the trialist by")]
    NoPlayers,
    /// No selected team of the club's country (upstream draws for ever).
    #[error("no selected team of the club's country")]
    NoCountryTeam,
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
    /// Another club's team read.
    #[error(transparent)]
    TeamFile(#[from] TeamFileError),
    /// The career pool.
    #[error(transparent)]
    Pool(#[from] PoolError),
}

/// A trialist's origin: his name (its bytes, its end's 0 aside), his nationality, his face.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// The name.
    pub name: Vec<u8>,
    /// The nationality.
    pub nationality: u8,
    /// The face's bits.
    pub face: u8,
}

/// A draw below `count` (`Rand2() × count >> 8`).
fn draw(rng: &mut Rng, count: u16) -> usize {
    usize::try_from((u32::from(rng.rand2()) * u32::from(count)) >> DRAW_SHIFT).expect("a word")
}

/// A team drawn for a trialist's origin (`pickRandomTeamRecordAvoidingTeam`): a transfer market's
/// team (when it holds one) or a selected team, not `avoid` and of `country`'s file country; after
/// a hundred draws of each, the last drawn.
///
/// # Errors
///
/// [`TrialistError::Team`] when a draw is past the records held.
pub fn pick_team(
    state: &CareerState,
    numbering: &TeamNumbering,
    (avoid, country): (u16, u8),
    rng: &mut Rng,
) -> Result<HeldTeam, TrialistError> {
    let wanted = numbering.file_country(TeamFileNumber(country));
    let fits = |record: &[u8; RECORD_LEN]| {
        u16::from_be_bytes([record[0], record[1]]) != avoid
            && numbering.file_country(TeamFileNumber(record[0])) == wanted
    };
    let mut retries = RETRIES;
    loop {
        let tmd = state.scalars.tmd_team_count;
        if tmd != 0 {
            let at = draw(rng, tmd);
            let record = state.teams.tmd.get(at).ok_or(TrialistError::Team(at))?;
            if fits(record) || retries == 0 {
                return Ok(HeldTeam::Tmd(at));
            }
        }
        let at = draw(rng, state.scalars.num_selected_teams_inner);
        let record = state
            .teams
            .selected
            .get(at)
            .ok_or(TrialistError::Team(at))?;
        if fits(record) || retries == 0 {
            return Ok(HeldTeam::Selected(at));
        }
        retries -= 1;
    }
}

/// A player drawn from a team drawn: his team's record, his slot.
fn draw_player<'a>(
    state: &'a CareerState,
    numbering: &TeamNumbering,
    team: (u16, u8),
    rng: &mut Rng,
) -> Result<(&'a [u8; RECORD_LEN], usize), TrialistError> {
    let held = pick_team(state, numbering, team, rng)?;
    let record = state.held_record(held).ok_or(TrialistError::Team(0))?;
    let slot = usize::from(rng.rand2() & PLAYER_MASK);
    Ok((record, slot))
}

/// A player's name in `record`: its bytes to its 0.
fn name_of(record: &[u8; RECORD_LEN], slot: usize) -> Result<&[u8], TrialistError> {
    let start = FIRST_PLAYER + slot * PLAYER_LEN + NAME_AT;
    let tail = &record[start..];
    let end = tail
        .iter()
        .position(|&byte| byte == 0)
        .ok_or(TrialistError::Name)?;
    Ok(&tail[..end])
}

/// A trialist's origin (`pickRandomTrialistOriginValue`): a player drawn (his name not a removed
/// player's), his name's letters up to a space; at the space another player drawn, his name's
/// last word (from its space) after them; the last player drawn's nationality and face. Begun
/// again when a name is a removed player's, has no word after a first one, or runs past 22
/// letters.
///
/// # Errors
///
/// A [`TrialistError`].
pub fn origin(
    state: &CareerState,
    numbering: &TeamNumbering,
    team: (u16, u8),
    rng: &mut Rng,
) -> Result<Origin, TrialistError> {
    'restart: for _ in 0..MOST_RESTARTS {
        let (record, slot) = draw_player(state, numbering, team, rng)?;
        let mut from = (record, slot);
        let first = name_of(record, slot)?;
        if first.first() == Some(&REMOVED) {
            continue;
        }
        let mut name = Vec::new();
        for &letter in first {
            if letter == SPACE {
                let (other, other_slot) = draw_player(state, numbering, team, rng)?;
                from = (other, other_slot);
                let last = name_of(other, other_slot)?;
                if last.first() == Some(&REMOVED) {
                    continue 'restart;
                }
                let Some(space) = last
                    .iter()
                    .rposition(|&letter| letter == SPACE)
                    .filter(|&at| at > 0)
                else {
                    continue 'restart;
                };
                for &letter in &last[space..] {
                    name.push(letter);
                    if name.len() >= NAME_MOST {
                        continue 'restart;
                    }
                }
                break;
            }
            name.push(letter);
            if name.len() >= NAME_MOST {
                continue 'restart;
            }
        }
        let (record, slot) = from;
        let team = MatchTeam::selected(record);
        return Ok(Origin {
            name,
            nationality: team.nationality(slot).cast_unsigned(),
            face: record[FIRST_PLAYER + slot * PLAYER_LEN + FACE_AT] & FACE_MASK,
        });
    }
    Err(TrialistError::NoName)
}

/// The club's player of record `slot` made a trialist (`Career_GenerateTrialistForTeamPlayer`):
/// his origin (from the career's other teams of the club's country, not the club), his name, his
/// goals, statuses, skills and price cleared, on loan, his form none. The club's players are
/// those upstream's `GetPlayer` reaches ([`CareerState::club_players`]).
///
/// # Errors
///
/// A [`TrialistError`]; the state is left (the generator moved).
pub fn generate_trialist(
    state: &mut CareerState,
    numbering: &TeamNumbering,
    slot: usize,
    rng: &mut Rng,
) -> Result<(), TrialistError> {
    let mut players = with_origin(state, numbering, slot, rng)?;
    players.set_skills(slot, [0; POSITION_LEN]);
    players.set_price(slot, 0);
    players.set_position_and_face(slot, players.position_and_face(slot) | ON_LOAN);
    players.set_form(slot, 0);
    state.set_club_players(&players)?;
    Ok(())
}

/// The club's player of record `slot` made a trialist of his own club
/// (`Career_ConvertPlayerToTrialistFromName`, the club's path): his origin, his name, his goals
/// and his statuses cleared, his skills by the club's prices and a random player's
/// (`careerInitTrialistAttributes`), his form a trialist's, his loan's, trialist's and in-form
/// bits cleared. The club's players are those upstream's `GetPlayer` reaches
/// ([`CareerState::club_players`]).
///
/// # Errors
///
/// A [`TrialistError`]; the state is left (the generator moved).
pub fn convert_to_trialist(
    state: &mut CareerState,
    numbering: &TeamNumbering,
    slot: usize,
    rng: &mut Rng,
) -> Result<(), TrialistError> {
    let mut players = with_origin(state, numbering, slot, rng)?;
    own_skills(state, &mut players, slot, rng)?;
    players.set_form(slot, TRIALIST.cast_signed());
    players.set_position_and_face(
        slot,
        players.position_and_face(slot) & !OWN_TRIALIST_CLEARED,
    );
    state.set_club_players(&players)?;
    Ok(())
}

/// The club's players with the player of record `slot` given an origin: his nationality, his
/// face, his name; his goals and his statuses cleared.
fn with_origin(
    state: &CareerState,
    numbering: &TeamNumbering,
    slot: usize,
    rng: &mut Rng,
) -> Result<MatchTeam, TrialistError> {
    if slot >= CAREER_LINE_UP {
        return Err(TrialistError::Record(slot));
    }
    let club_number = state.scalars.sel_team_number;
    let [country, _] = club_number.to_be_bytes();
    let found = origin(state, numbering, (club_number, country), rng)?;
    let mut players = state.club_players()?;
    players.set_nationality(slot, found.nationality.cast_signed());
    players.set_position_and_face(
        slot,
        (players.position_and_face(slot) & !FACE_MASK) | found.face,
    );
    for (at, &letter) in found.name.iter().chain(&[0]).enumerate() {
        players.set_name_byte(slot, at, letter);
    }
    for column in 0..GOALS_COLUMNS {
        players.set_goals(slot, column, 0);
    }
    players.set_cards_injuries(slot, 0);
    Ok(players)
}

/// The skills of the club's own trialist of record `slot` in `players`
/// (`careerInitTrialistAttributes`, the club's path): a selected team of the club's country
/// drawn, one of its players drawn, a skill draw by the distribution's percents; his level by the
/// club's average price (its record's, `_careerTeam`, whichever buffer `players` is) twice and the
/// draw (back to the club's when past 0 to 100) times the drawn player's price, a 100th, a third
/// (0 to 15); then his position's template ([`apply_level`]).
///
/// Faithful to the original: the line-up's average price upstream reckons first is overwritten,
/// but for its division by the players (none: upstream divides by zero).
fn own_skills(
    state: &CareerState,
    players: &mut MatchTeam,
    slot: usize,
    rng: &mut Rng,
) -> Result<(), TrialistError> {
    if state.scalars.career_num_players == 0 {
        return Err(TrialistError::NoPlayers);
    }
    let [country, _] = state.scalars.sel_team_number.to_be_bytes();
    let counted = state.scalars.num_selected_teams_inner;
    let reachable = usize::from(counted.max(1));
    let of_country = |at: usize| {
        state
            .teams
            .selected
            .get(at)
            .map(|record| record[0] == country)
    };
    if !(0..reachable).any(|at| of_country(at) == Some(true)) {
        return Err(TrialistError::NoCountryTeam);
    }
    let team = loop {
        let at = draw(rng, counted);
        let record = state
            .teams
            .selected
            .get(at)
            .ok_or(TrialistError::Team(at))?;
        if record[0] == country {
            break MatchTeam::selected(record);
        }
    };
    let drawn_price = team.price(usize::from(rng.rand2() & PLAYER_MASK));
    let mut roll = low_word((u32::from(rng.rand2()) * PERCENT) >> DRAW_SHIFT);
    let (least, step) = DRAW_PERCENT;
    let mut adjust = least;
    for &chance in &TRIALIST_DISTRIBUTION {
        if roll < u16::from(chance) {
            break;
        }
        roll -= u16::from(chance);
        adjust += step;
    }
    let club = state.club_team()?;
    let prices = std::array::from_fn(|record| club.price(record).cast_unsigned());
    let average = average_price(&prices).cast_signed();
    let mut factor = average.wrapping_mul(2).wrapping_add(adjust);
    if !(0..=MOST_FACTOR).contains(&factor) {
        factor = factor.wrapping_sub(adjust);
    }
    let price = i16::from(drawn_price).cast_unsigned();
    let scaled = u32::from(factor.cast_unsigned()) * u32::from(price);
    let level = low_word(scaled / PERCENT) / PRICE_STEPS;
    apply_level(players, slot, level);
    Ok(())
}

/// The skills of a trialist of record `slot` in `players` by his `level`, clamped to 0 to 15
/// (as a signed word): his position's template and bits (a goalkeeper his template's price
/// alone), his price his skills' sum (`careerInitTrialistAttributes`' end).
fn apply_level(players: &mut MatchTeam, slot: usize, level: u16) {
    let level = if level.cast_signed() < 0 {
        0
    } else {
        level.min(LEVELS)
    };
    let position = usize::from(players.position_and_face(slot) >> POSITION_SHIFT);
    let at = usize::from(level) * LEVEL_LEN + position * POSITION_LEN;
    let template: [u8; POSITION_LEN] = TRIALIST_TEMPLATES[at..at + POSITION_LEN]
        .try_into()
        .expect("four bytes");
    let masks: [u8; POSITION_LEN] = TRIALIST_MASKS
        [position * POSITION_LEN..(position + 1) * POSITION_LEN]
        .try_into()
        .expect("four bytes");
    let skills = u32::from_be_bytes(template);
    let (bytes, total) = if position == 0 {
        ([0; POSITION_LEN], template[POSITION_LEN - 1])
    } else {
        let total = (0..SKILL_NIBBLES).fold(0u8, |total, nibble| {
            total.wrapping_add(low_word(skills >> (NIBBLE_BITS * nibble)).to_le_bytes()[0] & NIBBLE)
        });
        ((skills | u32::from_be_bytes(masks)).to_be_bytes(), total)
    };
    players.set_price(slot, total.cast_signed());
    players.set_skills(slot, bytes);
}

/// The level of another club's trialist of position `position` (`careerInitTrialistAttributes`,
/// another club's path): the average price of team `team`'s players of his position among its
/// 16 places (`GetPlayerAtIndex`), a third, at most 15, and a draw of -1 to 2 more.
fn other_level<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    team: u16,
    position: u8,
    rng: &mut Rng,
) -> Result<u16, TrialistError> {
    let (mut total, mut count): (u16, u16) = (0, 0);
    for place in (0..PLACES).rev() {
        let player = player_at(state, reader, team, place)?;
        let bytes = player_record(state, player).ok_or(TrialistError::Record(player.record))?;
        if bytes[FACE_AT] >> POSITION_SHIFT == position {
            total = total.wrapping_add(u16::from(bytes[PRICE_AT]));
            count += 1;
        }
    }
    if count == 0 {
        return Err(TrialistError::NoPlayers);
    }
    let average = i32::from(total.cast_signed()) / i32::from(count);
    let level = (low_word(average.cast_unsigned()) / PRICE_STEPS).min(LEVELS);
    let adjust = (rng.rand2() & LEVEL_DRAW).cast_signed() - 1;
    Ok(level.cast_signed().wrapping_add(adjust).cast_unsigned())
}

/// Another club's player of record `slot` made a trialist of team `team`
/// (`Career_ConvertPlayerToTrialistFromName`, another club's path): his origin (from the
/// career's other teams of the team's country, not the team), his name, his goals and statuses
/// cleared, his skills by his team's players of his position (`other_level`); then into the
/// career pool (`add_pool_player`), one more of the transfer pool's slots used. The team's
/// players are those upstream's `GetPlayer` reaches ([`player_of`]): the team read, its file's
/// when it is not held.
///
/// The club's own (`team` the club's number) takes the club's path ([`convert_to_trialist`]).
///
/// # Errors
///
/// A [`TrialistError`]; the state is left (the generator moved).
pub fn convert_other_to_trialist<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    (team, slot): (u16, usize),
    rng: &mut Rng,
) -> Result<(), TrialistError> {
    if team == state.scalars.sel_team_number {
        return convert_to_trialist(state, reader.numbering, slot, rng);
    }
    let mut next = state.clone();
    let player = player_of(&mut next, reader, team, slot)?;
    if slot >= PLACES_RECORDS {
        return Err(TrialistError::Record(slot));
    }
    let [country, _] = team.to_be_bytes();
    let found = origin(&next, reader.numbering, (team, country), rng)?;
    let record = next
        .held_record(player.team)
        .ok_or(TrialistError::Record(slot))?;
    let mut players = MatchTeam::selected(record);
    players.set_nationality(slot, found.nationality.cast_signed());
    players.set_position_and_face(
        slot,
        (players.position_and_face(slot) & !FACE_MASK) | found.face,
    );
    for (at, &letter) in found.name.iter().chain(&[0]).enumerate() {
        players.set_name_byte(slot, at, letter);
    }
    for column in 0..GOALS_COLUMNS {
        players.set_goals(slot, column, 0);
    }
    players.set_cards_injuries(slot, 0);
    let position = players.position_and_face(slot) >> POSITION_SHIFT;
    let level = other_level(&mut next, reader, team, position, rng)?;
    apply_level(&mut players, slot, level);
    let image: [u8; RECORD_LEN] = players.image().try_into().expect("a record");
    *next
        .held_record_mut(player.team)
        .ok_or(TrialistError::Record(slot))? = image;
    let start = FIRST_PLAYER + slot * PLAYER_LEN;
    let bytes: [u8; PLAYER_LEN] = image[start..start + PLAYER_LEN]
        .try_into()
        .expect("a player");
    let ordinal = u8::try_from(slot).expect("a team's record");
    add_pool_player(&mut next, (team, ordinal), &bytes)?;
    next.scalars.transfer_pool_slots_used = next.scalars.transfer_pool_slots_used.wrapping_add(1);
    *state = next;
    Ok(())
}

/// The low word of `value`.
fn low_word(value: u32) -> u16 {
    let [low, high, _, _] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Contests, Markets, Parked, SeasonTotals, Teams};
    use openswos_career_save_resource::CareerScalars;
    use openswos_rng::Generator;
    use openswos_sim::CAREER_RECORD_LEN;
    use openswos_world_rules_resource::SecondFile;

    /// The club's country, its number.
    const COUNTRY: u8 = 0x0A;

    /// See [`COUNTRY`].
    const CLUB: u16 = 0x0A01;

    /// Another country, and a second file of the club's.
    const OTHER: u8 = 0x0B;

    /// See [`OTHER`].
    const SECOND: u8 = 0xC6;

    /// The club's player made a trialist.
    const SLOT: usize = 3;

    /// The players' nationality: the first's, the others' by their slot after it.
    const NATIONALITY: i8 = 5;

    /// A striker's position bits, a defender's.
    const STRIKER: u8 = 7 << POSITION_SHIFT;

    /// See [`STRIKER`].
    const DEFENDER: u8 = 3 << POSITION_SHIFT;

    /// The seeds the draws are tried with.
    const SEEDS: u8 = 64;

    /// The face's bits' shift in a player's position and face.
    const FACE_SHIFT: u8 = 3;

    /// The players a selected team's record holds.
    const PLAYERS: usize = 16;

    /// A team's record of `country` and `ordinal`, its players named by `names` in turn; each
    /// player's nationality by his slot, his face's bits by his slot's low two bits.
    fn team(country: u8, ordinal: u8, names: &[&[u8]]) -> [u8; RECORD_LEN] {
        let mut record = [0; RECORD_LEN];
        record[0] = country;
        record[1] = ordinal;
        let mut team = MatchTeam::selected(&record);
        for slot in 0..PLAYERS {
            let at = u8::try_from(slot).expect("a slot");
            team.set_nationality(slot, NATIONALITY + at.cast_signed());
            team.set_position_and_face(slot, STRIKER | (at << FACE_SHIFT & FACE_MASK) | ON_LOAN);
        }
        let mut record: [u8; RECORD_LEN] = team.image().try_into().expect("a record");
        for (slot, name) in names.iter().cycle().take(PLAYERS).enumerate() {
            let at = FIRST_PLAYER + slot * PLAYER_LEN + NAME_AT;
            record[at..at + name.len()].copy_from_slice(name);
        }
        record
    }

    /// The club's career: its selected teams `selected`, no transfer market's, sixteen players.
    fn state(selected: Vec<[u8; RECORD_LEN]>) -> CareerState {
        let scalars = CareerScalars {
            sel_team_number: CLUB,
            num_selected_teams_inner: u16::try_from(selected.len()).expect("few"),
            career_num_players: u16::try_from(PLAYERS).expect("sixteen"),
            current_match_players: (0..=u8::try_from(CAREER_LINE_UP - 1).expect("a place"))
                .collect(),
            ..CareerScalars::default()
        };
        let [country, ordinal] = CLUB.to_be_bytes();
        let mut club = [0; CAREER_RECORD_LEN];
        club[0] = country;
        club[1] = ordinal;
        CareerState {
            scalars,
            club: Box::new(club),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams {
                selected: selected.into(),
                tmd: Vec::new().into(),
                current: Box::new([0; CAREER_RECORD_LEN]),
                file: None,
                parked: Parked::default(),
            },
            contests: Contests::default(),
            seasons: Vec::new().into(),
            world: Default::default(),
        }
    }

    /// A numbering of no second files.
    fn numbering() -> TeamNumbering {
        TeamNumbering::of_second_files(Vec::new())
    }

    /// A generator at `seed`.
    fn rng(seed: u8) -> Rng {
        let mut rng = Rng::default();
        rng.secondary = Generator::new(seed, seed);
        rng
    }

    /// The names of the origins drawn from `state` at each seed.
    fn names(state: &CareerState) -> Vec<Vec<u8>> {
        (0..SEEDS)
            .map(|seed| {
                origin(state, &numbering(), (CLUB, COUNTRY), &mut rng(seed))
                    .expect("an origin")
                    .name
            })
            .collect()
    }

    #[test]
    fn a_draw_scales_the_generator_s_value_below_its_count() {
        let mut rng = Rng::default();
        rng.fixed = Some(0x80);
        assert_eq!(draw(&mut rng, 6), 3);
        assert_eq!(draw(&mut rng, 0), 0);
        rng.fixed = Some(u8::MAX);
        assert_eq!(draw(&mut rng, 6), 5);
    }

    #[test]
    fn a_low_word_is_a_value_s_low_sixteen_bits() {
        assert_eq!(low_word(0x1234_5678), 0x5678);
        assert_eq!(low_word(u32::MAX), u16::MAX);
    }

    #[test]
    fn a_team_drawn_is_of_the_club_s_country_and_not_the_club() {
        let [_, club] = CLUB.to_be_bytes();
        let state = state(vec![
            team(COUNTRY, club, &[b"AB CD"]),
            team(OTHER, 2, &[b"AB CD"]),
            team(COUNTRY, 2, &[b"AB CD"]),
        ]);
        for seed in 0..SEEDS {
            assert_eq!(
                pick_team(&state, &numbering(), (CLUB, COUNTRY), &mut rng(seed)),
                Ok(HeldTeam::Selected(2))
            );
        }
    }

    #[test]
    fn a_second_file_s_team_is_of_its_country() {
        let state = state(vec![team(OTHER, 2, &[b"AB"]), team(SECOND, 1, &[b"AB"])]);
        let numbering = TeamNumbering::of_second_files(vec![SecondFile {
            country: TeamFileNumber(COUNTRY),
            file: TeamFileNumber(SECOND),
        }]);
        for seed in 0..SEEDS {
            assert_eq!(
                pick_team(&state, &numbering, (CLUB, COUNTRY), &mut rng(seed)),
                Ok(HeldTeam::Selected(1))
            );
        }
    }

    #[test]
    fn a_transfer_market_s_team_is_drawn_first() {
        let mut state = state(vec![team(COUNTRY, 2, &[b"AB"])]);
        state.teams.tmd = vec![team(COUNTRY, 3, &[b"AB"])].into();
        state.scalars.tmd_team_count = 1;
        let mut drawn = rng(0);
        let mut expected = drawn.clone();
        expected.rand2();
        assert_eq!(
            pick_team(&state, &numbering(), (CLUB, COUNTRY), &mut drawn),
            Ok(HeldTeam::Tmd(0))
        );
        assert_eq!(drawn, expected);
    }

    #[test]
    fn after_its_retries_the_last_team_drawn_is_taken() {
        let teams = 3;
        let state = state(vec![team(OTHER, 2, &[b"AB"]); teams]);
        let mut drawn = rng(SEEDS);
        let mut expected = drawn.clone();
        let count = u16::try_from(teams).expect("few");
        let last = (0..=RETRIES).map(|_| draw(&mut expected, count)).last();
        assert_eq!(
            pick_team(&state, &numbering(), (CLUB, COUNTRY), &mut drawn).ok(),
            last.map(HeldTeam::Selected)
        );
        assert_eq!(drawn, expected);
    }

    #[test]
    fn a_draw_past_the_teams_held_is_refused() {
        let mut state = state(Vec::new());
        state.scalars.num_selected_teams_inner = 4;
        let mut rng = Rng::default();
        rng.fixed = Some(0x80);
        assert_eq!(
            pick_team(&state, &numbering(), (CLUB, COUNTRY), &mut rng),
            Err(TrialistError::Team(2))
        );
    }

    #[test]
    fn an_origin_is_a_first_name_and_another_s_last_word() {
        let state = state(vec![team(COUNTRY, 2, &[b"AB CD EF"])]);
        assert!(names(&state).iter().all(|name| name == b"AB EF"));
    }

    #[test]
    fn an_origin_s_nationality_and_face_are_the_last_drawn_player_s() {
        let state = state(vec![team(COUNTRY, 2, &[b"AB CD"])]);
        let mut differ = false;
        for seed in 0..SEEDS {
            let mut replay = rng(seed);
            replay.rand2();
            let first = replay.rand2() & PLAYER_MASK;
            replay.rand2();
            let last = replay.rand2() & PLAYER_MASK;
            differ |= first != last;
            let at = u8::try_from(last).expect("a slot");
            assert_eq!(
                origin(&state, &numbering(), (CLUB, COUNTRY), &mut rng(seed)),
                Ok(Origin {
                    name: b"AB CD".to_vec(),
                    nationality: (NATIONALITY + at.cast_signed()).cast_unsigned(),
                    face: at << FACE_SHIFT & FACE_MASK,
                })
            );
        }
        assert!(differ, "some seeds draw two players");
    }

    #[test]
    fn a_removed_player_s_name_is_drawn_again() {
        let state = state(vec![team(COUNTRY, 2, &[b"*AB CD", b"EF GH"])]);
        assert!(names(&state).iter().all(|name| name == b"EF GH"));
    }

    #[test]
    fn a_last_name_of_one_word_is_drawn_again() {
        let state = state(vec![team(COUNTRY, 2, &[b"AB CD", b"SOLO"])]);
        let names = names(&state);
        assert!(names.iter().all(|name| name == b"AB CD" || name == b"SOLO"));
        assert!(names.iter().any(|name| name == b"AB CD"));
        assert!(names.iter().any(|name| name == b"SOLO"));
    }

    #[test]
    fn a_last_name_led_by_its_only_space_is_drawn_again() {
        let state = state(vec![team(COUNTRY, 2, &[b"AB CD", b" EF"])]);
        let names = names(&state);
        assert!(names.iter().all(|name| name == b"AB CD" || name == b" CD"));
        assert!(names.iter().any(|name| name == b" CD"));
    }

    #[test]
    fn a_name_of_one_word_is_taken_up_to_its_most_letters() {
        let most = [b'A'; NAME_MOST];
        let state_of = |letters: usize| state(vec![team(COUNTRY, 2, &[&most[..letters]])]);
        assert!(
            names(&state_of(NAME_MOST - 1))
                .iter()
                .all(|name| name == &most[1..])
        );
        assert_eq!(
            origin(
                &state_of(NAME_MOST),
                &numbering(),
                (CLUB, COUNTRY),
                &mut rng(0)
            ),
            Err(TrialistError::NoName)
        );
    }

    #[test]
    fn a_name_past_its_record_is_refused() {
        let mut record = team(COUNTRY, 2, &[b"AB"]);
        record[FIRST_PLAYER..].fill(b'A');
        assert_eq!(
            origin(
                &state(vec![record]),
                &numbering(),
                (CLUB, COUNTRY),
                &mut rng(0)
            ),
            Err(TrialistError::Name)
        );
    }

    /// The club's career with its player [`SLOT`] a striker of goals, cards, a price, skills,
    /// form and a face, a trialist and in form, not on loan.
    fn played() -> CareerState {
        let mut state = state(vec![team(COUNTRY, 2, &[b"AB CD EF"])]);
        let mut club = state.club_team().expect("the club");
        for column in 0..GOALS_COLUMNS {
            club.set_goals(SLOT, column, 2);
        }
        club.set_cards_injuries(SLOT, 0x05);
        club.set_price(SLOT, 20);
        club.set_passing(SLOT, 0x03);
        club.set_velocity_heading(SLOT, 0x45);
        club.set_form(SLOT, 7);
        club.set_position_and_face(
            SLOT,
            STRIKER | FACE_MASK | (OWN_TRIALIST_CLEARED & !ON_LOAN),
        );
        state.set_club(&club).expect("the club set");
        state
    }

    /// The club's player [`SLOT`]'s name.
    fn name(club: &MatchTeam) -> Vec<u8> {
        (0..NAME_MOST)
            .map(|at| club.name_byte(SLOT, at))
            .take_while(|&byte| byte != 0)
            .collect()
    }

    #[test]
    fn a_trialist_is_his_origin_cleared_and_on_loan() {
        let mut state = played();
        let mut drawn = rng(SEEDS);
        let mut expected = drawn.clone();
        let found = origin(&state, &numbering(), (CLUB, COUNTRY), &mut expected).expect("found");
        generate_trialist(&mut state, &numbering(), SLOT, &mut drawn).expect("a trialist");
        assert_eq!(drawn, expected);
        let club = state.club_team().expect("the club");
        assert_eq!(name(&club), found.name);
        assert_eq!(club.nationality(SLOT).cast_unsigned(), found.nationality);
        assert_eq!(
            club.position_and_face(SLOT),
            STRIKER | found.face | OWN_TRIALIST_CLEARED
        );
        assert!((0..GOALS_COLUMNS).all(|column| club.goals(SLOT, column) == 0));
        assert_eq!(club.cards_injuries(SLOT), 0);
        assert_eq!(club.price(SLOT), 0);
        assert_eq!(club.form(SLOT), 0);
        assert_eq!(club.skills(SLOT), [0; POSITION_LEN]);
    }

    #[test]
    fn a_trialist_of_the_club_the_menus_show_is_the_current_team_s() {
        let mut state = played();
        state.scalars.current_team_number = CLUB;
        *state.teams.current = *state.club;
        let club = state.club.clone();
        generate_trialist(&mut state, &numbering(), SLOT, &mut rng(0)).expect("a trialist");
        assert_eq!(state.club, club);
        let current = state.club_players().expect("the current team");
        assert_eq!(name(&current), b"AB EF");
        assert_eq!(current.price(SLOT), 0);
    }

    #[test]
    fn an_own_trialist_has_a_trialist_s_form_and_his_level_s_skills() {
        for (position, seed) in [(0, 0), (DEFENDER, SEEDS)] {
            let mut state = played();
            let mut club = state.club_team().expect("the club");
            club.set_position_and_face(SLOT, position | OWN_TRIALIST_CLEARED);
            state.set_club(&club).expect("the club set");
            convert_to_trialist(&mut state, &numbering(), SLOT, &mut rng(seed))
                .expect("a trialist");
            let club = state.club_team().expect("the club");
            assert_eq!(club.form(SLOT), TRIALIST.cast_signed());
            assert_eq!(club.position_and_face(SLOT) & !FACE_MASK, position);
            assert_eq!(club.name_byte(SLOT, 0), b'A');
            assert!((0..GOALS_COLUMNS).all(|column| club.goals(SLOT, column) == 0));
            // Every price 0: the first level's template.
            let at = usize::from(position >> POSITION_SHIFT) * POSITION_LEN;
            let template = &TRIALIST_TEMPLATES[at..at + POSITION_LEN];
            if position == 0 {
                assert_eq!(club.skills(SLOT), [0; POSITION_LEN]);
                assert_eq!(club.price(SLOT).cast_unsigned(), template[POSITION_LEN - 1]);
            } else {
                let masks = &TRIALIST_MASKS[at..at + POSITION_LEN];
                let skills: Vec<u8> = template.iter().zip(masks).map(|(t, m)| t | m).collect();
                assert_eq!(club.skills(SLOT).to_vec(), skills);
                let total: u8 = template
                    .iter()
                    .flat_map(|&byte| [byte >> NIBBLE_BITS, byte & NIBBLE])
                    .skip(1)
                    .sum();
                assert_eq!(club.price(SLOT).cast_unsigned(), total);
            }
        }
    }

    #[test]
    fn an_own_trialist_needs_players_and_a_team_of_the_club_s_country() {
        let mut none = played();
        none.scalars.career_num_players = 0;
        let before = none.clone();
        assert_eq!(
            convert_to_trialist(&mut none, &numbering(), SLOT, &mut rng(0)),
            Err(TrialistError::NoPlayers)
        );
        assert_eq!(none, before);
        let mut abroad = played();
        abroad.teams.selected = vec![team(OTHER, 2, &[b"AB CD"])].into();
        assert_eq!(
            convert_to_trialist(&mut abroad, &numbering(), SLOT, &mut rng(0)),
            Err(TrialistError::NoCountryTeam)
        );
    }

    #[test]
    fn a_record_past_the_club_s_is_refused() {
        let mut state = played();
        let before = state.clone();
        assert_eq!(
            generate_trialist(&mut state, &numbering(), CAREER_LINE_UP, &mut rng(0)),
            Err(TrialistError::Record(CAREER_LINE_UP))
        );
        assert_eq!(state, before);
    }
}
