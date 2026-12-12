//! Why the CLI cannot play what it is asked to.

use openswos_career_save_resource::CareerSaveError;
use openswos_core::Invalid;
use openswos_core::career::call_up::CallUpError;
use openswos_core::career::career_start::CareerStartError;
use openswos_core::career::job_offers::JobOfferError;
use openswos_core::career::national_data::NationalDataError;
use openswos_core::career::opening::OpeningError;
use openswos_core::career::save::{LoadError, SaveError};
use openswos_core::career::session::{SessionError, ThroughError};
use openswos_core::match_engine::game_loop::FrameError;
use openswos_core::played::PlayedError;
use openswos_core::played::friendly::FriendlyError;
use openswos_core::sim::user_tactics::ShortTactics;
use openswos_core::world::NoSetting;
use openswos_hil_resource::JsonHilError;
use openswos_poolplyr_resource::PoolFileError;
use openswos_tactics_json_resource::FolderError;
use openswos_world_package_resource::WorldPackageError;
use thiserror::Error;

/// Why the CLI cannot play what it is asked to.
#[derive(Debug, Error)]
pub enum CliError {
    /// The world's package does not open.
    #[error("the world's package: {0}")]
    Package(#[from] WorldPackageError),
    /// The world, or its game data, is not valid.
    #[error("the world is not valid: {0}")]
    Invalid(#[from] Invalid),
    /// The built-in tactics' folder does not read.
    #[error("the built-in tactics: {0}")]
    Tactics(#[from] FolderError),
    /// The world's package holds no foreign players' pool (`teams/POOLPLYR.DAT`).
    #[error("the world's package holds no pool (teams/POOLPLYR.DAT)")]
    NoPool,
    /// The pool does not encode.
    #[error("the pool: {0}")]
    Pool(#[from] PoolFileError),
    /// The pool's file is not whole records.
    #[error("the pool's {0} bytes are not whole records")]
    PoolRecords(usize),
    /// The world's national teams' data does not hold.
    #[error("the world's national teams: {0}")]
    National(#[from] NationalDataError),
    /// The world's career opening does not hold.
    #[error("the world's career opening: {0}")]
    Opening(#[from] OpeningError),
    /// The world has no European cups' seed groups.
    #[error("the world has no European cups' seed groups")]
    NoSeeds,
    /// A setting of no rule of the world (`--setting`).
    #[error(transparent)]
    Setting(#[from] NoSetting),
    /// No country of the name.
    #[error("no country {0}")]
    NoCountry(String),
    /// No club of the name in the country.
    #[error("no club {name} in {country}")]
    NoClub {
        /// The country.
        country: String,
        /// The club's name.
        name: String,
    },
    /// A career's step refused.
    #[error("the career: {0}")]
    Session(#[from] SessionError),
    /// A sacked manager's next job refused.
    #[error("the job offers: {0}")]
    JobOffer(#[from] JobOfferError),
    /// A national squad's call-ups refused.
    #[error("the call-ups: {0}")]
    CallUp(#[from] CallUpError),
    /// The manager's retirement refused.
    #[error("the retirement: {0}")]
    Retirement(#[from] CareerStartError),
    /// The session's tactics cannot take the career's own.
    #[error(transparent)]
    UserTactics(#[from] ShortTactics),
    /// The career's state gives no save.
    #[error("the career's save: {0}")]
    Save(#[from] SaveError),
    /// The save does not encode.
    #[error("the career's save: {0}")]
    SaveFormat(#[from] CareerSaveError),
    /// A file cannot be written.
    #[error("cannot write {path}: {source}")]
    Write {
        /// The file.
        path: std::path::PathBuf,
        /// Why.
        source: std::io::Error,
    },
    /// A file cannot be read.
    #[error("cannot read {path}: {source}")]
    Read {
        /// The file.
        path: std::path::PathBuf,
        /// Why.
        source: std::io::Error,
    },
    /// The save does not load in the world.
    #[error("the career's save: {0}")]
    Load(#[from] LoadError),
    /// No competition of the id in the world.
    #[error("no competition {0} in the world")]
    NoCompetition(String),
    /// A competition not played through.
    #[error("the competition: {0}")]
    Through(#[from] ThroughError),
    /// A league's place whose row names no team selected.
    #[error("the table's place {0} names no team")]
    NoStanding(usize),
    /// A friendly's game not set up.
    #[error("the friendly's game: {0}")]
    Game(#[from] PlayedError),
    /// A friendly not kicked off.
    #[error("the friendly's kick-off: {0}")]
    KickOff(#[from] FriendlyError),
    /// A match's frame not played.
    #[error("the match: {0}")]
    Frame(#[from] FrameError),
    /// A match that did not end within its frames (a restart nobody takes).
    #[error("the match did not end within {0} frames")]
    EndlessMatch(usize),
    /// The highlights do not encode.
    #[error("the highlights: {0}")]
    Highlights(#[from] JsonHilError),
    /// The career went past its days: a hub that never ends its season.
    #[error("the career went past {0} days")]
    Runaway(usize),
}
