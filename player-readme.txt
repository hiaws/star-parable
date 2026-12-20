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
4. That's all. Every alert is on. Press A to switch off what you don't want to hear about.

The telemetry needs a passphrase, which The Star Parable reads from the settings of the
game. If it doesn't find one that works, it asks you: click "Game Telemetry Passphrase" in
the game to copy it, paste it with a right-click and press Enter.

Leave the window open while you play. Close it to stop. If the game crashes or you close
it, the narrator waits and carries on when the game starts again.


THE WINDOW
----------
The log shows what he said and when: red is urgent, yellow and blue can wait a little, and
green means that a danger is over. Below it, a small panel shows which alerts are on, when
each one last spoke, and whether the game is connected. It needs a window of at least 41
columns and 10 rows, and from about 90 columns on, it shows the alerts in two columns. In a
low window, it leaves out some alerts. Press A to see all of them.


KEYS
----
Click the window, then:

  A      switch alerts on or off
  + -    louder and quieter. It starts at 50% of the recordings' full volume
  V      change the language: English or German. Only there if you have the German
         download, which has both, or have added a voice of your own
  T      play a random sound. Each one comes once before any comes again
  F      only play sounds with a certain text in their name: type it and press Enter.
         Press F and just Enter to play all again
  B      block what spoke last, if it has gone wild. The rest of the alert still works.
         It stays quiet until you close this program, even if the game crashes
  U      let everything that you blocked speak again
  I      show everything that is known right now
  N      open the download page. Only there if a new version is out

It remembers what you change, except for B. To set something for one run only:

  .\StarParable.exe --volume 40 --filter helmet

The filter never silences an alert. If it leaves no sound that fits, another one plays.


YOUR OWN SOUNDS AND ALERTS
--------------------------
Put them in the my-alerts folder. README.txt in there explains how. When you get a new
version, copy your my-alerts folder over.

These guides are in the docs folder and open in any text editor:

  making-alerts.md    how alerts work, step by step
  facts.md            everything an alert can use
  narrator-voice.md   how to record lines with ElevenLabs that sound like the narrator, or
                      with a voice of your own

Coming from Helmet Alert? Your passphrase, volume and filter carry over. Copy your sounds
from my-sounds to my-alerts\suffocation.


IF IT DOES NOT WORK
-------------------
It finds the game, its port and its log file by itself, also for PTU. If that fails, open
a terminal in this folder and say where they are:

  .\StarParable.exe --port 2942 --log "C:\Games\StarCitizen\LIVE\Game.log"

Contracts, Favorite contracts and Law only work while the game is in English.

To hear every sound once, and to check the files of all alerts:

  .\StarParable.exe --test
  .\StarParable.exe --check

Still stuck, or a question about privacy? Open an issue on the GitHub page where you got
this.


YOUR DATA
---------
- It reads the telemetry of your game, with your player name to find your lines in the
  log, and Game.log. To know your favorite contracts, it also looks through the older logs
  of the last 30 days, which the game keeps in the logbackups folder.
- None of that is recorded or sent anywhere.
- At every start, it asks GitHub for the number of the latest version, and tells you if yours
  is older. It downloads nothing. GitHub sees your IP address, as with any website, and
  nothing about you or your game. To switch this off for good, start it once like this:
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
and, in German, "Rupert - Your Proper Gentleman".
The telemetry field numbers come from the API definitions in CIG's Star Citizen SDK 5.0.4.
See the licenses folder. Nothing from Star Citizen or The Stanley Parable is included: no
sounds, no voices and no lines.
