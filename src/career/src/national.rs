//! The world's national teams as the career reads them (docs/PLAN.md M7 #8a; upstream
//! `NationalTeamRecord`, `_nationalTeams`; src/teams.c `GetNationalTeamNumber`,
//! `GetNationalTeamNumberFromTeamFileId`): each its team's number, its nationality, the team file
//! of its nation's clubs and its skill, in the world's order.

/// A national team the world holds (`NationalTeamRecord`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NationalTeam {
    /// Its team's number (its file first).
    pub team: u16,
    /// Its nationality (`nationalityCode`).
    pub nationality: u8,
    /// The team file of its nation's clubs (`teamFileId`; 0xFF none).
    pub club_file: u8,
    /// Its skill (`skillOrPrice`).
    pub skill: u16,
}

/// The first national team of `nationality`'s number (`GetNationalTeamNumber`), none.
#[must_use]
pub(crate) fn of_nationality(teams: &[NationalTeam], nationality: u8) -> Option<u16> {
    teams
        .iter()
        .find(|team| team.nationality == nationality)
        .map(|team| team.team)
}

/// The first national team of the clubs of team file `file`'s number
/// (`GetNationalTeamNumberFromTeamFileId`), none.
#[must_use]
pub(crate) fn of_club_file(teams: &[NationalTeam], file: u8) -> Option<u16> {
    teams
        .iter()
        .find(|team| team.club_file == file)
        .map(|team| team.team)
}

/// The nationality of the national team of number `team` and the team file of its nation's
/// clubs (`GetNationalityAndTeamFile`, by `GetNationalityRecordPtr`: the first of its number),
/// none for a team the world holds not (upstream halts, 0x4543).
#[must_use]
pub fn nationality_and_file(teams: &[NationalTeam], team: u16) -> Option<(u8, u8)> {
    teams
        .iter()
        .find(|national| national.team == team)
        .map(|national| (national.nationality, national.club_file))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two national teams of one nationality, a third.
    const TEAMS: [NationalTeam; 3] = [
        NationalTeam {
            team: 0x5001,
            nationality: 4,
            club_file: 0x0A,
            skill: 9,
        },
        NationalTeam {
            team: 0x5002,
            nationality: 4,
            club_file: 0x0B,
            skill: 8,
        },
        NationalTeam {
            team: 0x5003,
            nationality: 7,
            club_file: 0x0B,
            skill: 7,
        },
    ];

    #[test]
    fn a_nationality_s_or_a_file_s_national_team_is_its_first() {
        assert_eq!(of_nationality(&TEAMS, 4), Some(0x5001));
        assert_eq!(of_nationality(&TEAMS, 5), None);
        assert_eq!(of_club_file(&TEAMS, 0x0B), Some(0x5002));
        assert_eq!(of_club_file(&TEAMS, 0x0C), None);
    }

    #[test]
    fn a_national_team_s_nationality_and_file_are_its_record_s() {
        assert_eq!(nationality_and_file(&TEAMS, 0x5002), Some((4, 0x0B)));
        assert_eq!(nationality_and_file(&TEAMS, 0x5004), None);
    }
}
