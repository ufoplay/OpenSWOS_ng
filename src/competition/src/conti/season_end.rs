//! The season end's tables (upstream src/world_conti.c `rstr`, `add_club`, `ct_table_words`,
//! `ct_contest_id`, `ct_begin`, `ct_country`, `ct_go`): each country's final table and records
//! into the engine's tables, then the next edition of every cup for the career club.

use openswos_world_rules_resource::ContinentalCups;

use super::edition::ranking_points;
use super::{CLUBS, Conti, Input, LEAGUE_PLACES, SeenClub, record};
use openswos_team_resource::{
    PLAYER_RECORD_LEN as PLAYER_LEN, PLAYERS_PER_TEAM as PLAYERS, TEAM_RECORD_LEN as RECORD_LEN,
};

/// The records of a country's top division the season end gives, its first (`9`).
pub const TOP_RECORDS: usize = 9;

/// A record's first player's byte (`76`: the players fill its end).
const PLAYERS_AT: usize = RECORD_LEN - PLAYER_LEN * PLAYERS;

/// A player's price id's byte in his record (`32`).
const PRICE_AT: usize = 32;

/// No team word (`0xFFFF`).
const NO_WORD: u16 = 0xFFFF;

/// A team word's file's bits, its low byte (`& 0xFF`).
const FILE_MASK: u16 = 0xFF;

/// The seed's mix of the holders' season (`7919`, a prime).
const SEASON_MIX: u32 = 7919;

/// A club with no record of its own: as strong as the one above it × 15 / 16 (`ct_country`,
/// `ct_go`).
const BELOW_SHARE: u32 = 15;

/// See [`BELOW_SHARE`].
const BELOW_SCALE: u32 = 16;

/// A club's strength: its players' price ids summed (`rstr`).
#[must_use]
pub fn record_strength(record: &[u8; RECORD_LEN]) -> u32 {
    (0..PLAYERS)
        .map(|player| u32::from(record[PLAYERS_AT + PLAYER_LEN * player + PRICE_AT]))
        .sum()
}

/// A record's team word, the Mod's: its file, then its ordinal (its first two bytes).
fn record_word(record: &[u8; RECORD_LEN]) -> u16 {
    u16::from_le_bytes([record[0], record[1]])
}

/// Whether `word` is a club's: neither 0 nor [`NO_WORD`].
const fn is_club(word: u16) -> bool {
    word != 0 && word != NO_WORD
}

/// Cup `cup`'s group contest id in the Mod's exe (`ct_contest_id`), 0 none.
#[must_use]
pub fn contest_id(cups: &ContinentalCups, cup: usize) -> u8 {
    cups.cups
        .get(cup)
        .and_then(|cup| cup.contest_id)
        .unwrap_or(0)
}

impl Conti {
    /// The club of team word `id` (`add_club`): its number when seen, else appended while there
    /// is room, its ranking points the cups'; 0 none.
    fn add_club(&mut self, cups: &ContinentalCups, id: u16, association: u8, strength: u32) -> u16 {
        let count = usize::from(self.input.clubs_count);
        if let Some(index) = self.input.clubs[..count]
            .iter()
            .position(|club| club.id == id)
        {
            return u16::try_from(index + 1).unwrap_or_default();
        }
        if count >= CLUBS {
            return 0;
        }
        self.input.clubs[count] = SeenClub {
            id,
            association,
            strength,
            points: ranking_points(cups, id),
        };
        self.input.clubs_count += 1;
        self.input.clubs_count
    }

    /// A country's top division's final table, team words in place order
    /// (`ct_table_words`): its first [`LEAGUE_PLACES`], for the next [`Conti::country`].
    pub fn table_words(&mut self, words: &[u16]) {
        let count = words.len().min(LEAGUE_PLACES);
        self.work.table[..count].copy_from_slice(&words[..count]);
        self.work.table_count = count;
    }

    /// The season end's first country (`ct_begin`): this season's edition finished, its
    /// winners the next holders; the tables cleared (a table caught before kept).
    pub fn begin(&mut self, cups: &ContinentalCups) {
        self.finish(cups);
        self.input = Input::default();
    }

    /// A country of the season end, after its season (`ct_country`): its top division's first
    /// [`TOP_RECORDS`] records, `standing`, and its cup winner's, `cup_winner`.
    ///
    /// Its association is its champion's file's (none: nothing kept). Its league is the table
    /// caught, its champion first (a play-off's winner too), else its top records alone; a
    /// club's strength is its record's, one with no record a little weaker than the club above.
    /// Its cup winner, of its file, kept too. The table is used up.
    pub fn country(
        &mut self,
        cups: &ContinentalCups,
        standing: &[[u8; RECORD_LEN]; TOP_RECORDS],
        cup_winner: &[u8; RECORD_LEN],
    ) {
        let champion = record_word(&standing[0]);
        if !is_club(champion) {
            return;
        }
        let Some(association) = cups
            .associations
            .iter()
            .rposition(|association| u16::from(association.file) == champion & FILE_MASK)
        else {
            return;
        };
        let mut count = self.work.table_count;
        let at = self.work.table[..count]
            .iter()
            .rposition(|&word| word == champion);
        if let Some(at) = at {
            self.work.table.copy_within(..at, 1);
            self.work.table[0] = champion;
        }
        if count == 0 || at.is_none() {
            count = 0;
            for record in standing {
                let word = record_word(record);
                if !is_club(word) {
                    break;
                }
                self.work.table[count] = word;
                count += 1;
            }
        }
        let association_byte = u8::try_from(association).unwrap_or(u8::MAX);
        let mut last: u32 = 0;
        for place in 0..count {
            let word = self.work.table[place];
            let strength = match standing.get(place) {
                Some(record) if record_word(record) == word => record_strength(record),
                Some(_) | None => last.wrapping_mul(BELOW_SHARE) / BELOW_SCALE,
            };
            last = strength;
            self.input.league[association][place] =
                self.add_club(cups, word, association_byte, strength);
        }
        let winner = record_word(cup_winner);
        if is_club(winner) && winner & FILE_MASK == champion & FILE_MASK {
            self.input.cup[association] =
                self.add_club(cups, winner, association_byte, record_strength(cup_winner));
        }
        self.work.table_count = 0;
    }

    /// The season end, every country seen (`ct_go`): the next edition of every cup (see
    /// [`Conti::season`]), of the season's `seed` mixed with the holders' season, the UEFA
    /// holder `uefa`. The career club `manager` (a team word, 0 or `0xFFFF` none) is the club
    /// seen of its word, else appended as its association's weakest.
    pub fn go(
        &mut self,
        cups: &ContinentalCups,
        first_year: u16,
        (manager, seed, uefa): (u16, u32, u16),
    ) {
        self.uefa_holder = uefa;
        self.input.seed = seed ^ u32::from(self.holders.season).wrapping_mul(SEASON_MIX);
        let count = usize::from(self.input.clubs_count);
        self.input.manager = self.input.clubs[..count]
            .iter()
            .rposition(|club| club.id == manager)
            .map_or(0, |index| u16::try_from(index + 1).unwrap_or_default());
        if self.input.manager == 0 && is_club(manager) {
            self.append_manager(cups, manager);
        }
        self.season(cups, first_year);
    }

    /// The career club `manager`, not seen, appended as its file's association's weakest: a
    /// little weaker than its league's last club, in the place after it.
    fn append_manager(&mut self, cups: &ContinentalCups, manager: u16) {
        let Some(association) = cups
            .associations
            .iter()
            .position(|association| u16::from(association.file) == manager & FILE_MASK)
        else {
            return;
        };
        let league = self.input.league[association];
        let places = league.iter().take_while(|&&club| club != 0).count();
        let strength = places.checked_sub(1).map_or(0, |last| {
            record(&self.input, league[last])
                .strength
                .wrapping_mul(BELOW_SHARE)
                / BELOW_SCALE
        });
        let association_byte = u8::try_from(association).unwrap_or(u8::MAX);
        self.input.manager = self.add_club(cups, manager, association_byte, strength);
        if self.input.manager != 0 && places < LEAGUE_PLACES {
            self.input.league[association][places] = self.input.manager;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conti::fixture::{club, cups};
    use crate::conti::{EDITION_MARK, HOLDERS_MARK, team_word};

    /// A record of team word `word`, each player's price id `price`.
    fn record_of(word: u16, price: u8) -> [u8; RECORD_LEN] {
        let mut record = [0; RECORD_LEN];
        record[..2].copy_from_slice(&word.to_le_bytes());
        for player in 0..PLAYERS {
            record[PLAYERS_AT + PLAYER_LEN * player + PRICE_AT] = price;
        }
        record
    }

    /// The top records of `words`, each `price`, none past them.
    fn standing(words: &[u16], price: u8) -> [[u8; RECORD_LEN]; TOP_RECORDS] {
        let mut records = [[0; RECORD_LEN]; TOP_RECORDS];
        for (record, &word) in records.iter_mut().zip(words) {
            *record = record_of(word, price);
        }
        records
    }

    /// The team word of the fixture's club `ordinal` of file `file`.
    fn word(file: u8, ordinal: u8) -> u16 {
        team_word(club(file, ordinal))
    }

    /// The clubs' team words of association `association`'s league.
    fn league_words(conti: &Conti, association: usize) -> Vec<u16> {
        conti.input.league[association]
            .iter()
            .take_while(|&&club| club != 0)
            .map(|&club| record(&conti.input, club).id)
            .collect()
    }

    #[test]
    fn a_record_s_strength_sums_its_players_price_ids() {
        let mut record = record_of(1, 3);
        record[PLAYERS_AT + PRICE_AT] = 10;
        assert_eq!(record_strength(&record), 15 * 3 + 10);
        assert_eq!(PLAYERS_AT, 76);
    }

    #[test]
    fn a_cup_s_contest_id_is_its_own_or_zero() {
        let mut cups = cups();
        cups.cups[1].contest_id = Some(7);
        assert_eq!(contest_id(&cups, 0), 0);
        assert_eq!(contest_id(&cups, 1), 7);
        assert_eq!(contest_id(&cups, 2), 0, "past the last");
    }

    #[test]
    fn a_club_seen_keeps_its_number_and_a_new_one_its_ranking_points() {
        let cups = cups();
        let mut conti = Conti::new();
        assert_eq!(conti.add_club(&cups, word(10, 0), 0, 70), 1);
        assert_eq!(conti.add_club(&cups, word(10, 1), 0, 60), 2);
        assert_eq!(conti.add_club(&cups, word(10, 0), 3, 1), 1, "seen");
        assert_eq!(
            conti.input.clubs[0],
            SeenClub {
                id: word(10, 0),
                association: 0,
                strength: 70,
                points: 500,
            }
        );
        conti.input.clubs_count = u16::try_from(CLUBS).expect("1024");
        assert_eq!(conti.add_club(&cups, 9, 0, 1), 0, "no room");
    }

    #[test]
    fn a_table_keeps_its_first_places() {
        let mut conti = Conti::new();
        let words: Vec<u16> = (1..=40).collect();
        conti.table_words(&words);
        assert_eq!(conti.table(), &words[..LEAGUE_PLACES]);
    }

    #[test]
    fn the_first_country_clears_the_tables_but_not_the_table() {
        let cups = cups();
        let mut conti = Conti::new();
        conti.table_words(&[5, 6]);
        conti.input.clubs_count = 3;
        conti.input.seed = 9;
        conti.begin(&cups);
        assert_eq!(conti.input, Input::default());
        assert_eq!(conti.table(), &[5, 6]);
        assert_eq!(conti.holders.hold[0].id, word(10, 5), "a first holder");
    }

    #[test]
    fn a_country_s_league_is_its_table_its_strengths_its_records() {
        let cups = cups();
        let mut conti = Conti::new();
        let table: Vec<u16> = (0..12).map(|ordinal| word(11, ordinal)).collect();
        conti.table_words(&table);
        let records = standing(&table[..TOP_RECORDS], 2);
        conti.country(&cups, &records, &record_of(word(11, 20), 5));
        assert_eq!(league_words(&conti, 1), table);
        let strengths: Vec<u32> = (1..=12)
            .map(|club| record(&conti.input, club).strength)
            .collect();
        assert_eq!(&strengths[..TOP_RECORDS], &[32; TOP_RECORDS]);
        assert_eq!(
            &strengths[TOP_RECORDS..],
            &[30, 28, 26],
            "15/16 of the one above"
        );
        assert_eq!(record(&conti.input, conti.input.cup[1]).id, word(11, 20));
        assert_eq!(record(&conti.input, 13).strength, 80);
        assert_eq!(record(&conti.input, 13).association, 1);
        assert!(conti.table().is_empty(), "used up");
    }

    #[test]
    fn a_play_off_s_champion_heads_its_table() {
        let cups = cups();
        let mut conti = Conti::new();
        conti.table_words(&[word(10, 0), word(10, 1), word(10, 2)]);
        let records = standing(&[word(10, 2), word(10, 0), word(10, 1)], 1);
        conti.country(&cups, &records, &[0; RECORD_LEN]);
        assert_eq!(
            league_words(&conti, 0),
            vec![word(10, 2), word(10, 0), word(10, 1)]
        );
        assert_eq!(conti.input.cup[0], 0, "no cup winner");
    }

    #[test]
    fn a_country_with_no_table_of_its_champion_keeps_its_records() {
        let cups = cups();
        let mut conti = Conti::new();
        conti.table_words(&[word(11, 7)]);
        let records = standing(&[word(10, 3), word(10, 4)], 1);
        conti.country(&cups, &records, &record_of(word(11, 1), 1));
        assert_eq!(league_words(&conti, 0), vec![word(10, 3), word(10, 4)]);
        assert_eq!(conti.input.cup[0], 0, "another file's winner");
    }

    #[test]
    fn a_country_of_no_champion_or_association_is_skipped() {
        let cups = cups();
        let mut conti = Conti::new();
        conti.table_words(&[word(10, 0)]);
        conti.country(&cups, &standing(&[NO_WORD], 1), &[0; RECORD_LEN]);
        conti.country(&cups, &standing(&[word(50, 0)], 1), &[0; RECORD_LEN]);
        assert_eq!(conti.input.clubs_count, 0);
        assert_eq!(conti.table(), &[word(10, 0)], "kept");
    }

    #[test]
    fn the_season_end_finds_the_career_club_or_appends_it_last() {
        let cups = cups();
        let mut conti = Conti::new();
        conti.holders.season = 3;
        let table: Vec<u16> = (0..4).map(|ordinal| word(12, ordinal)).collect();
        conti.table_words(&table);
        conti.country(&cups, &standing(&table, 4), &[0; RECORD_LEN]);
        conti.go(&cups, 2026, (word(12, 9), 100, 0x0203));
        assert_eq!(conti.input.seed, 100 ^ (3 * SEASON_MIX));
        assert_eq!(conti.uefa_holder, 0x0203);
        assert_eq!(conti.edition.mark, EDITION_MARK);
        assert_eq!(conti.edition.manager, word(12, 9));
        assert_eq!(conti.holders.mark, HOLDERS_MARK);
        assert_eq!(conti.holders.season, 4);

        let mut conti = Conti::new();
        conti.table_words(&table);
        conti.country(&cups, &standing(&table, 4), &[0; RECORD_LEN]);
        conti.append_manager(&cups, word(12, 9));
        assert_eq!(conti.input.manager, 5);
        assert_eq!(record(&conti.input, 5).strength, 60, "64 × 15 / 16");
        assert_eq!(conti.input.league[2][4], 5);
        conti.append_manager(&cups, word(40, 0));
        assert_eq!(conti.input.clubs_count, 5, "no association of its file");
    }

    #[test]
    fn the_season_end_s_career_club_seen_is_its_number() {
        let cups = cups();
        let mut conti = Conti::new();
        let table: Vec<u16> = (0..4).map(|ordinal| word(10, ordinal)).collect();
        conti.table_words(&table);
        conti.country(&cups, &standing(&table, 4), &[0; RECORD_LEN]);
        conti.go(&cups, 2026, (word(10, 2), 1, NO_WORD));
        assert_eq!(conti.edition.manager, word(10, 2));
    }
}
