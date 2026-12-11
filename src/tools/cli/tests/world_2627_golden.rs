//! Upstream's World 2026-27 golden careers (tests/career_golden_careers.txt, docs/PLAN.md M8
//! #6m) on World 2026-27's completed package (`just world_complete_2627`): each golden club's
//! new career played by the autopilot for upstream's five seasons, its save written, read back
//! against the world and played on for a season. A test a career, so that they run side by
//! side. Skipped without the package.
//!
//! Their saves are not compared with upstream's hashes (tests/career_golden.txt): upstream's
//! autopilot ticks the game's clock once a menu frame, which a new career's manager's name and
//! the chairman's chances read, so its saves are its menus' frames' as much as the career's.
//! The careers that set upstream's test switches (`SWOS_TEST_*`: a league place forced, the
//! national team's job taken, B-team call-ups, the UEFA Super Cup forced) are not played.

use openswos_cli::career::{CareerOptions, CareerStart, Ending, play};
use openswos_cli::game::Game;
use openswos_cli::save::{read_save, write_save};
use openswos_core::career::options::GameOptions;
use openswos_core::career::world_components::CareerSettings;
use openswos_game_style::Release;
use openswos_test_utils::{require, tactics_path, world_2026_27_completed_path};

/// The seasons upstream's golden careers play (scripts/career_golden_test.sh `SEASONS`).
const SEASONS: usize = 5;

/// The game's clock the career runs on: upstream's autopilot's pinned start
/// (src/career_autopilot.c `pin_random`).
const TICK: u16 = 0;

/// Club `club` of country `country` (as the world names them) played as upstream's golden
/// career is, saved, its save read back and played on for a season.
fn golden_career(country: &str, club: &str) {
    let world = require!(world_2026_27_completed_path());
    let game = Game::open(&world, &tactics_path()).expect("the world opens");
    let id = format!("{country} {club}");
    let number = game
        .club(country, club)
        .unwrap_or_else(|error| panic!("{id}: {error}"));
    let options = CareerOptions {
        start: CareerStart::New(number),
        seasons: SEASONS,
        tick: TICK,
        formations: Release::Amiga,
        manager: (b"ALEX".to_vec(), b"BROWN".to_vec()),
        game: GameOptions::default(),
        mod_rules: game
            .data
            .world()
            .mod_rules(&[])
            .expect("no setting changed"),
        settings: CareerSettings::of_world(game.data.world()),
        exact: false,
    };
    let mut career = play(&game, &options).unwrap_or_else(|error| panic!("{id}: {error}"));
    assert_eq!(
        (career.ending, career.seasons),
        (Ending::Seasons, SEASONS),
        "{id}: its seasons played"
    );
    let saved = tempfile::tempdir().expect("a folder");
    let path = saved.path().join("CAREER.json");
    write_save(&mut career, &game, &path).unwrap_or_else(|error| panic!("{id}: {error}"));
    let save = read_save(&game, &path).unwrap_or_else(|error| panic!("{id}: {error}"));
    let resumed = CareerOptions {
        start: CareerStart::Load(Box::new(save)),
        seasons: 1,
        ..options
    };
    let next = play(&game, &resumed).unwrap_or_else(|error| panic!("{id}: resumed: {error}"));
    assert_eq!(
        (next.ending, next.seasons),
        (Ending::Seasons, 1),
        "{id}: a season on"
    );
}

/// A test a golden career: its name, its club's country and its club.
macro_rules! golden {
    ($($name:ident: $country:literal, $club:literal;)*) => {
        $(
            #[test]
            fn $name() {
                golden_career($country, $club);
            }
        )*
    };
}

golden! {
    ita2627_napoli: "ITALY", "NAPOLI";
    ita2627_ravenna: "ITALY", "RAVENNA";
    ita2627_ligorna: "ITALY", "LIGORNA";
    eng2627_arsenal: "ENGLAND", "ARSENAL";
    sco2627_hearts: "SCOTLAND", "HEARTS";
    fra2627_lens: "FRANCE", "LENS";
    jpn2627_kashiwa: "JAPAN", "KASHIWA REYSOL";
    ger2627_stuttgart: "GERMANY", "STUTTGART";
    ned2627_ajax: "HOLLAND", "AJAX AMSTERDAM";
    por2627_porto: "PORTUGAL", "PORTO";
    nzl2627_auckland: "NEW_ZEALAND", "AUCKLAND CITY";
    mar2627_raja: "MOROCCO", "RAJA";
    kos2627_drita: "KOSOVO", "DRITA";
    lie2627_vaduz: "LIECHTENSTEIN", "VADUZ";
    crc2627_saprissa: "COSTA RICA", "SAPRISSA";
    kor2627_jeonbuk: "SOUTH KOREA", "JEONBUK HYUNDAI";
    cyp2627_karmiotissa: "CYPRUS", "KARMIOTISSA";
    gib2627_lincoln: "GIBRALTAR", "LINCOLN RED IMPS";
    mda2627_petrocub: "MOLDOVA", "PETROCUB";
    rou2627_craiova: "ROMANIA", "UNIV. CRAIOVA";
    mex2627_chivas: "MEXICO", "CHIVAS";
    uru2627_nacional: "URUGUAY", "NACIONAL";
    mlt2627_floriana: "MALTA", "FLORIANA";
    pan2627_plaza: "PANAMA", "PLAZA AMADOR";
    slv2627_fas: "EL_SALVADOR", "FAS";
    aus2627_newcastle: "AUSTRALIA", "NEWCASTLE";
    usa2627_lagalaxy: "USA", "LA GALAXY";
    arg2627_boca: "ARGENTINA", "BOCA JUNIORS";
    bra2627_flamengo: "BRAZIL", "FLAMENGO";
    ita2627_inter: "ITALY", "INTER";
    esp2627_barcelona: "SPAIN", "BARCELONA";
    tur2627_galatasaray: "TURKEY", "GALATASARAY";
}
