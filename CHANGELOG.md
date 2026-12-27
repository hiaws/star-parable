# Changes

## 4.7.1

- Quantum travel no longer says that only the narrator was talking, or that somebody should wake the pilot. That sounded
  wrong for everybody who talks to friends or streams. English and German have two new lines instead, and German Legacy
  has two fewer.

## 4.7.0

- German has a new voice: the English narrator now speaks it himself. All 590 German lines are recorded anew, and nearly
  all of them reworded, so that he talks to you instead of reading to you.
- The first German voice is still there, with its lines: get the package **German Legacy**, and **Arrivals in German
  Legacy** for Arrivals.
- **Language** at the top is a list of all languages and voices that you have. Packages are in groups by their language.
- Alerts have a switch each. What was called an alert until now is an **alert group**, and under **Edit alerts**, you can
  switch off a single alert in it.
- **Block last alert** switches off just that alert, and it stays off until you switch it on again. Until now, it was only
  blocked until you closed the program.
- The console and what is known right now are together in the tab **Troubleshooting**, with **Open log** and **Record a
  problem**.
- **Info** tells what the program is and links to GitHub. Whether it watches for updates is there, too. That is on unless
  you switched it off.
- Press the left **Alt** key to see the key of every button, and press it with **Alt**, such as **Alt+B**. The letters alone
  no longer do anything in the window. With `--console`, they still do.
- **Packages** has a dot when there is a package or an update that you have not seen yet.
- **Only sounds named** is gone, and so is its key **F**. If you had saved a text there, all sounds play again. Whoever
  records a voice can still use `--test --filter TEXT`.

## 4.6.1

- Each alert has a cog at its right end. Click it to edit the alert.
- **Edit alerts** explains itself. Each part of an alert has a proper name instead of one such as [very_low], and says when it
  speaks and what you hear then. Each setting says what it does, and which way to turn it. Values have units, such as
  900 s (15 min).
- The field to type in is next to the list, if the window is wide enough, and what only works behind the scenes comes last.

## 4.6.0

- You can edit the alerts. Choose one and press **E**, or click **Edit alerts**: you see its limits, how long he waits and how
  often he repeats himself, and can change all of it. It counts at once.
- What you change is saved apart from the alerts, and only that. Updates keep it, and still improve everything else. A value
  is only removed if its alert works differently now, and the console tells you so.
- He reminds you to eat and drink at 20 percent instead of 10.
- **Packages** stands out for a minute after the start instead of 3 seconds, or until you open it.
- After an update with something new in it, the window tells you once what that is. Hotfixes don't.

## 4.5.5

- **Update now** looks for the newest version before it downloads anything. Until now, it got the one that it had found up to
  15 minutes ago, even if there was a newer one.

## 4.5.4

- He mentions the missing landing gear only twice per landing, and hovering no longer starts it all over. He also waits for
  3 seconds instead of 1, since you may be about to do it anyway.
- He no longer makes fun of you for climbing away with the landing gear out. It did not work well, so it is switched off for
  now.
- Without a helmet, he leaves you a second more between his warnings. The first one comes as fast as before.

## 4.5.3

- Arrivals no longer tells you about the place where you already are when the program starts. The game can take minutes to
  name it, and that looked like an arrival. Now he waits until you have made a quantum jump or gone through a jump tunnel.
- He tells you about a place half a minute after you got there, and not a whole one. The planet around it no longer follows
  four minutes later, when you have long been in the city.

## 4.5.2

- "Out of the blue" notices a death in a hangar, too. The game does not count hangars as armistice zones, so whoever flew
  to a station and dropped dead next to the ship heard nothing. In your own alerts, the new fact `safe_place` knows that.
- "Out of the blue" no longer cares how healthy you were. It wanted full health, so 98 was enough to keep it quiet. Now
  only a slow death is no surprise.
- A short gap in telemetry right after a death no longer swallows his reaction, and such gaps after a spawn no longer keep
  him from telling you about the places where you arrive.
- The log says so when he had something to say, but too soon after the last time.
- His last words and his surprise no longer wait until he has finished telling you about the place where you arrived.
- A small update no longer turns into a large one because GitHub did not answer once: it asks again.

## 4.5.1

- "Out of the blue" no longer misses a death. It waited for the game to say that you are dead, which the game often
  forgets. Now it goes by your health alone.
- Once you are back on your feet, he gets himself out of the very story that he told when you dropped. There are eight new
  lines for that, in English and German. In your own alerts, `answers` does the same: `back_3` follows `gone_3`.
- **Packages** lights up for three seconds when the program starts, so that nobody misses German and Arrivals.
- There is only one download now, `StarParable.zip`. German is a package: press **P**. If you have 4.3.0 or older with
  German, download it yourself and drop it on the window.
- "Report a problem" is called **Record a problem** now, since that is what it does.

## 4.5.0

- Updates are small: only the files that are new are downloaded, for the program and for packages. Most of a version are
  recordings, so an update without new ones takes less than 1 MB in place of 79. Every file is checked at the end, and if
  anything is not as it should be, all of it is downloaded as before. The update to this version is still a large one.

## 4.4.4

- Report a problem: press R, let it happen again, and press R once more. You get a file to attach to an issue, with all
  that the alerts knew at each moment, so that it can be played back and fixed. The program never sends it anywhere. With
  `--debug`, it records from the start. `--replay FILE` shows what the alerts say to a report, then and now.
- "Out of the blue" speaks again when you drop dead another time, but at most every 5 minutes. Until now, it did once
  until you closed the program.
- Nobody tells the dead to put on a helmet, eat, drink or warm up any more. The warnings about air, food, water and
  temperature went on while you were dead or knocked out.
- For your own alerts: `repeat` now also works together with `follows`. It is the shortest time between two times the
  rule speaks.

## 4.4.3

- Waking up after a death is no longer taken for a journey. If you died in one system and woke up in another, Arrivals
  told of a jump tunnel, and four minutes later of the place where you woke up.
- A log tells why an alert spoke or stayed quiet: press L. It has what changed in the game, and for each rule when its
  condition began or stopped to hold. It stays on your PC, without your name or your balance. See "What it does, and what
  it doesn't" in the README.

## 4.4.2

- With the tab "Known right now" or "Packages" open, a new line in the console no longer shows the console on top of
  it.

## 4.4.1

- A package on its way now shows how far it is: "downloading: 34 of 113 MB, 30%", then "unpacking", then "installed".
  In 4.4.0 the window lost sight of it as soon as it started, so the tick went off again and nothing was said until it
  was there. A package that another one needs comes first, and the other one waits for it.
- Untick a package while it downloads to cancel it. If it was an update, the version you have stays.
- The window no longer redraws everything while a package downloads, only what changed.

## 4.4.0

- Packages: press P in the window for what not everybody wants, and tick it to install it. German is one now, so
  `StarParable.zip` is all you need: if you had German, the update brings the package with it. Packages stay when the
  program updates, and are updated after it.
- New package "Arrivals": the narrator tells a little of the lore of 52 places in Stanton, Pyro and Nyx when you
  arrive, and of the system ahead while you are still in the jump tunnel. Each place once a session, a minute after
  you got there, never in a fight, and never where you spawned. 218 lines in English, and 218 in German in the package
  "Arrivals in German".
- Alerts can name places with `[place ...]`, and use the new facts `arrived` and `jump_to`. See "Places" in
  docs/making-alerts.md.
- New fact `location_id`: the location with the names the game uses inside, which are the same in every language.

## 4.3.0

- A real icon: the pilot's helmet, with an open book in the visor. Windows shows it for the program file, in the taskbar
  and on the window, in place of the little page.
- The switch for updates moved to the top of the window, next to the language, because it is a setting and not part of the
  console. Where there is room it says "Watch for updates", otherwise "Updates".
- "Light mode" is a sun now, and "Dark mode" a moon, so that the top of the window fits in one row.
- While it watches, it asks GitHub again every 15 minutes, so a new version shows up without a restart. Each version is
  told only once.

## 4.2.0

- "Watch for updates" above the console, or W, switches the question for new versions on and off. Switched on, it
  asks GitHub right away.

## 4.1.0

- New alert "Last words": the narrator has one remark when you crash, when your ship comes apart with you inside, or when
  you die of no air, cold or heat. He is surprised, ironic or a little embarrassed for you, but never angry. Cold and
  heat are nobody's fault, so there he is only kind. From the fourth crash in a session he has other lines. Crashes and
  ships that come apart come from `Game.log`, which CIG does not document. Other deaths stay without comment, because
  the game does not say what killed you.

## 4.0.1

- Updates take one click: "Update now" downloads the new version, puts it in the place of the old one and starts again.
  Or drop the .zip of a version on the window. Your own alerts and settings stay, the version before is kept in the folder
  `old-version`, and if anything goes wrong, everything goes back to how it was. This version still has to be unpacked
  by hand.

## 4.0.0

- The Star Parable has a real window. On the left is the story: what the narrator says, word for word. On the right are
  all alerts, with a switch to turn each one on or off, and what it did last. Below them is the console, with the same
  log as before and the file that was played.
- Everything can be done with the mouse, and all keys still work. Click a line of the story to see which rule and file it
  was, to play it again, or to block it. Right-click for the same in a menu.
- You can block a single rule, and let a single one speak again.
- "Known right now" shows everything that alerts can use, and keeps it up to date.
- "Copy all" puts the log and everything known right now on the clipboard, for a bug report.
- If the passphrase is needed, the window has a field for it, and Ctrl+V works.
- Text can be selected, and made larger with Ctrl and +. The window remembers its size and place.
- The window is dark, in the colors of the night sky. "Light mode" or D changes it to ink on paper.
- The console can be hidden, to leave more room for the story.
- The console of earlier versions is still there: start the program with `--console`.
- New alert "Out of the blue": if you drop dead in an armistice zone, on foot and in full health, the narrator did not
  see it coming. He makes something up to save his story, and has a remark once you are back on your feet. The game
  does not say how somebody died, so he cannot tell your own doing from an accident. He does this once until you
  close the program.

## 3.5.1

- "Landing gear" only speaks in ships. A hoverbike is always close to the ground, so he kept asking for the landing
  gear there.
- No more warning about 0 percent fuel in seats that do not get the instruments of the ship, such as the captain's
  seat of an Idris. The game reports an empty tank there, however full it is.
- "Take-off": the remark about open doors comes after 30 seconds in the air instead of 8, so that you have time to close
  them.
- "Anyone there?": he asks whether you are still in there after 30 seconds instead of 20.
- "Quantum travel", which says that you are about to arrive, is off at first. If you had switched it on or off yourself,
  that stays as it was. Press **A** to change it.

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
