//! A career's sections of 2026-11 (upstream src/save_format_json.c `SaveJson_WriteCareer`):
//! World 2026-27's 2026 Intercontinental Cup (`Ic2026State`, include/ic2026.h), the calendar's
//! retired rows' contest names (src/career_teams.c `RetiredRows_*`) and a season's competition
//! rows past the record's four (`SeasonExtraLine`, include/season_extra.h). Kept as written.

use openswos_save_json_resource::SaveString;
use serde::de::{SeqAccess, Visitor};
use serde::ser::SerializeTuple;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The 2026 Intercontinental Cup's state (World 2026-27's first season): the built tie's week,
/// the next round to decide, its tie built in slot 4, the career club's lines written, running,
/// the built tie's clubs, each round's winner (0 none).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ic2026 {
    /// The built tie's week.
    pub week: u8,
    /// The next round to decide: 0 the Derby, 1 the Challenger Cup, 2 the final, 3 done.
    pub stage: u8,
    /// The career club's tie built in slot 4.
    pub built: u8,
    /// The career club's lines of the rounds before the season written.
    pub lines_done: u8,
    /// Running (1 in World 2026-27's first season).
    pub season: u8,
    /// The built tie's first club.
    pub team_a: u16,
    /// Its second.
    pub team_b: u16,
    /// The Derby's, the Challenger Cup's and the final's winners.
    pub winners: [u16; 3],
}

/// A calendar row retired from its slot when another contest took it: its slot, season and date
/// key, its contest's long and short names (written `[slot, season, key, long, short]`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RetiredRow(pub u8, pub u8, pub u8, pub SaveString, pub SaveString);

/// A season's competition row past the record's four: its season, its competition's name, its
/// result code, and whether it was kept when another contest took its slot (`frozen`; none in
/// the saves written before it: `[season, name, code]`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SeasonExtraLine {
    /// The season.
    pub season: u8,
    /// The competition's name.
    pub name: SaveString,
    /// The result code (as the record's lines').
    pub code: i8,
    /// Kept when another contest took its slot (none in an older save).
    pub frozen: Option<u8>,
}

/// The members of a [`SeasonExtraLine`] written without `frozen`, with it.
const LINE_MEMBERS: (usize, usize) = (3, 4);

impl Serialize for SeasonExtraLine {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let members = if self.frozen.is_some() {
            LINE_MEMBERS.1
        } else {
            LINE_MEMBERS.0
        };
        let mut tuple = serializer.serialize_tuple(members)?;
        tuple.serialize_element(&self.season)?;
        tuple.serialize_element(&self.name)?;
        tuple.serialize_element(&self.code)?;
        if let Some(frozen) = self.frozen {
            tuple.serialize_element(&frozen)?;
        }
        tuple.end()
    }
}

impl<'de> Deserialize<'de> for SeasonExtraLine {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        /// The line's visitor: three members, or four.
        struct Line;

        impl<'de> Visitor<'de> for Line {
            type Value = SeasonExtraLine;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("[season, name, code] or [season, name, code, frozen]")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let missing = |at: usize| serde::de::Error::invalid_length(at, &self);
                let season = seq.next_element()?.ok_or_else(|| missing(0))?;
                let name = seq.next_element()?.ok_or_else(|| missing(1))?;
                let code = seq.next_element()?.ok_or_else(|| missing(2))?;
                let frozen = seq.next_element()?;
                if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                    return Err(serde::de::Error::invalid_length(LINE_MEMBERS.1 + 1, &self));
                }
                Ok(SeasonExtraLine {
                    season,
                    name,
                    code,
                    frozen,
                })
            }
        }

        deserializer.deserialize_seq(Line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{rejects, round_trip};

    #[test]
    fn the_intercontinental_cup_round_trips() {
        let cup: Ic2026 = round_trip(
            r#"{"week":12,"stage":1,"built":1,"lines_done":0,"season":1,"team_a":5123,"team_b":300,"winners":[300,0,0]}"#,
        );
        assert_eq!(cup.winners, [300, 0, 0]);
        assert!(rejects::<Ic2026>(r#"{"week":12}"#));
    }

    #[test]
    fn the_rows_round_trip_in_either_form() {
        let row: RetiredRow = round_trip(r#"[4,0,77,"SUPER CUP","S. CUP"]"#);
        assert_eq!((row.0, row.2), (4, 77));
        let line: SeasonExtraLine = round_trip(r#"[2,"CLAUSURA",1,0]"#);
        assert_eq!(line.frozen, Some(0));
        let older: SeasonExtraLine = round_trip(r#"[2,"CLAUSURA",1]"#);
        assert_eq!(older.frozen, None);
        assert!(rejects::<SeasonExtraLine>(r#"[2,"CLAUSURA"]"#));
        assert!(rejects::<SeasonExtraLine>(r#"[2,"CLAUSURA",1,0,9]"#));
    }
}
