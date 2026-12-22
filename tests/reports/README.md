# Reports of players

Each `.txt` in here is a report from an issue, made with **Report a problem (R)**. `cargo test` plays all of them back
through the alerts we have now, so that what somebody reported stays fixed.

1. See what happened, and what the alerts here say to it: `StarParable.exe --replay report.txt`. The lines that start
   with `#` tell why each rule spoke or stayed quiet.
2. Change the alert or the program until the second list is right.
3. Put the report in here, with a name that says what went wrong. Its lines `said SECONDS MOOD ALERT/RULE` are what the
   test expects, so correct those: delete what should not have been said, and add what was missing after the `@` line of
   its moment.

Ask the player before you add a report: this repository is public. The `#` lines are not needed for the test, so you can
delete them.
