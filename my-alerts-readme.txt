YOUR OWN SOUNDS AND ALERTS
==========================

The Star Parable notices what you put here by itself, also while it runs. It stays yours:
updates leave this folder alone. If you unpack a new version by hand, copy it over.


SOUNDS FOR AN ALERT THAT CAME WITH THE PROGRAM
----------------------------------------------
Make a folder here with the same name as in the alerts folder, and put .wav files in it:

  my-alerts\suffocation\airhorn.wav

The start of the name says when a sound plays. For suffocation:

  helmet_off    the first warning
  still_off     again, if the helmet stays off
  fed_up        when you keep forgetting the helmet
  check_helmet  the air is bad, but the helmet could not be read
  oxygen_low    oxygen is low, also while your helmet is on
  helmet_on     you put the helmet on after a warning
  air_again     you reached good air after a warning, but your helmet is still off
  oxygen_ok     your oxygen is back to normal after a warning

For the others, look at the names in [brackets] in their alert.ini, such as missile,
shields_down and hull for ship-damage.

Add anything after that, for example "oxygen_low_siren.wav". A sound with any other name
plays for the first rule of the alert, which is "helmet off" here. Without air you have
about 10 seconds, so keep warnings to about 3 seconds. Only oxygen_low, oxygen_ok,
helmet_on and air_again have time to be long.

Other kinds of files, such as .mp3, have to be converted to .wav first.
tools\prepare-recordings.ps1 does that and makes them as loud as ours.


YOUR OWN VOICE, OR MORE LINES FOR THE NARRATOR
----------------------------------------------
A folder inside the alert is a voice. Choose it under Language in the window:

  my-alerts\suffocation\narrator\helmet_off_20.wav    one more line for our narrator
  my-alerts\suffocation\butler\helmet_off_1.wav       a new voice, called butler

docs\narrator-voice.md explains how to write and record lines with ElevenLabs, so that they
fit ours.


YOUR OWN ALERTS
---------------
Make a folder here with any name, and a text file called alert.ini in it:

  title = Fuel panic

  [low]
  when = fuel < 15
  say = Fuel at {fuel} percent.

docs\making-alerts.md explains the rest, and docs\facts.md lists everything that an alert
can use. Both open in any text editor.
