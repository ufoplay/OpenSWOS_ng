//! Whether a career save loads in the world (docs/PLAN.md M8 #6k4; upstream
//! src/save_format_json.c `save_world_ok`, `save_national_ok`, `national_file_sizes`): a save made
//! in another world is refused (its teams and competitions are not this one's), and so is one
//! made with other national teams' files' sizes (every country after them numbers its clubs from
//! other bases, and the save names clubs by those numbers), in a world that writes them.
//!
//! A save that names no world, or no national teams' files, was made in the world before worlds
//! with its files: the caller's data says which ([`UnnamedWorld`]).

use openswos_career_save_resource::NATIONAL_FILES;
use openswos_common::TeamFileNumber;
use openswos_common::until_nul;
use openswos_save_json_resource::SaveString;

use super::{LoadError, SaveWorld};
use openswos_world::TeamNumbering;

/// The bytes upstream's loader reads a save's world's tag into (`char tag[16]`, its NUL's
/// included): a longer tag, as an empty one, names no world.
const TAG_BUFFER: usize = 16;

/// The first of the national teams' files (`CN_EUROPE`, TEAM.080), the rest after it.
const FIRST_NATIONAL_FILE: u8 = 80;

/// The world a save naming none was made in (upstream's world before worlds): its tag, and its
/// national teams' files' sizes, which a save naming none was made with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnnamedWorld<'a> {
    /// Its tag.
    pub tag: &'a [u8],
    /// Its national teams' files' sizes.
    pub national_files: [i32; NATIONAL_FILES],
}

/// The national teams' files' sizes in `numbering` (`national_file_sizes`): each file's clubs'
/// numbers, its next file's first number less its own.
#[must_use]
pub fn national_files(numbering: &TeamNumbering) -> [i32; NATIONAL_FILES] {
    let base = |file: u8| i32::from(numbering.base(TeamFileNumber(file)));
    let mut sizes = [0; NATIONAL_FILES];
    for (size, file) in sizes.iter_mut().zip(FIRST_NATIONAL_FILE..) {
        *size = base(file + 1) - base(file);
    }
    sizes
}

/// The national teams' files' sizes a save of a world names, none in a world that names none
/// (its numbering's [`TeamNumbering::national_files`]).
#[must_use]
pub fn saved_national_files(numbering: &TeamNumbering) -> Option<[i32; NATIONAL_FILES]> {
    numbering.national_files.then(|| national_files(numbering))
}

/// Whether a save of world tag `tag` and national teams' files' sizes `files` (its `world` and
/// `national_files`) loads in `world` (`save_world_ok`, then `save_national_ok`), a save naming
/// no world or no national teams' files made in `unnamed` with its files.
///
/// # Errors
///
/// [`LoadError::OtherWorld`] for a save made in another world; [`LoadError::NationalFiles`] for
/// one made with other national teams' files' sizes, in a world that writes them.
pub fn check_world(
    (tag, files): (Option<&SaveString>, Option<[i32; NATIONAL_FILES]>),
    world: &SaveWorld<'_>,
    unnamed: &UnnamedWorld<'_>,
) -> Result<(), LoadError> {
    let named = tag
        .map(SaveString::as_bytes)
        .filter(|tag| !tag.is_empty() && tag.len() < TAG_BUFFER);
    if named.map_or(unnamed.tag, until_nul) != world.tag {
        return Err(LoadError::OtherWorld);
    }
    let Some(now) = world.national_files else {
        return Ok(());
    };
    let saved = files.unwrap_or(unnamed.national_files);
    match saved
        .into_iter()
        .zip(now)
        .zip(FIRST_NATIONAL_FILE..)
        .find(|&((saved, now), _)| saved != now)
    {
        Some(((saved, now), file)) => Err(LoadError::NationalFiles { file, saved, now }),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_sim::ModRules;
    use openswos_world::World;
    use openswos_world::fixture::package;

    /// The world before worlds' national teams' files' sizes, the tests'.
    const UNNAMED_FILES: [i32; NATIONAL_FILES] = [49, 34, 10, 15, 31, 4];

    const UNNAMED: UnnamedWorld<'static> = UnnamedWorld {
        tag: b"OLD",
        national_files: UNNAMED_FILES,
    };

    fn world(
        tag: &'static [u8],
        national_files: Option<[i32; NATIONAL_FILES]>,
    ) -> SaveWorld<'static> {
        SaveWorld {
            tag,
            national_files,
            country: None,
            seasons: 1,
            super_cups: 0,
            level_cup: false,
            splits: &[],
            rules: ModRules::NONE,
            exact: None,
        }
    }

    fn check(
        (tag, files): (Option<&[u8]>, Option<[i32; NATIONAL_FILES]>),
        world: &SaveWorld<'_>,
    ) -> Result<(), LoadError> {
        let tag = tag.map(|tag| SaveString(tag.to_vec()));
        check_world((tag.as_ref(), files), world, &UNNAMED)
    }

    #[test]
    fn a_save_of_another_world_is_refused() {
        let old = world(b"OLD", None);
        let new = world(b"NEW", Some([1; NATIONAL_FILES]));
        assert!(check((None, None), &old).is_ok());
        assert!(check((Some(&b""[..]), None), &old).is_ok());
        assert!(check((Some(&[b'N'; TAG_BUFFER][..]), None), &old).is_ok());
        assert!(check((Some(&b"OLD"[..]), None), &old).is_ok());
        assert!(matches!(
            check((Some(&b"NEW"[..]), None), &old),
            Err(LoadError::OtherWorld)
        ));
        assert!(matches!(
            check((None, Some([1; NATIONAL_FILES])), &new),
            Err(LoadError::OtherWorld)
        ));
    }

    #[test]
    fn a_save_of_other_national_files_is_refused_where_the_world_writes_them() {
        let new = world(b"NEW", Some([55, 53, 10, 35, 47, 11]));
        let mut other = [55, 53, 10, 35, 47, 11];
        assert!(check((Some(&b"NEW"[..]), Some(other)), &new).is_ok());
        other[2] = 9;
        assert!(matches!(
            check((Some(&b"NEW"[..]), Some(other)), &new),
            Err(LoadError::NationalFiles {
                file: 82,
                saved: 9,
                now: 10
            })
        ));
        assert!(matches!(
            check((Some(&b"NEW"[..]), None), &new),
            Err(LoadError::NationalFiles {
                file: 80,
                saved: 49,
                now: 55
            })
        ));
        let old = world(b"OLD", None);
        assert!(check((None, Some(other)), &old).is_ok());
    }

    #[test]
    fn the_national_files_sizes_are_their_numbers() {
        let world = World::from_package(&package()).expect("a valid world");
        assert_eq!(national_files(world.team_numbering()), [10; NATIONAL_FILES]);
    }

    #[test]
    fn a_world_s_saves_name_the_national_files_sizes_only_where_it_says() {
        let world = World::from_package(&package()).expect("a valid world");
        let mut numbering = world.team_numbering().clone();
        assert_eq!(
            saved_national_files(&numbering),
            None,
            "the fixture's: none"
        );
        numbering.national_files = true;
        assert_eq!(
            saved_national_files(&numbering),
            Some(national_files(&numbering))
        );
    }
}
