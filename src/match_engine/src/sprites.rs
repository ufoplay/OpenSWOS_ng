//! The match's sprites, each numbered by the first slot of upstream's `_teamSpritesTable`
//! (src/sprite_data.c, the SDL build's) that holds it: a pointer to a sprite travels as that
//! slot ([`super::portable`]). The table lists each team's 11 (slots 0 to 21), then every sprite
//! drawn (`_allSpritesArray`, slot 22 on: the players again), its -1 sentinel after them.

/// The sprites.
pub(crate) const SPRITES: usize = 82;

/// `_teamSpritesTable`'s slots before its sentinel.
pub(crate) const TEAM_SPRITE_SLOTS: usize = 104;

/// A team's players on the pitch, its sprites' table's: its goalkeeper and 10.
pub const TEAM_PLAYERS: u16 = 11;

/// A sprite of the match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpriteId {
    /// `_goalie1Sprite`.
    Goalie1,
    /// `_team1Player2Sprite`.
    Team1Player2,
    /// `_team1Player3Sprite`.
    Team1Player3,
    /// `_team1Player4Sprite`.
    Team1Player4,
    /// `_team1Player5Sprite`.
    Team1Player5,
    /// `_team1Player6Sprite`.
    Team1Player6,
    /// `_team1Player7Sprite`.
    Team1Player7,
    /// `_team1Player8Sprite`.
    Team1Player8,
    /// `_team1Player9Sprite`.
    Team1Player9,
    /// `_team1Player10Sprite`.
    Team1Player10,
    /// `_team1Player11Sprite`.
    Team1Player11,
    /// `_goalie2Sprite`.
    Goalie2,
    /// `_team2Player2Sprite`.
    Team2Player2,
    /// `_team2Player3Sprite`.
    Team2Player3,
    /// `_team2Player4Sprite`.
    Team2Player4,
    /// `_team2Player5Sprite`.
    Team2Player5,
    /// `_team2Player6Sprite`.
    Team2Player6,
    /// `_team2Player7Sprite`.
    Team2Player7,
    /// `_team2Player8Sprite`.
    Team2Player8,
    /// `_team2Player9Sprite`.
    Team2Player9,
    /// `_team2Player10Sprite`.
    Team2Player10,
    /// `_team2Player11Sprite`.
    Team2Player11,
    /// `_ballShadowSprite`.
    BallShadow,
    /// `_ballSprite`.
    Ball,
    /// `_goal1TopSprite`.
    Goal1Top,
    /// `_goal2BottomSprite`.
    Goal2Bottom,
    /// `_team1CurPlayerNumSprite`.
    Team1CurPlayerNum,
    /// `_team2CurPlayerNumSprite`.
    Team2CurPlayerNum,
    /// `_playerMarkSprite`.
    PlayerMark,
    /// `_bookedPlayerCardOrNumberSprite`.
    BookedPlayerCardOrNumber,
    /// `_currentTimeSprite`.
    CurrentTime,
    /// `_resultOnHalftimeSprite`.
    ResultOnHalftime,
    /// `_resultAfterTheGameSprite`.
    ResultAfterTheGame,
    /// `_gridUpperRowLeftSprite`.
    GridUpperRowLeft,
    /// `_gridUpperRowRightSprite`.
    GridUpperRowRight,
    /// `_gridMiddleRowLeftSprite`.
    GridMiddleRowLeft,
    /// `_gridMiddleRowRightSprite`.
    GridMiddleRowRight,
    /// `_gridBottomRowLeftSprite`.
    GridBottomRowLeft,
    /// `_gridBottomRowRightSprite`.
    GridBottomRowRight,
    /// `_team1NameSprite`.
    Team1Name,
    /// `_team2NameSprite`.
    Team2Name,
    /// `_dashSprite`.
    Dash,
    /// `_team1GoalsDigit1Sprite`.
    Team1GoalsDigit1,
    /// `_team2GoalsDigit1Sprite`.
    Team2GoalsDigit1,
    /// `_team1GoalsDigit2Sprite`.
    Team1GoalsDigit2,
    /// `_team2GoalsDigit2Sprite`.
    Team2GoalsDigit2,
    /// `_team1TotalGoalsDigit1Sprite`.
    Team1TotalGoalsDigit1,
    /// `_team2TotalGoalsDigit1Sprite`.
    Team2TotalGoalsDigit1,
    /// `_team1TotalGoalsDigit2Sprite`.
    Team1TotalGoalsDigit2,
    /// `_team2TotalGoalsDigit2Sprite`.
    Team2TotalGoalsDigit2,
    /// `_team1ScorerSprite[0]`.
    Team1Scorer0,
    /// `_team2ScorerSprite[0]`.
    Team2Scorer0,
    /// `_team1ScorerSprite[1]`.
    Team1Scorer1,
    /// `_team2ScorerSprite[1]`.
    Team2Scorer1,
    /// `_team1ScorerSprite[2]`.
    Team1Scorer2,
    /// `_team2ScorerSprite[2]`.
    Team2Scorer2,
    /// `_team1ScorerSprite[3]`.
    Team1Scorer3,
    /// `_team2ScorerSprite[3]`.
    Team2Scorer3,
    /// `_team1ScorerSprite[4]`.
    Team1Scorer4,
    /// `_team2ScorerSprite[4]`.
    Team2Scorer4,
    /// `_team1ScorerSprite[5]`.
    Team1Scorer5,
    /// `_team2ScorerSprite[5]`.
    Team2Scorer5,
    /// `_team1ScorerSprite[6]`.
    Team1Scorer6,
    /// `_team2ScorerSprite[6]`.
    Team2Scorer6,
    /// `_team1ScorerSprite[7]`.
    Team1Scorer7,
    /// `_team2ScorerSprite[7]`.
    Team2Scorer7,
    /// `_refereeSprite`.
    Referee,
    /// `_cornerFlagSprite`.
    CornerFlag,
    /// `_cornerFlagSprite2`.
    CornerFlag2,
    /// `_gridUpperRowExtraSprite`.
    GridUpperRowExtra,
    /// `_gridMiddleRowExtraSprite`.
    GridMiddleRowExtra,
    /// `_gridBottomRowExtraSprite`.
    GridBottomRowExtra,
    /// `_big_S_Sprite`.
    BigS,
    /// `_currentPlayerNameSprite`.
    CurrentPlayerName,
    /// `_advertInGameSprites[0]`.
    Advert0,
    /// `_advertInGameSprites[1]`.
    Advert1,
    /// `_advertInGameSprites[2]`.
    Advert2,
    /// `_advertInGameSprites[3]`.
    Advert3,
    /// `_advertInGameSprites[4]`.
    Advert4,
    /// `_advertInGameSprites[5]`.
    Advert5,
    /// `_advertInGameSprites[6]`.
    Advert6,
    /// `_advertInGameSprites[7]`.
    Advert7,
}

/// Each slot's sprite (`_teamSpritesTable`).
const TEAM_SPRITES: [SpriteId; TEAM_SPRITE_SLOTS] = [
    SpriteId::Goalie1,
    SpriteId::Team1Player2,
    SpriteId::Team1Player3,
    SpriteId::Team1Player4,
    SpriteId::Team1Player5,
    SpriteId::Team1Player6,
    SpriteId::Team1Player7,
    SpriteId::Team1Player8,
    SpriteId::Team1Player9,
    SpriteId::Team1Player10,
    SpriteId::Team1Player11,
    SpriteId::Goalie2,
    SpriteId::Team2Player2,
    SpriteId::Team2Player3,
    SpriteId::Team2Player4,
    SpriteId::Team2Player5,
    SpriteId::Team2Player6,
    SpriteId::Team2Player7,
    SpriteId::Team2Player8,
    SpriteId::Team2Player9,
    SpriteId::Team2Player10,
    SpriteId::Team2Player11,
    SpriteId::BallShadow,
    SpriteId::Ball,
    SpriteId::Goal1Top,
    SpriteId::Goal2Bottom,
    SpriteId::Goalie1,
    SpriteId::Team1Player2,
    SpriteId::Team1Player3,
    SpriteId::Team1Player4,
    SpriteId::Team1Player5,
    SpriteId::Team1Player6,
    SpriteId::Team1Player7,
    SpriteId::Team1Player8,
    SpriteId::Team1Player9,
    SpriteId::Team1Player10,
    SpriteId::Team1Player11,
    SpriteId::Goalie2,
    SpriteId::Team2Player2,
    SpriteId::Team2Player3,
    SpriteId::Team2Player4,
    SpriteId::Team2Player5,
    SpriteId::Team2Player6,
    SpriteId::Team2Player7,
    SpriteId::Team2Player8,
    SpriteId::Team2Player9,
    SpriteId::Team2Player10,
    SpriteId::Team2Player11,
    SpriteId::Team1CurPlayerNum,
    SpriteId::Team2CurPlayerNum,
    SpriteId::PlayerMark,
    SpriteId::BookedPlayerCardOrNumber,
    SpriteId::CurrentTime,
    SpriteId::ResultOnHalftime,
    SpriteId::ResultAfterTheGame,
    SpriteId::GridUpperRowLeft,
    SpriteId::GridUpperRowRight,
    SpriteId::GridMiddleRowLeft,
    SpriteId::GridMiddleRowRight,
    SpriteId::GridBottomRowLeft,
    SpriteId::GridBottomRowRight,
    SpriteId::Team1Name,
    SpriteId::Team2Name,
    SpriteId::Dash,
    SpriteId::Team1GoalsDigit1,
    SpriteId::Team2GoalsDigit1,
    SpriteId::Team1GoalsDigit2,
    SpriteId::Team2GoalsDigit2,
    SpriteId::Team1TotalGoalsDigit1,
    SpriteId::Team2TotalGoalsDigit1,
    SpriteId::Team1TotalGoalsDigit2,
    SpriteId::Team2TotalGoalsDigit2,
    SpriteId::Team1Scorer0,
    SpriteId::Team2Scorer0,
    SpriteId::Team1Scorer1,
    SpriteId::Team2Scorer1,
    SpriteId::Team1Scorer2,
    SpriteId::Team2Scorer2,
    SpriteId::Team1Scorer3,
    SpriteId::Team2Scorer3,
    SpriteId::Team1Scorer4,
    SpriteId::Team2Scorer4,
    SpriteId::Team1Scorer5,
    SpriteId::Team2Scorer5,
    SpriteId::Team1Scorer6,
    SpriteId::Team2Scorer6,
    SpriteId::Team1Scorer7,
    SpriteId::Team2Scorer7,
    SpriteId::Referee,
    SpriteId::CornerFlag,
    SpriteId::CornerFlag2,
    SpriteId::GridUpperRowExtra,
    SpriteId::GridMiddleRowExtra,
    SpriteId::GridBottomRowExtra,
    SpriteId::BigS,
    SpriteId::CurrentPlayerName,
    SpriteId::Advert0,
    SpriteId::Advert1,
    SpriteId::Advert2,
    SpriteId::Advert3,
    SpriteId::Advert4,
    SpriteId::Advert5,
    SpriteId::Advert6,
    SpriteId::Advert7,
];

impl SpriteId {
    /// Every sprite, in the order of its first slot.
    pub const ALL: [Self; SPRITES] = [
        Self::Goalie1,
        Self::Team1Player2,
        Self::Team1Player3,
        Self::Team1Player4,
        Self::Team1Player5,
        Self::Team1Player6,
        Self::Team1Player7,
        Self::Team1Player8,
        Self::Team1Player9,
        Self::Team1Player10,
        Self::Team1Player11,
        Self::Goalie2,
        Self::Team2Player2,
        Self::Team2Player3,
        Self::Team2Player4,
        Self::Team2Player5,
        Self::Team2Player6,
        Self::Team2Player7,
        Self::Team2Player8,
        Self::Team2Player9,
        Self::Team2Player10,
        Self::Team2Player11,
        Self::BallShadow,
        Self::Ball,
        Self::Goal1Top,
        Self::Goal2Bottom,
        Self::Team1CurPlayerNum,
        Self::Team2CurPlayerNum,
        Self::PlayerMark,
        Self::BookedPlayerCardOrNumber,
        Self::CurrentTime,
        Self::ResultOnHalftime,
        Self::ResultAfterTheGame,
        Self::GridUpperRowLeft,
        Self::GridUpperRowRight,
        Self::GridMiddleRowLeft,
        Self::GridMiddleRowRight,
        Self::GridBottomRowLeft,
        Self::GridBottomRowRight,
        Self::Team1Name,
        Self::Team2Name,
        Self::Dash,
        Self::Team1GoalsDigit1,
        Self::Team2GoalsDigit1,
        Self::Team1GoalsDigit2,
        Self::Team2GoalsDigit2,
        Self::Team1TotalGoalsDigit1,
        Self::Team2TotalGoalsDigit1,
        Self::Team1TotalGoalsDigit2,
        Self::Team2TotalGoalsDigit2,
        Self::Team1Scorer0,
        Self::Team2Scorer0,
        Self::Team1Scorer1,
        Self::Team2Scorer1,
        Self::Team1Scorer2,
        Self::Team2Scorer2,
        Self::Team1Scorer3,
        Self::Team2Scorer3,
        Self::Team1Scorer4,
        Self::Team2Scorer4,
        Self::Team1Scorer5,
        Self::Team2Scorer5,
        Self::Team1Scorer6,
        Self::Team2Scorer6,
        Self::Team1Scorer7,
        Self::Team2Scorer7,
        Self::Referee,
        Self::CornerFlag,
        Self::CornerFlag2,
        Self::GridUpperRowExtra,
        Self::GridMiddleRowExtra,
        Self::GridBottomRowExtra,
        Self::BigS,
        Self::CurrentPlayerName,
        Self::Advert0,
        Self::Advert1,
        Self::Advert2,
        Self::Advert3,
        Self::Advert4,
        Self::Advert5,
        Self::Advert6,
        Self::Advert7,
    ];

    /// Its first slot of `_teamSpritesTable`: its identity's.
    #[must_use]
    pub fn slot(self) -> u16 {
        let slot = TEAM_SPRITES
            .iter()
            .position(|&sprite| sprite == self)
            .expect("every sprite has a slot");
        u16::try_from(slot).expect("104 slots")
    }

    /// The sprite at slot `slot`, none past the table.
    #[must_use]
    pub fn at_slot(slot: u16) -> Option<Self> {
        TEAM_SPRITES.get(usize::from(slot)).copied()
    }
}

/// No picture (`-1`).
pub(crate) const NO_PICTURE: i16 = -1;

/// The goalkeeper's ordinal (`playerOrdinal`).
pub(crate) const GOALKEEPER_ORDINAL: i16 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_sprite_is_numbered_by_its_first_slot() {
        assert_eq!(SpriteId::Goalie1.slot(), 0);
        assert_eq!(SpriteId::Team1Player2.slot(), 1);
        assert_eq!(SpriteId::Goalie2.slot(), TEAM_PLAYERS);
        assert_eq!(SpriteId::BallShadow.slot(), 2 * TEAM_PLAYERS);
        assert_eq!(
            SpriteId::Advert7.slot(),
            u16::try_from(TEAM_SPRITE_SLOTS - 1).expect("104 slots")
        );
        for (index, sprite) in SpriteId::ALL.iter().enumerate() {
            assert_eq!(SpriteId::at_slot(sprite.slot()), Some(*sprite));
            if let Some(next) = SpriteId::ALL.get(index + 1) {
                assert!(sprite.slot() < next.slot(), "{sprite:?} first");
            }
        }
    }

    #[test]
    fn a_slot_holding_a_sprite_again_is_that_sprite() {
        // The drawn sprites list the players again: slot 26 is the first goalkeeper's.
        assert_eq!(
            SpriteId::at_slot(2 * TEAM_PLAYERS + 4),
            Some(SpriteId::Goalie1)
        );
        let past = u16::try_from(TEAM_SPRITE_SLOTS).expect("104 slots");
        assert_eq!(SpriteId::at_slot(past), None);
    }
}
