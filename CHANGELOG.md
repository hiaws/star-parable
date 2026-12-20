# Changes

## 3.5.0

- You no longer have to copy the telemetry passphrase. The Star Parable reads it from the settings of the game, also
  after you made a new one, and only asks you if it finds none that works. If you typed it in before, that one is
  still there, as a second try.
- New alert "Comings and goings": the narrator welcomes you when you enter the game for the first time in an evening,
  has a remark when you go back to the menu after at least 5 minutes, wonders what happened when the game crashes,
  and pretends that it didn't once you are back. If you simply close the game, he says nothing.
- A crash that leaves the game hanging is noticed at once. New fact for your own alerts: `entered`.
- If a new version is out, a colored bar above the list of alerts says so, instead of a few words at its end.

## 3.4.0

- "Quantum travel": the narrator now says himself that you are about to arrive, with 10 lines in English and 10 in
  German, instead of the Windows voice. He only does so if the whole jump takes longer than 30 seconds.

## 3.3.1

- "Quantum travel" and "Contracts" are on from the start. If you had switched one of them on or off yourself,
  that stays as it was. Press **A** to change it.

## 3.3.0

- New alert "Favorite contracts": the narrator knows which three contracts you took most often in the last
  30 days, and has a remark if you take one of them yet again, at most once in 4 hours for each. He also
  comments on a contract that failed.
- New alert "Anyone there?": if your ship has not moved for 20 seconds after a quantum jump, he asks whether you are
  still in there, and is pleased when you fly on.
- 37 new lines in English, and 37 in German.
- "Contracts", which is off at first, no longer says that a contract failed.
- New fact for your own alerts: `contract_favorite`.

## 3.2.0

- The narrator speaks German, too, with a voice and lines of his own. He is in a separate download,
  `StarParable-German.zip`, which has both languages: press **V** to change the language, or start with
  `--language german`. The window, and the few alerts that Windows reads aloud, are still in English.
- The log names the file that was played, so that you can tell us which one was wrong.
- The log no longer has a line for every change of the air or your helmet. Press **I** to see both.

## 3.1.1

- "Take-off" also notices if you used decoys or noise and leave without replacing them, or have no noise at all.
  The game does not tell how many missiles are left, so he cannot check those.
- After a remark, it looks again once you have restocked, or spent 3 minutes in an armistice zone. Until now,
  every landing made it wait for another 15 minutes, so on short trips it spoke once and never again.
- New key `anew` for your own alerts: rules that let this one speak again.
- Two new facts for your own alerts: `decoys_missing` and `noise_missing`.

## 3.1.0

- The landing gear alert also notices when you forget to put it away. If you climb for more than 5 seconds at
  the 30 m/s that the landing gear allows, the narrator has a remark about it, once per climb.
- New alert "Take-off": a remark if you leave with open doors, little fuel, hardly any decoys or a damaged ship.
  If you turn around within a minute and fix it, he has something to say about that, too. After a
  remark, it stays quiet until you were in the air for 15 minutes without landing.
- New alert "Intoxicated": a gentle remark if you fly mildly intoxicated, and a less gentle one if you had more.
- New alert "Falling": your ship sinks fast with the engines off or the thrusters broken. High above the ground
  he only wonders whether you are falling, and below 2 km he gets urgent.
- New alert "Temperature": a calm notice when your body gets dangerously cold or hot, and when it is normal again.
- It tells you when a new version is out, and N opens the download page. It asks GitHub once at every start, and
  downloads nothing. `--updates off` switches that off for good.
- The window shows the alerts in two columns if it is wide enough.
- The rude voice is gone. You can still add voices of your own, and V appears among the keys once there is one.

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
