THE STAR PARABLE
================

A narrator for Star Citizen. He speaks up when there is no air and your helmet is off, when
a missile is coming while you cannot drop decoys, or when you are about to land without
landing gear. If you ignore him, he takes it personally. You choose what he tells you, and you can make your own alerts.

This is an unofficial fan project. It is neither endorsed nor supported by Roberts Space
Industries or Cloud Imperium Games, and has nothing to do with the makers of The Stanley
Parable, whose way of telling a story inspired it.


BEFORE YOU START
----------------
- It only speaks. It never presses anything: you put the helmet on yourself (Alt+H).
- Don't bet your life on it. Some things, such as your helmet, are not in the game's
  telemetry, so the tool reads them from the game's log file, Game.log. CIG does not
  document that file, so a patch can break it, and CIG's developer terms do not clearly
  allow reading it.
- It must run on the same PC as the game. Windows 10 or 11, 64-bit. There is nothing
  else to install.


START
-----
1. Unzip the whole folder anywhere. Keep the files together.
2. In the game, open Options > Comms, FOIP, VR & Head Tracking and scroll to the end of
   the list:
     Game Telemetry           Yes
     Game Telemetry Actions   can stay on No
     Local Services Access    Local Only
3. Start StarParable.exe. Windows may warn about an unknown publisher, because the file is
   not signed. If you trust where you got it: More info > Run anyway. If you don't, you
   can read the source code and build it yourself.
4. That's all. Almost every alert is on. Click the switch in front of an alert to turn it
   on or off.

The telemetry needs a passphrase, which The Star Parable reads from the settings of the
game. If it doesn't find one that works, it asks you: click "Game Telemetry Passphrase" in
the game to copy it, paste it into the window and press Enter.

Leave the window open while you play. Close it to stop. If the game crashes or you close
it, the narrator waits and carries on when the game starts again.


THE WINDOW
----------
Left, the story: what he says, word for word. Urgent lines are red, with a bar in front.
Click a line to see which alert and file it was, to play it again, or to block it. A
right-click offers the same.

Right, the alerts: the switch turns one on or off, and next to it you see what it did last.
Click a name to see what the alert is for.

Below, the console: the same in the words of a log. "Known right now" shows everything that
alerts can use. "Copy all" copies both, for a bug report. "Hide console" leaves more room
for the story.

The window is dark. The sun at the top changes that, and the moon back. It remembers its look, size and
place. If you prefer a console, start it like this:

  .\StarParable.exe --console


KEYS
----
Everything also works with the mouse. Click the window, then:

  A      go to the alerts. The arrow keys choose one, and Space switches it on or off
  E      edit the chosen alert: its limits, how long he waits and how often he repeats
         himself. Choose a line, press Enter, type a value and press Enter again
  + -    louder and quieter. It starts at 50% of the recordings' full volume
  V      change the language: English or German. Only there if you have the package
         German (press P), or have added a voice of your own
  T      play a random sound. Each one comes once before any comes again
  F      only play sounds with a certain text in their name: type it and press Enter.
         Empty the field and press Enter to play all again
  B      block what spoke last, if it has gone wild. The rest of the alert still works.
         It stays quiet until you close this program, even if the game crashes
  U      let everything that you blocked speak again
  I      show everything that is known right now, or the console again
  L      open the log, which tells why an alert spoke or stayed quiet
  N      update. Only there if a new version is out
  P      packages: German, and add-ons such as Arrivals. Tick one to install it,
         untick it to remove it. It downloads only what you tick
  W      watch for updates, or stop. You can still drop a new version on
         the window when it is off
  D      switch between dark and light
  Ctrl   with + or - makes the text larger or smaller, and with 0 normal again

It remembers what you change, except for B. To set something for one run only:

  .\StarParable.exe --volume 40 --filter helmet

The filter never silences an alert. If it leaves no sound that fits, another one plays.


UPDATES
-------
When a new version is out, a green bar says so. Click "Update now": it downloads the new
version, puts it in the place of the old one and starts again. Or drop the .zip of a version
on the window, and it does the same without a download.

It downloads only the files that are new, which is often less than 1 MB, and all of it if
that does not work.

It never does that unless you tell it to. Your my-alerts folder, your packages and your
settings stay as they are, and the packages are updated too. The version before stays in the folder old-version until the next update. If
something goes wrong, everything goes back to how it was, and the bar says why.


CHANGE THE ALERTS
-----------------
Click the cog next to an alert. A change counts at once. "Default" puts one value
back, and "All back to default" the whole alert.

Only what you changed is saved, in %LOCALAPPDATA%\StarParable\changes.txt, and updates keep it.
A value is only removed if its alert works differently now, and the console tells you so.


YOUR OWN SOUNDS AND ALERTS
--------------------------
Put them in the my-alerts folder. README.txt in there explains how. Updates leave it alone.

These guides are in the docs folder and open in any text editor:

  making-alerts.md    how alerts work, step by step
  facts.md            everything an alert can use
  narrator-voice.md   how to record lines with ElevenLabs that sound like the narrator, or
                      with a voice of your own

Coming from Helmet Alert? Your passphrase, volume and filter carry over. Copy your sounds
from my-sounds to my-alerts\suffocation.


IF IT DOES NOT WORK
-------------------
An alert spoke when it should not have, or stayed quiet? If you can make it happen again,
press R, let it happen, and press R once more. The folder with the report opens, and the page
where you can open an issue. Read through the report, then drop it into the issue and say what
you expected to hear. If it goes wrong right at the start, start the program with --debug.

It finds the game, its port and its log file by itself, also for PTU. If that fails, open
a terminal in this folder and say where they are:

  .\StarParable.exe --port 2942 --log "C:\Games\StarCitizen\LIVE\Game.log"

Contracts, Favorite contracts and Law only work while the game is in English.

To hear every sound once, and to check the files of all alerts:

  .\StarParable.exe --test
  .\StarParable.exe --check

The terminal does not wait for them: press Enter if it seems to hang afterwards.

Still stuck, or a question about privacy? Open an issue on the GitHub page where you got
this.


YOUR DATA
---------
- It reads the telemetry of your game, with your player name to find your lines in the
  log, and Game.log. To know your favorite contracts, it also looks through the older logs
  of the last 30 days, which the game keeps in the logbackups folder.
- None of that is sent anywhere.
- It keeps a log of its own, so that you can find out why an alert spoke or stayed quiet:
  press L. The log has what changed in the game, such as your health, ship and location,
  but not your name, your balance or lines of Game.log. It also has what the narrator
  said, such as what a contract paid. It is log.txt in
  %LOCALAPPDATA%\StarParable, and never grows beyond 5 MB, plus the one before,
  log-older.txt. Look through it before you give it to somebody.
- If you press R, it records the problem in a report: what the game told about you and your
  ship, your alerts, the end of the log, and what the narrator said. Not your player name,
  your balance or lines of Game.log. It is in the folder reports next to the log until you
  delete it, and the program never sends it anywhere.
- At every start and then every 15 minutes, it asks GitHub for the number of the latest
  version, and tells you if yours is older. It downloads the latest one only if you click
  "Update now" or press N, after asking once more which one that is, and only from GitHub.
  GitHub sees your IP address, as with any website, and nothing about you or your game. To
  switch the question off, click "Updates" at the top of the window, or start it once like this:
    .\StarParable.exe --updates off
- It reads the telemetry passphrase from the settings of the game, in this file next to
  Game.log, takes nothing else from it and changes nothing in it:
    USER\Client\0\Profiles\default\attributes.xml
- If you had to type the passphrase in, it is stored encrypted for your Windows account,
  next to your other choices, in %LOCALAPPDATA%\StarParable. Other programs running under
  your account could still decrypt it.
- To remove everything, delete this folder and %LOCALAPPDATA%\StarParable, and
  also %LOCALAPPDATA%\HelmetAlert if you used Helmet Alert.


CREDITS
-------
Voices: generated with ElevenLabs (elevenlabs.io), "Giles - Aristocratic British Narrator"
and, in the package German legacy, "Rupert - Your Proper Gentleman".
The telemetry field numbers come from the API definitions in CIG's Star Citizen SDK 5.0.4.
See the licenses folder. Nothing from Star Citizen or The Stanley Parable is included: no
sounds, no voices and no lines.
