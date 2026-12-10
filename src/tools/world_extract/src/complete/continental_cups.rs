//! A completed world's other confederations' club cups (`rules/continental_cups.json`): its
//! baked spec (src/world_data.c `kWorld2627ContiSpec`, the SWOS 96/97 Mod's `CT_SPEC`, read as
//! src/world_conti.c `parse` walks it) and its cups' table (`kWorld2627ContiCups`), field for
//! field. A cup's header's three bytes past its rounds' count and a guest's or a first holder's
//! fourth byte are read by nothing: they are left out.

use openswos_competitions_json_resource::SymbolId;
use openswos_oracle::tables::{BakedConti, BakedContiCup};
use openswos_world_rules_resource::{
    AccessClub, AccessEntrant, AccessPlace, Association, AssociationRule, Club, Confederation,
    ContinentalClub, ContinentalCup, ContinentalCups, ContinentalRound, Draw, ForcedEntry,
    ForcedPlaces, ForcedRound, HolderOf, HolderPlace, RankedClub, RoundKind, Route, TieLevel,
};

use crate::error::ExtractError;

/// The competition id of the career club's tie's contest (upstream include/comp_identity.h
/// `COMPID_contiTie`: an enumerator the oracle cannot read).
const TIE_COMP_ID: u8 = 242;

/// The competition id of its cup's main round's contest (`COMPID_contiMain`).
const MAIN_COMP_ID: u8 = 243;

/// The tournament whose record a main round's group stage's is written over (upstream
/// src/conti_season.c `make_main`'s `_euroCup`).
const GROUPS_TEMPLATE: &str = "_euroCup";

/// The cup whose record a main knockout round's is written over (`make_main`'s
/// `_cupWinnersCup`).
const KNOCKOUT_TEMPLATE: &str = "_cupWinnersCup";

/// The bytes of a cup's header: its rounds' count, then three read by nothing.
const CUP_HEADER: usize = 4;

/// The bytes of a round (`CT_RB`).
const ROUND_BYTES: usize = 24;

/// The bytes of an access place, a holder's place, a ranked club.
const ENTRY_BYTES: usize = 4;

/// The bytes of a guest club, a first holder.
const CLUB_BYTES: usize = 8;

/// The bytes of the world's team files' bitmap.
const WORLD_FILES_BYTES: usize = 32;

/// The bits of a byte.
const BYTE_BITS: u8 = 8;

/// A route byte of none (`CT_NONE`).
const OUT: u8 = 0xFF;

/// A route byte of the cup won (`CT_CHAMP`).
const CHAMPION: u8 = 0xFE;

/// A route byte's cup's shift; its round's bits.
const CUP_SHIFT: u32 = 4;

/// See [`CUP_SHIFT`].
const ROUND_MASK: u8 = 0x0F;

/// An access place's association byte of a guest's place.
const GUEST: u8 = 0xFE;

/// An access code of the champion, the cup winner.
const CHAMPION_CODE: u8 = 0;

/// See [`CHAMPION_CODE`].
const CUP_WINNER_CODE: u8 = 1;

/// The access codes of a league place (`2..=CT_NL`).
const PLACES: std::ops::RangeInclusive<u8> = 2..=32;

/// The access codes of the next club, the Apertura's and the Clausura's champions (`C_NEXT`,
/// `C_AP`, `C_CL`).
const NEXT_CODE: u8 = 0x40;

/// See [`NEXT_CODE`].
const APERTURA_CODE: u8 = 0x41;

/// See [`NEXT_CODE`].
const CLAUSURA_CODE: u8 = 0x42;

/// A holder's place's cup of the UEFA Champions League's holder.
const UEFA_HOLDER: u8 = 0xFF;

/// A holder's place's round byte's flags: its own place, even editions only, odd ones only;
/// its round's bits.
const OWN: u8 = 0x80;

/// See [`OWN`].
const EVEN_ONLY: u8 = 0x40;

/// See [`OWN`].
const ODD_ONLY: u8 = 0x20;

/// See [`OWN`].
const HOLDER_ROUND: u8 = 0x1F;

/// An association's region of none.
const NO_REGION: u8 = 0xFF;

/// A club word of none, besides 0.
const NO_CLUB: u16 = 0xFFFF;

/// The forced entry's round byte's flag: in the place of an entrant.
const REPLACING: u8 = 0x80;

/// The bytes past the cups' contest ids: the forced group place, the second forced cup and
/// round.
const FORCED_BYTES: usize = 3;

/// The rounds' kinds by their code (`K_*`).
const KINDS: [RoundKind; 2] = [RoundKind::Knockout, RoundKind::Groups];

/// The tie levels by their code.
const LEVELS: [TieLevel; 4] = [
    TieLevel::Penalties,
    TieLevel::ExtraTime,
    TieLevel::AwayGoals,
    TieLevel::AwayGoalsExtraTime,
];

/// The draws by their code (`D_*`).
const DRAWS: [Draw; 9] = [
    Draw::Order,
    Draw::Pots2,
    Draw::SamePairs,
    Draw::Seed12,
    Draw::Bracket,
    Draw::Groups,
    Draw::Cross,
    Draw::Slot,
    Draw::Place,
];

/// The association rules by their code (`A_*`).
const RULES: [AssociationRule; 3] = [
    AssociationRule::Any,
    AssociationRule::No,
    AssociationRule::NoVia,
];

/// The confederations by their code (`WORLD_CONF_*`).
const CONFEDERATIONS: [Confederation; 6] = [
    Confederation::Conmebol,
    Confederation::Concacaf,
    Confederation::Afc,
    Confederation::Caf,
    Confederation::Ofc,
    Confederation::Fifa,
];

/// The world's other confederations' cups, none for a world without any.
///
/// # Errors
///
/// [`ExtractError::ContinentalCup`] for a spec that does not read as the Mod's, or a code the
/// file has no name for.
pub(super) fn continental_cups(
    baked: Option<&BakedConti>,
) -> Result<Option<ContinentalCups>, ExtractError> {
    let Some(baked) = baked else {
        return Ok(None);
    };
    let mut spec = Reader {
        bytes: &baked.spec,
        at: 0,
    };
    let [cups_count, associations_count, forced_cup, forced_round] = spec.array()?;
    let rounds = (0..cups_count)
        .map(|_| {
            let [count, ..] = spec.array::<CUP_HEADER>()?;
            (0..count)
                .map(|_| round(spec.array()?))
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()?;
    let access = (0..spec.word()?)
        .map(|_| access_place(spec.array()?))
        .collect::<Result<_, _>>()?;
    let holders = (0..spec.byte()?)
        .map(|_| holder_place(spec.array()?))
        .collect::<Result<_, _>>()?;
    let files = spec.take(usize::from(associations_count))?.to_vec();
    let ranking = (0..spec.word()?)
        .map(|_| {
            let [low, high, points_low, points_high] = spec.array::<ENTRY_BYTES>()?;
            Ok(RankedClub {
                club: club(low, high),
                points: u16::from_le_bytes([points_low, points_high]),
            })
        })
        .collect::<Result<_, ExtractError>>()?;
    let guests = (0..spec.word()?)
        .map(|_| Ok(continental_club(spec.array()?)))
        .collect::<Result<_, ExtractError>>()?;
    let regions = spec.take(usize::from(associations_count))?.to_vec();
    let world_files = world_files(spec.array::<WORLD_FILES_BYTES>()?);
    let first_holders = (0..cups_count)
        .map(|_| {
            let bytes = spec.array::<CLUB_BYTES>()?;
            let [low, high, ..] = bytes;
            let word = u16::from_le_bytes([low, high]);
            Ok((word != 0 && word != NO_CLUB).then(|| continental_club(bytes)))
        })
        .collect::<Result<Vec<_>, ExtractError>>()?;
    let contest_ids = spec.take(usize::from(cups_count))?.to_vec();
    let [group_place, second_cup, second_round] = spec.array::<FORCED_BYTES>()?;
    if spec.at != spec.bytes.len() {
        return Err(error(&format!(
            "{} bytes past the spec's",
            spec.bytes.len() - spec.at
        )));
    }
    if baked.cups.len() != usize::from(cups_count) {
        return Err(error(&format!(
            "{} cups in the table, {cups_count} in the spec",
            baked.cups.len()
        )));
    }
    let cups = baked
        .cups
        .iter()
        .zip(rounds)
        .zip(first_holders.into_iter().zip(contest_ids))
        .map(|((cup, rounds), (first_holder, contest_id))| {
            continental_cup(cup, rounds, first_holder, contest_id)
        })
        .collect::<Result<_, _>>()?;
    let entry = (forced_cup < cups_count).then_some(ForcedEntry {
        at: ForcedRound {
            cup: forced_cup,
            round: forced_round & ROUND_MASK,
        },
        replacing: forced_round & REPLACING != 0,
    });
    let second = (second_cup < cups_count).then_some(ForcedRound {
        cup: second_cup,
        round: second_round & ROUND_MASK,
    });
    let group_place = (group_place != 0).then_some(group_place);
    let forced =
        (entry.is_some() || second.is_some() || group_place.is_some()).then_some(ForcedPlaces {
            entry,
            second,
            group_place,
        });
    Ok(Some(ContinentalCups {
        tie_comp_id: TIE_COMP_ID,
        main_comp_id: MAIN_COMP_ID,
        groups_template: SymbolId(GROUPS_TEMPLATE.to_owned()),
        knockout_template: SymbolId(KNOCKOUT_TEMPLATE.to_owned()),
        associations: files
            .into_iter()
            .zip(regions)
            .map(|(file, region)| Association {
                file,
                region: (region != NO_REGION).then_some(region),
            })
            .collect(),
        cups,
        access,
        holders,
        ranking,
        guests,
        world_files,
        forced,
    }))
}

/// The spec's bytes, read from the first on.
struct Reader<'a> {
    /// The bytes.
    bytes: &'a [u8],
    /// The next one's index.
    at: usize,
}

impl Reader<'_> {
    /// The next `count` bytes.
    fn take(&mut self, count: usize) -> Result<&[u8], ExtractError> {
        let taken = self.bytes.get(self.at..self.at + count).ok_or_else(|| {
            error(&format!(
                "the spec ends before its byte {}",
                self.at + count
            ))
        })?;
        self.at += count;
        Ok(taken)
    }

    /// The next `N` bytes.
    fn array<const N: usize>(&mut self) -> Result<[u8; N], ExtractError> {
        let mut array = [0; N];
        array.copy_from_slice(self.take(N)?);
        Ok(array)
    }

    /// The next byte.
    fn byte(&mut self) -> Result<u8, ExtractError> {
        let [byte] = self.array()?;
        Ok(byte)
    }

    /// The next little-endian word.
    fn word(&mut self) -> Result<u16, ExtractError> {
        Ok(u16::from_le_bytes(self.array()?))
    }
}

/// A club of the Mod's team word's bytes (its file low, its ordinal high).
const fn club(file: u8, ordinal: u8) -> Club {
    Club { file, ordinal }
}

/// A guest club's or a first holder's bytes: its word, its association, a byte read by
/// nothing, its strength.
fn continental_club(bytes: [u8; CLUB_BYTES]) -> ContinentalClub {
    let [low, high, association, _, strength @ ..] = bytes;
    ContinentalClub {
        club: club(low, high),
        association,
        strength: u32::from_le_bytes(strength),
    }
}

/// A round's bytes, field for field.
fn round(bytes: [u8; ROUND_BYTES]) -> Result<ContinentalRound, ExtractError> {
    let [
        kind,
        legs,
        level,
        neutral,
        draw,
        rule,
        groups,
        group_size,
        grounds,
        month,
        winners,
        losers,
        first,
        second,
        third,
        fourth,
        holder_first,
        main,
        field,
        league_stage,
        league_stage_to,
        limited_place,
        limited_count,
        no_fill,
    ] = bytes;
    Ok(ContinentalRound {
        kind: coded(&KINDS, kind, "round kind")?,
        legs,
        level: coded(&LEVELS, level, "tie level")?,
        neutral: flag(neutral, "neutral")?,
        draw: coded(&DRAWS, draw, "draw")?,
        rule: coded(&RULES, rule, "association rule")?,
        groups,
        group_size,
        grounds,
        month,
        winners: route(winners),
        losers: route(losers),
        places: [first, second, third, fourth].map(route),
        holder_first: flag(holder_first, "holder first")?,
        main: flag(main, "main round")?,
        field,
        league_stage,
        league_stage_to: route(league_stage_to),
        limited_place,
        limited_count,
        no_fill: flag(no_fill, "no fill")?,
    })
}

/// A route byte.
const fn route(byte: u8) -> Route {
    match byte {
        OUT => Route::Out,
        CHAMPION => Route::Champion,
        round => Route::Round {
            cup: round >> CUP_SHIFT,
            round: round & ROUND_MASK,
        },
    }
}

/// An access place's bytes: its association, cup, round and code.
fn access_place(
    [association, cup, round, code]: [u8; ENTRY_BYTES],
) -> Result<AccessPlace, ExtractError> {
    let entrant = if association == GUEST {
        AccessEntrant::Guest(code)
    } else {
        AccessEntrant::Association {
            association,
            club: match code {
                CHAMPION_CODE => AccessClub::Champion,
                CUP_WINNER_CODE => AccessClub::CupWinner,
                NEXT_CODE => AccessClub::Next,
                APERTURA_CODE => AccessClub::Apertura,
                CLAUSURA_CODE => AccessClub::Clausura,
                place if PLACES.contains(&place) => AccessClub::Place(place),
                other => return Err(error(&format!("an access code {other:#04x}"))),
            },
        }
    };
    Ok(AccessPlace {
        cup,
        round,
        entrant,
    })
}

/// A holder's place's bytes: whose holder, its cup, its round and flags, its slot.
fn holder_place([of, cup, round, slot]: [u8; ENTRY_BYTES]) -> Result<HolderPlace, ExtractError> {
    Ok(HolderPlace {
        of: if of == UEFA_HOLDER {
            HolderOf::Uefa
        } else {
            HolderOf::Cup(of)
        },
        cup,
        round: round & HOLDER_ROUND,
        own: round & OWN != 0,
        even_only: round & EVEN_ONLY != 0,
        odd_only: round & ODD_ONLY != 0,
        slot,
    })
}

/// The team files a bitmap's bits are set for.
fn world_files(bitmap: [u8; WORLD_FILES_BYTES]) -> Vec<u8> {
    bitmap
        .iter()
        .zip(0u8..)
        .flat_map(|(&bits, index)| {
            (0..BYTE_BITS)
                .filter(move |bit| bits & (1 << bit) != 0)
                .map(move |bit| index * BYTE_BITS + bit)
        })
        .collect()
}

/// A cup of its table's entry, its rounds, its first holder and its contest id byte.
fn continental_cup(
    cup: &BakedContiCup,
    rounds: Vec<ContinentalRound>,
    first_holder: Option<ContinentalClub>,
    contest_id: u8,
) -> Result<ContinentalCup, ExtractError> {
    Ok(ContinentalCup {
        names: cup.names.clone(),
        confederation: coded(&CONFEDERATIONS, cup.confederation, "confederation")?,
        rank: cup.rank,
        contest: flag(cup.contest, "contest")?,
        contest_id: (contest_id != 0).then_some(contest_id),
        round_names: cup.round_names,
        first_holder,
        rounds,
    })
}

/// The value of `code` in `values`, by its index.
fn coded<T: Copy>(values: &[T], code: u8, what: &str) -> Result<T, ExtractError> {
    values
        .get(usize::from(code))
        .copied()
        .ok_or_else(|| error(&format!("a {what} {code}")))
}

/// A byte of 0 or 1.
fn flag(byte: u8, what: &str) -> Result<bool, ExtractError> {
    match byte {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(error(&format!("a {what} flag {other}"))),
    }
}

/// The error of `what`.
fn error(what: &str) -> ExtractError {
    ExtractError::ContinentalCup(what.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-cup spec: a final of one round, an access place, a holder's place, one
    /// association, a ranked club, a guest, the world's files 0 and 9, no first holder, its
    /// contest id 198, no forced place.
    fn spec() -> Vec<u8> {
        let mut bytes = vec![1, 1, OUT, OUT];
        bytes.extend([1, 0, 0, 0]);
        bytes.extend([
            0, 1, 1, 1, 4, 0, 0, 0, 0, 5, CHAMPION, OUT, OUT, OUT, OUT, OUT, 0, 1, 2, 0, OUT, 0, 0,
            0,
        ]);
        bytes.extend([1, 0, 0, 0, 0, NEXT_CODE]);
        bytes.extend([1, UEFA_HOLDER, 0, EVEN_ONLY, 5]);
        bytes.push(43);
        bytes.extend([1, 0, 43, 2, 0x3F, 0x05]);
        bytes.extend([1, 0, 189, 0, 0, 0, 123, 0, 0, 0]);
        bytes.push(NO_REGION);
        let mut files = [0; WORLD_FILES_BYTES];
        files[0] = 1;
        files[1] = 2;
        bytes.extend(files);
        bytes.extend([0; CLUB_BYTES]);
        bytes.extend([198, 0, OUT, OUT]);
        bytes
    }

    /// The spec's table.
    fn table() -> Vec<BakedContiCup> {
        vec![BakedContiCup {
            names: ["INTERCONTINENTAL CUP".to_owned(), "INTERC. CUP".to_owned()],
            round_names: [8, 0, 0, 0, 0, 0, 0, 0],
            rank: 0,
            contest: 0,
            confederation: 5,
        }]
    }

    #[test]
    fn a_spec_reads_field_for_field() {
        let baked = BakedConti {
            spec: spec(),
            cups: table(),
        };
        let cups = continental_cups(Some(&baked))
            .expect("read")
            .expect("some cups");
        assert_eq!(cups.tie_comp_id, TIE_COMP_ID);
        assert_eq!(
            [&cups.groups_template.0, &cups.knockout_template.0],
            ["_euroCup", "_cupWinnersCup"]
        );
        assert_eq!(
            cups.associations,
            [Association {
                file: 43,
                region: None
            }]
        );
        let [cup] = cups.cups.as_slice() else {
            panic!("one cup");
        };
        assert_eq!(cup.confederation, Confederation::Fifa);
        assert_eq!(cup.contest_id, Some(198));
        assert!(!cup.contest);
        assert_eq!(cup.first_holder, None);
        let [final_round] = cup.rounds.as_slice() else {
            panic!("one round");
        };
        assert_eq!(final_round.winners, Route::Champion);
        assert_eq!(final_round.draw, Draw::Bracket);
        assert!(final_round.neutral && final_round.main);
        assert_eq!(
            cups.access,
            [AccessPlace {
                cup: 0,
                round: 0,
                entrant: AccessEntrant::Association {
                    association: 0,
                    club: AccessClub::Next
                }
            }]
        );
        assert_eq!(cups.holders[0].of, HolderOf::Uefa);
        assert!(cups.holders[0].even_only && !cups.holders[0].odd_only);
        assert_eq!(cups.ranking[0].club, club(43, 2));
        assert_eq!(cups.ranking[0].points, 0x053F);
        assert_eq!(cups.guests[0].strength, 123);
        assert_eq!(cups.world_files, [0, 9]);
        assert_eq!(cups.forced, None);
    }

    #[test]
    fn forced_places_read_when_set() {
        let mut bytes = spec();
        bytes[2] = 0;
        bytes[3] = REPLACING | 1;
        let last = bytes.len() - FORCED_BYTES;
        bytes[last..].copy_from_slice(&[3, 0, 2]);
        let baked = BakedConti {
            spec: bytes,
            cups: table(),
        };
        let cups = continental_cups(Some(&baked))
            .expect("read")
            .expect("some cups");
        assert_eq!(
            cups.forced,
            Some(ForcedPlaces {
                entry: Some(ForcedEntry {
                    at: ForcedRound { cup: 0, round: 1 },
                    replacing: true
                }),
                second: Some(ForcedRound { cup: 0, round: 2 }),
                group_place: Some(3),
            })
        );
    }

    #[test]
    fn a_spec_not_the_mod_s_is_refused() {
        let read = |spec: Vec<u8>, cups: Vec<BakedContiCup>| {
            continental_cups(Some(&BakedConti { spec, cups }))
        };
        let mut long = spec();
        long.push(0);
        assert!(read(long, table()).is_err(), "a byte past it");
        let mut short = spec();
        short.pop();
        assert!(read(short, table()).is_err(), "a byte short");
        let mut coded = spec();
        coded[CUP_HEADER + CUP_HEADER + 4] = 9;
        assert!(read(coded, table()).is_err(), "a draw of no name");
        assert!(read(spec(), Vec::new()).is_err(), "no cup in the table");
        assert_eq!(continental_cups(None).expect("none"), None);
    }
}
