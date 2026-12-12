//! Upstream's World 2026-27 golden careers (tests/career_golden_careers.txt, docs/PLAN.md M8
//! #6m) on World 2026-27's completed package (`just world_complete_2627`), each played as
//! [`golden::golden_career`] plays it. A test a career, so that they run side by side. Skipped
//! without the package.

mod golden;

use golden::golden;
use openswos_test_utils::world_2026_27_completed_path;

golden! {
    world: world_2026_27_completed_path, switch: None;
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
