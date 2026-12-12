//! A world's competitions, resolved from its data for the engine to start them: what
//! [`start_cup`](openswos_competition::cup::start_cup),
//! [`start_division`](openswos_competition::league::start_division) and
//! [`start_tournament`](openswos_competition::tournament::start_tournament) take.

mod division;
mod knockout;
mod state_contest;
mod tournament;

pub use division::{GroupRules, ResolveError, WorldDivision};
pub use knockout::{WorldKnockout, slot_header};
pub use state_contest::ContestSlot;
pub use tournament::WorldTournament;
