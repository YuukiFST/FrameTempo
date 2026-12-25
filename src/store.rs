//! Where the limits live and what applies them to the games our engine stays out of: RTSS when it is installed, FrameTempo's own
//! list and the graphics driver when it is not.

use crate::alone::Alone;
use crate::installation::Installation;
use crate::profiles::Profiles;
use crate::settings::LimitSettings;
use crate::win::Result;

pub enum Store {
    Rtss(Profiles),
    Alone(Alone),
}

/// What limits a game from outside.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Outside {
    Rtss,
    /// Reads its limit when the game opens, and only takes whole numbers.
    Driver,
    /// Neither RTSS nor an NVIDIA card.
    Nothing,
}

impl Store {
    pub fn open() -> Result<Self> {
        let Some(installation) = Installation::find() else { return Ok(Self::Alone(Alone::open())) };
        let profiles = Profiles::open(&installation)?;
        installation.start_if_closed();
        Ok(Self::Rtss(profiles))
    }

    pub fn outside(&self) -> Outside {
        match self {
            Self::Rtss(_) => Outside::Rtss,
            Self::Alone(alone) if alone.has_driver() => Outside::Driver,
            Self::Alone(_) => Outside::Nothing,
        }
    }

    /// The tuning of the RTSS path has nothing to do without it.
    pub fn rtss(&self) -> Option<&Profiles> {
        match self {
            Self::Rtss(profiles) => Some(profiles),
            Self::Alone(_) => None,
        }
    }

    pub fn list_games(&self) -> Result<Vec<String>> {
        match self {
            Self::Rtss(profiles) => profiles.list_games(),
            Self::Alone(alone) => Ok(alone.list_games()),
        }
    }

    pub fn read(&self, game: &str) -> Result<LimitSettings> {
        match self {
            Self::Rtss(profiles) => profiles.read(game),
            Self::Alone(alone) => Ok(alone.read(game)),
        }
    }

    pub fn write(&self, game: &str, settings: &LimitSettings) -> Result<()> {
        match self {
            Self::Rtss(profiles) => profiles.write(game, settings),
            Self::Alone(alone) => alone.write(game, settings),
        }
    }

    /// Whether the limiter from outside handles the game the next time it opens. An open game does not notice the change.
    pub fn let_in(&self, game: &str, is_allowed: bool) -> Result<()> {
        match self {
            Self::Rtss(profiles) => profiles.let_rtss_in(game, is_allowed),
            Self::Alone(alone) => alone.let_driver_in(game, is_allowed),
        }
    }

    /// Returns what `restore` needs to put the game back.
    pub fn delete(&self, game: &str) -> Result<Vec<u8>> {
        match self {
            Self::Rtss(profiles) => profiles.delete(game),
            Self::Alone(alone) => alone.delete(game),
        }
    }

    pub fn restore(&self, game: &str, backup: &[u8]) -> Result<()> {
        match self {
            Self::Rtss(profiles) => profiles.restore(game, backup),
            Self::Alone(alone) => alone.restore(backup),
        }
    }
}
