//! The manager a new career begins with (upstream src/menus.c `InitMainMenuStuff`,
//! `SetDefaultNameAndSurname`; the career's menu, src/career_init.c): his name, his title, his
//! nationality, whether he is his club's coach alone or its player-coach.

use openswos_career_save_resource::CareerScalars;
use openswos_save_json_resource::SaveString;

/// The name a manager has until he is given his own: the first of the game's
/// (`_defaultNamesTable`, which it draws by its clock; a career of no clock run the first).
pub const DEFAULT_NAME: &str = "CHRIS";

/// See [`DEFAULT_NAME`]: his surname (`_defaultSurnamesTable`).
pub const DEFAULT_SURNAME: &str = "CHAPMAN";

/// A manager's title before his surname (upstream `_mrOrMs`, its texts `_aMr`, `_aMs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Title {
    /// MR, the game's default.
    #[default]
    Mr,
    /// MS.
    Ms,
}

impl Title {
    /// Its text (`_managerSexBuffer`).
    fn text(self) -> &'static [u8] {
        match self {
            Self::Mr => b"MR",
            Self::Ms => b"MS",
        }
    }
}

/// What a manager is at his club (upstream `_coachOrPlayer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Role {
    /// Its player-coach, the game's default.
    #[default]
    PlayerCoach,
    /// Its coach.
    Coach,
}

/// A new career's manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manager {
    /// His name.
    pub name: Vec<u8>,
    /// His surname.
    pub surname: Vec<u8>,
    /// His title.
    pub title: Title,
    /// His nationality: his country's number (`_plNationality`).
    pub nationality: u8,
    /// What he is at his club.
    pub role: Role,
}

impl Manager {
    /// The game's default manager, of country `nationality` (the game's: England's).
    #[must_use]
    pub fn of_country(nationality: u8) -> Self {
        Self {
            name: DEFAULT_NAME.as_bytes().to_vec(),
            surname: DEFAULT_SURNAME.as_bytes().to_vec(),
            title: Title::default(),
            nationality,
            role: Role::default(),
        }
    }

    /// He set into a new career's `scalars`.
    pub fn apply(&self, scalars: &mut CareerScalars) {
        let Self {
            name,
            surname,
            title,
            nationality,
            role,
        } = self;
        scalars.manager_name_buffer = SaveString(name.clone());
        scalars.manager_surname_buffer = SaveString(surname.clone());
        scalars.manager_sex_buffer = SaveString(title.text().to_vec());
        scalars.pl_nationality = *nationality;
        scalars.coach_or_player = match role {
            Role::PlayerCoach => 1,
            Role::Coach => 0,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manager_is_set_into_his_career_s_scalars() {
        let manager = Manager::of_country(8);
        let mut scalars = CareerScalars::default();
        manager.apply(&mut scalars);
        assert_eq!(scalars.manager_name_buffer.0, b"CHRIS");
        assert_eq!(scalars.manager_surname_buffer.0, b"CHAPMAN");
        assert_eq!(scalars.manager_sex_buffer.0, b"MR");
        assert_eq!((scalars.pl_nationality, scalars.coach_or_player), (8, 1));
        let coach = Manager {
            title: Title::Ms,
            role: Role::Coach,
            ..manager
        };
        coach.apply(&mut scalars);
        assert_eq!(scalars.manager_sex_buffer.0, b"MS");
        assert_eq!(scalars.coach_or_player, 0);
    }
}
