HELMET ALERT
============

A rude voice that warns you when you are in bad air without your helmet,
or when your oxygen is running low in Star Citizen.

Unofficial, free fan project. Not endorsed or supported by Roberts Space
Industries or Cloud Imperium Games.


BEFORE YOU START
----------------
- It only warns. It never presses anything: you put the helmet on (Alt+H).
- Don't bet your life on it. The game does not report the helmet directly, so
  the tool reads that from the game's log file, Game.log. CIG does not document
  that file, so a patch can break it, and CIG's developer terms do not clearly
  allow reading it.
- It must run on the same PC as the game. Windows 10 or 11, 64-bit. There is
  nothing else to install.


START
-----
1. Unzip the whole folder anywhere. Keep the files together.
2. In the game, open Options > Comms, FOIP, VR & Head Tracking and scroll to
   the end of the list:
     Game Telemetry           Yes
     Game Telemetry Actions   can stay on No
     Local Services Access    Local Only
3. Click "Game Telemetry Passphrase" to copy the passphrase.
4. Start HelmetAlert.exe. Windows may warn about an unknown publisher, because
   the file is not signed. If you trust the person who sent it to you:
   More info > Run anyway. If you don't, you can read the source code and build
   it yourself.
5. Paste the passphrase with a right-click and press Enter. You only do this
   once, or again if you regenerate the passphrase in the game.

Leave the window open while you play. Close it to stop.


VOLUME
------
It starts at 50% of the recordings' full volume. Click the Helmet Alert window, then:

  +  louder
  -  quieter
  T  play a line to try it

It remembers the volume. To set it for one run only:

  .\HelmetAlert.exe --volume 40


IF IT DOES NOT WORK
-------------------
It finds the game, its port and its log file by itself, also for PTU. If that
fails, open a terminal in this folder and say where they are:

  .\HelmetAlert.exe --port 2942 --log "D:\...\StarCitizen\LIVE\Game.log"

To hear every line once:

  .\HelmetAlert.exe --test


CHANGE THE LINES
----------------
The lines are the .wav files in the voice folder. Add, swap or delete them, then
restart. Lines whose name starts with oxygen_low_ also play while your helmet
is on. With no files, the Windows voice speaks instead.


YOUR DATA
---------
- The tool reads your oxygen, whether the air is breathable, your player name
  (to find your lines in the log) and Game.log.
- Nothing is sent anywhere or recorded. It connects only to the game on this PC.
- The passphrase is stored encrypted for your Windows account in
  %LOCALAPPDATA%\HelmetAlert, next to your volume. Other programs running under
  your account could still decrypt it.
- To remove everything, delete this folder and %LOCALAPPDATA%\HelmetAlert.

Questions? Ask the person who sent you this.


CREDITS
-------
Voice: generated with ElevenLabs, voice "AGEIS-7".
The telemetry field numbers come from the API definitions in CIG's
Star Citizen SDK 5.0.4. See the licenses folder.
