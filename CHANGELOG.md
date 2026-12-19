# Changes

## 3.0.0

Helmet Alert is now called The Star Parable, and the helmet is just one of its alerts.

- Alerts are folders with an `alert.ini` and sounds. You can change them, add your own in `my-alerts`, and
  switch them on and off. Changes work at once, without a restart.
- Alerts can use about 80 facts from the telemetry, plus events, HUD notices and lines in `Game.log`.
- New, and on from the start: ship damage, landing gear, fuel, food and water, and law. They only speak when it
  is urgent, mostly once, and not about what the game announces itself.
- New, and off until you want them: quantum travel and contracts.
- Both voices are in one download. Press V to change the voice.
- The window shows which alerts are on or blocked and when each one last spoke. The log highlights what he says
  by how urgent it is.
- Press I to see everything that is known right now.
- The first line in the window says which version you have.
- A storyteller's voice for the suffocation alert. He remembers the whole session how often you forgot your
  helmet.
- The storyteller has lines for every alert that is on.
- Notices when you reach breathable air with your helmet still off.
- The storyteller is relieved when a danger is over: the missile is gone, the shields are back, the ship is
  repaired or refuelled, the landing gear comes out, or your oxygen is back to normal.
- Press B to block an alert that has gone wild until you close the program, and U to undo it.
- A [guide](docs/narrator-voice.md) and a script for recording lines that fit the narrator, or a voice of your
  own.
- Waits for the game after a crash, and carries on when it is back.
- The first warnings come faster: without air, there are only about 10 seconds.

Coming from Helmet Alert: your passphrase, volume and filter carry over. Copy your own sounds from
`my-sounds` to `my-alerts\suffocation`.

## 2.0.0

Helmet Alert, rewritten in Rust.
