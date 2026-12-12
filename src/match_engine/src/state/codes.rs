//! The codes of the match state's fields: what its state machines are at.

use openswos_common::code_enum;

code_enum! {
    /// Where the referee is in a booking (`_refState`).
    pub enum RefereeState: u16 {
        /// Off the pitch.
        Off = 0,
        /// Coming to a foul (`REF_INCOMING`).
        Incoming = 1,
        /// Waiting for the player (`REF_WAITING_PLAYER`).
        WaitingPlayer = 2,
        /// About to give a card (`REF_ABOUT_TO_GIVE_CARD`).
        AboutToGiveCard = 3,
        /// Booking (`REF_BOOKING`).
        Booking = 4,
        /// Leaving (`REF_LEAVING`).
        Leaving = 5,
    }
}

code_enum! {
    /// The card the referee shows (`_whichCard`).
    pub enum CardShown: u16 {
        /// None.
        None = 0,
        /// A yellow card (`CARD_YELLOW`).
        Yellow = 1,
        /// A red card (`CARD_RED`).
        Red = 2,
        /// A second yellow (`CARD_SECOND_YELLOW`).
        SecondYellow = 3,
    }
}

code_enum! {
    /// What the bench's menu shows (`_subsState`).
    pub enum BenchMenu: u16 {
        /// The bench.
        Bench = 0,
        /// Choosing whom to take off.
        Substituting = 1,
        /// The formation.
        Formation = 2,
        /// A sending-off's (never reached).
        SendingOff = 3,
        /// The players' marking and swaps.
        Marking = 4,
        /// A world's opponent's squad.
        Opponent = 5,
    }
}

code_enum! {
    /// The step a break is at (`_breakCameraMode`), in upstream's `case` labels: a step a frame,
    /// [`Self::WaitForBench`] between [`Self::WaitForCard`] and [`Self::WaitForPlayers`].
    pub enum BreakStep: u16 {
        /// The ball to stand still.
        WaitForBall = 0,
        /// The goal's highlight, the ball to the foul's place.
        PlaceBall = 1,
        /// The card shown, the camera still.
        WaitForCard = 2,
        /// The players walking to their places.
        WaitForPlayers = 3,
        /// The bench's menu left.
        WaitForBench = 4,
        /// The booking over.
        ClearBooking = 5,
        /// The ball's time out of the game from 0.
        ClearTimer = 6,
        /// The ball given to the restart's taker.
        GiveBall = 7,
        /// The referee's whistle.
        Whistle = 8,
        /// No break (`-1`).
        None = 0xFFFF,
    }
}
