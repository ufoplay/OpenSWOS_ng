//! The competitions of a world, named by where they are in it: typed indices into the lists of
//! the world that made them, which the engine keeps beside its state and never reads into.

/// A league of a world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LeagueRef(pub usize);

/// A cup of a world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CupRef(pub usize);

/// A tournament of a world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TournamentRef(pub usize);

/// A play-off of a world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlayoffRef(pub usize);

/// A competition of a world, of any kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CompetitionRef {
    /// A league.
    League(LeagueRef),
    /// A cup.
    Cup(CupRef),
    /// A tournament.
    Tournament(TournamentRef),
    /// A play-off.
    Playoff(PlayoffRef),
}

/// A name's bytes of a world's texts, none for none.
pub type NameBytes = Option<Vec<u8>>;
