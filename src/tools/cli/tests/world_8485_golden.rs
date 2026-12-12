//! Upstream's Europe 1984-85 golden careers (tests/career_golden_careers.txt `@8485`, docs/PLAN.md
//! M8 #7d) on Europe 1984-85's completed package (`just world_complete_8485`), each played as
//! [`golden::golden_career`] plays it: the knockout European cups, the classic world's national
//! competitions, East Germany's league, a national coach. A test a career, so that they run side by side. Skipped
//! without the package.

mod golden;

use golden::golden;
use openswos_test_utils::world_1984_85_completed_path;

golden! {
    world: world_1984_85_completed_path, switch: None;
    eng8485_liverpool: "ENGLAND", "LIVERPOOL";
    ita8485_juventus: "ITALY", "JUVENTUS";
    gdr8485_dresden: "EAST GERMANY", "DYNAMO DRESDEN";
}

golden! {
    world: world_1984_85_completed_path, switch: NationalJob;
    eng8485_national: "ENGLAND", "LIVERPOOL";
}
