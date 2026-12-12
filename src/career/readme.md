# openswos_career

The career: its state, typed as the save's schema has it, its world's params, and the units that
move it on, a day, a season and a year at a time: the calendar, the matches, the finances, the
transfers and the pool, the job offers, the board, the records. `autopilot` plays one without a
user, as upstream's test rig does; `save` maps the state to OpenSWOS's `.CAR` saves and back, byte
for byte.

Every parameter comes from the loaded world (`openswos_world`).

The oracle (`src/oracle`) compares each unit with upstream's; the command line's golden tests
compare whole careers' saves with those of the real game.
