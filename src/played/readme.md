# openswos_played

A competition's fixture played by the match engine (`openswos_match_engine`) instead of
simulated (`openswos_sim`): the game's set-up from the competition under way (its pitch, its
benches, a cup's extra time, shoot-out and second leg), the line-ups, the match played to its
end, its result kept for the competition; the friendly; the highlights a match leaves.

Upstream OpenSWOS: `src/diy_competition.c` (`PlayDIYLeagueMatchAndCacheResult`,
`PlayDIYCupFixtureAndCacheResult`), `src/play_match_menu.c`.
