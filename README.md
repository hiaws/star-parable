<div align="center">

<img src=".github/banner.jpg" alt="A pilot on an airless moon holds their breath, with the helmet under one arm. Next to them stand an old desk, an open book, a cup of tea and a radio microphone. The chair is empty." width="100%">

**A narrator for Star Citizen who speaks up when you are about to ruin his story.**

[Install](#install) · [What he watches](#what-he-watches) · [Make your own alerts](#make-your-own-alerts) · [Is it safe?](#what-it-does-and-what-it-doesnt) · [Build it](#build-it-yourself)

</div>

*This is the story of a pilot who took off their helmet in a place with no air.*

The Star Parable reads the game's telemetry and its log file, and tells you about the things that end stories
early: no air and no helmet, a missile while you cannot drop decoys, a landing without landing gear. If you
ignore him, he takes it personally. Once the danger is over, he is relieved, and takes the credit.

| When | What he says |
|---|---|
| No air, helmet off | "The pilot put the helmet on, because there was no air." |
| Still off | "I said the pilot put the helmet ON." |
| A missile in NAV mode | "Switch to SCM, or your decoys won't work against that missile!" |
| No landing gear | "The landing gear, please, I really shouldn't have to ask." |
| Leaving without refuelling | "We took off without refuelling, because planning is for other people." |
| Fuel runs low | "We're running low on fuel, and I suppose I'm the only one who looks at the gauge." |
| You are dying of thirst | "You can cross half the galaxy, but you can't remember to drink some water." |
| The missile is gone | "The missile is gone, and I was never worried." |
| Your favorite contract, again | "It's your favourite contract again, and I could narrate this one in my sleep." |
| Nobody flies on after a quantum jump | "Are you still in there, or am I telling this story to an empty seat?" |
| You drop dead in a safe place | "Who did that? It was the duke of a distant moon, out of jealousy, with a poisoned umbrella, and I recognised his moustache." |
| You crash | "Ah, the ground. It had been there the whole time, which, in fairness to the pilot, nobody mentioned in the briefing." |
| Your fourth crash of the evening | "Another one. By now the ground recognises the pilot, and it has started to wave whenever a ship comes in." |
| You run out of air after all | "Oh, you weren't holding your breath for effect, then. I had assumed it was some sort of dramatic pause." |

He has 372 lines, and remembers all evening how often you forgot your helmet.

He also speaks German, with 372 lines written for it, such as "Wir fliegen mit offenen Türen, und die Heizung
läuft." That is a [package](#packages). The window itself stays in English.

> This is an unofficial fan project. It is neither endorsed nor supported by Roberts Space Industries or Cloud
> Imperium Games. It also has nothing to do with the makers of The Stanley Parable, whose way of telling a
> story inspired it.

## Install

You need Windows 10 or 11 (64-bit), on the same PC as the game.

1. Download `StarParable.zip` from the Releases page of this repository, and unzip the whole folder anywhere.
2. Follow the first steps in its `README.txt`, which is [player-readme.txt](player-readme.txt) here.
3. If you like, press **P** in the window for [packages](#packages): German, and the add-on Arrivals.

## Packages

What not everybody wants is not in the download, but in the window: press **P**, or click **Packages**, which
lights up for a moment when the program starts. Tick one to install it, untick it to remove it.

- **German**: the narrator in German, for all alerts that come with the program. Press **V** to change the language.
- **Arrivals**: the lore of the places you arrive at, in English. **Arrivals in German** adds the German lines.
- **German legacy**: the first German voice, with the lines it had, for those who like it better. It is one more language
  for **V**. **Arrivals in German legacy** does the same for Arrivals.

The program asks GitHub for the list of packages when it starts, if it watches for updates (**W**), and whenever
you open the tab. It downloads a package only when you tick it. Packages are in the folder `packages`, and updates
of the program leave them alone. When a new version of one is out, it says so, and **Update all** gets it. After
an update of the program, it updates the packages that you have, too.

From version 4.0.1 on, it can [update itself](#updates).

Windows may warn about an unknown publisher, because the file is not signed. You don't have to trust it:
[build it yourself](#build-it-yourself).

## What he watches

| Alert | Speaks when | Voice |
|---|---|---|
| **Suffocation** | The air is not breathable and your helmet is off, or your oxygen runs low | Narrator |
| **Ship damage** | A missile is coming while you are in NAV mode, the shields stay down, or the hull is badly damaged | Narrator |
| **Falling** | Your ship falls towards the ground without thrust. High up he wonders, close to the ground he shouts | Narrator |
| **Landing gear** | You are about to land without it. Only in ships, not on hoverbikes | Narrator |
| **Take-off** | You leave with open doors, little fuel, a damaged ship, or without restocking your countermeasures. If you turn around at once to fix that, he notices | Narrator |
| **Fuel** | Hydrogen or quantum fuel runs low | Narrator |
| **Food and water** | You are about to starve or die of thirst | Narrator |
| **Temperature** | Your body gets dangerously cold or hot | Narrator |
| **Intoxicated** | You fly a ship although you are intoxicated | Narrator |
| **Law** | Your CrimeStat went up | Narrator |
| **Anyone there?** | A quantum jump is over, and the ship has not moved for 30 seconds | Narrator |
| **Favorite contracts** | You take one of your three favorite contracts yet again, or a contract fails | Narrator |
| **Last words** | You crash, your ship comes apart with you inside, or you die of no air, cold or heat. One surprised, slightly embarrassed remark, never an angry one. Crashing a fourth time in a session gets lines of its own | Narrator |
| **Out of the blue** | You were on foot in a safe place, such as a station or its hangar, and died from one moment to the next. He is as surprised as you are, and makes something up. At most every 5 minutes | Narrator |
| **Comings and goings** | You enter the game, go back to the menu, or the game crashes | Narrator |
| **Quantum travel** | You arrive in 15 seconds, after a jump of more than 30 seconds. Off at first: press **A** to switch it on | Narrator |
| **Contracts** | One is complete, and what you were paid | Windows |
| **Arrivals** (package) | You arrive at one of 52 places in Stanton, Pyro and Nyx, half a minute after you got there and never in a fight, or a jump tunnel nears its end. A little of the lore of the place, once a session | Narrator |

"Windows" is the voice of Windows, which reads a text aloud. It steps in wherever there is no recording.

**He knows when to be quiet:**

- **He doesn't repeat the game.** It announces every missile, so he only warns you in NAV mode, where you cannot
  drop decoys. It announces lost shields, so he only speaks if they are still down 10 seconds later.
- **He only raises his voice when you could die.** Landing gear, fuel, food and the law get a weary
  sigh, and leaving unprepared gets one remark, not one per stop.
- **You have the last word.** Press **A** to switch any alert on or off, and **E** to change when it speaks. If one goes wild, for example after a game
  patch, press **B** to block whatever spoke last until you close the program.

## The window

<img src=".github/window.png" alt="The window, dark blue with cream letters. On the left the story, with the narrator's lines. On the right the alerts, with a switch in front of each. Below them the console, a log with times and file names." width="100%">

- **The story** is what he says, word for word. Urgent lines are red and bold, with a bar in front. Click a line to see
  which rule and file it was, to hear it again, or to block it.
- **The alerts** show what each one did last. Click the switch in front of one to turn it on or off.
- **Edit alerts** below them shows the limits, waits and repeats of the alert that you chose above. Click one, type a new
  value and press Enter. See [Change the alerts](#change-the-alerts).
- **The console** says the same in the words of a log, with times and files. **Known right now** shows everything that
  alerts can use, and **Copy all** puts both on the clipboard for a bug report. If you don't
  need it, **Hide console** leaves more room for the story.

It is dark, like the place where you play. The sun at the top turns it into ink on paper, and the moon back.

Everything works with the mouse, and with these keys:

| Key | What it does |
|---|---|
| **A** | Goes to the alerts. The arrow keys choose one, and Space switches it on or off |
| **E** | Edits the chosen alert: when it speaks, how long it waits and how often it repeats |
| **+** **-** | Louder and quieter |
| **V** | Changes the language, if there is more than one |
| **T** | Plays a random line |
| **F** | Goes to the filter: only sounds with this text in their name play |
| **B** | Blocks the last alert until you close the program |
| **U** | Lets everything that is blocked speak again |
| **I** | Switches between the console and what is known right now |
| **L** | Opens the log, which tells why an alert spoke or stayed quiet |
| **R** | Records a problem, and finishes the recording: see [below](#if-something-goes-wrong) |
| **N** | Updates to a new version, if there is one |
| **W** | Watches for updates, or stops |
| **D** | Switches between dark and light |
| **Ctrl** with **+** **-** **0** | Makes the text larger, smaller, or normal again |

If you prefer a console, start it with `--console`. There, **N** only opens the download page. If its output
goes to a file, that gets the log.

## If something goes wrong

An alert spoke when it should not have, or stayed quiet? If you can make it happen again, record it:

1. Click **Record a problem** above the console, or press **R**.
2. Let it happen again in the game.
3. Press **R** once more. The folder with the report opens, and the page where you can open an issue.
4. Read through the report, then drop it into the issue and say what you expected to hear.

With the report, we can play back exactly what the alerts knew at each moment, find what went wrong, and test that it
stays fixed. It is a text file. It has what the game told about you and your ship, such as your health and location, your
alerts, the end of the log, and what the narrator said, which can have the title of a contract or what it paid in it. It
does not have your player name, your balance or lines of `Game.log`. The program never sends it anywhere: only you do.

If it goes wrong right at the start, start the program with `--debug`: then it records from the beginning.

## Updates

When a new version is out, a green bar says so. Click **Update now**: it downloads the new version, puts it in the
place of the old one and starts again, and then updates your packages. It waits until the narrator has finished his sentence.

You can also **drop the .zip of a version on the window**. That works without internet, and with a package that you
built yourself. It asks first if you already have that version.

Versions up to 4.3.0 with German cannot find an update any more: download `StarParable.zip`, drop it on the window, and
get German with **P**.

- It never updates unless you tell it to.
- It downloads only the files that are new, which is often less than 1 MB, since most of a version are recordings that
  stay the same. It checks every file at the end. If anything is not as it should be, it downloads the whole version.
- `my-alerts`, `packages` and your settings stay as they are. Everything else of the program is replaced.
- The version before stays in the folder `old-version` until the next update. If the new one does not start,
  everything goes back to how it was.
- To go back to an older version later, unpack its `.zip` yourself.

## Change the alerts

Is food at 20 percent too early for you, or does he nag too often? Click the cog next to an alert, or choose it
and press **E**, and set:

- the limits, such as **Food below**
- how long something must last before he speaks, and how long it must be gone before he can start over
- the pauses between repeats, such as `10, 60`: once after 10 seconds, then every minute. `never` for no repeats
- the priority: `low`, `normal` or `high`. Higher ones cut lower ones off

Each setting explains what it does, next to an example of what he says. It counts at once, without a restart. **Default** puts one value back, and **All back to default** the whole alert.

Only what you changed is saved, in `changes.txt` in `%LOCALAPPDATA%\StarParable`. So an update still improves everything
else, and leaves your values alone, even if a default changes. One is only removed if it no longer means the same,
because its alert works differently now. The console tells you if that happens.

## Make your own alerts

Underneath is a tool for spoken alerts of any kind. Every alert is a folder with a small text file and, if you
like, sounds. You can change the ones that come with it and make your own, without programming:

```ini
title = Fuel

[low]
when = fuel < 25
say = Fuel at {fuel} percent.
```

Put the folder into `my-alerts`, and it works at once, without a restart.

| Guide | What is in it |
|---|---|
| [Making alerts](docs/making-alerts.md) | How the files work, step by step |
| [Facts and moments](docs/facts.md) | Everything an alert can use |
| [Sounding like the narrator](docs/narrator-voice.md) | How to write and record lines with ElevenLabs that fit ours, with the same narrator or a voice of your own |

Alerts and voices that others may like are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md).

## What it does, and what it doesn't

- **It only speaks.** It never presses anything and cannot send the game a command. CIG's developer terms
  do not allow telemetry to set off an action in the game.
- **Your data stays on your PC.** It reads the telemetry and `Game.log` of your game, and sends none of it
  anywhere. To know your favorite contracts, it also looks through the older logs of the last
  30 days, which the game keeps in `logbackups`.
- **It keeps a log of its own,** so that you can find out why an alert spoke or stayed quiet: press **L**. The log
  has what changed in the game, such as your health, ship and location, but not your name, your balance or lines
  of `Game.log`. It also has what the narrator said, such as what a contract paid. It is `log.txt` in `%LOCALAPPDATA%\StarParable`, and once it has 5 MB, it becomes `log-older.txt` and
  a new one begins. Look through it before you give it to somebody. Reports that you recorded with **R** are in `reports`
  next to it, until you delete them.
- **It looks for new releases.** At every start and then every 15 minutes, it asks GitHub for the number of the latest
  one, and tells you if yours is older. It downloads the latest one only if you click **Update now** or press **N**, after
  asking once more which one that is, and only from GitHub. GitHub sees your IP address, as with any website, and nothing about you or your game. To switch the
  question off, click **Updates** at the top of the window, or start it once with `--updates off`.
- **It finds the passphrase itself.** The game keeps the telemetry passphrase in its own settings, in
  `USER\Client\0\Profiles\default\attributes.xml` next to `Game.log`. It reads it there each time it connects, takes nothing
  else from that file and changes nothing in it.
- **What it saves:** your choice of volume, language, filter, alerts, what you changed in them, and release check, and the place and look of the window, in
  `%LOCALAPPDATA%\StarParable`.
  Only if it cannot find a passphrase that works, it asks you for it, and saves what you typed there, too, encrypted
  for your Windows account. Other programs that run under your account could decrypt it.
- **Don't bet your life on it.** A game patch can change the telemetry or the log, and alerts can then be
  wrong or missing. CIG does not document `Game.log`, and its developer terms do not clearly allow reading
  it. The state of your helmet, contracts and law come from there.
- The notices that Contracts, Favorite contracts and Law look for are those of the English game.

## Build it yourself

You need [Rust](https://rustup.rs) 1.64 or newer; its installer also offers the Microsoft build tools it
needs. Then, in this folder:

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

This runs the tests and makes both downloads in `dist`, and `dist\StarParable` to use right away. There are no
dependencies beyond Rust's standard library, so the build downloads nothing and this repository is all
the code there is. What you put in `dist\StarParable\my-alerts` stays there when you build again, and is never
packed.

The script prints the SHA-256 of `StarParable.exe`. The build time is not stored in the file, so the same source
gives the same hash with the same versions of Rust, the Microsoft build tools and the Windows SDK. With
other versions the hash differs, and that alone means nothing.

## How it works

```mermaid
flowchart LR
    T[Telemetry<br>20 times a second] --> F[Facts<br>fuel = 24, helmet = off]
    T --> M[Moments<br>downed, contract complete]
    L[Game.log] --> F
    L --> M
    A[alert.ini files] --> E[Engine<br>who speaks, and when]
    F --> E
    M --> E
    E --> V[Voice<br>a sound, or the Windows voice]
```

<details>
<summary><b>Which file does what</b></summary>

| File | What it does |
|---|---|
| [src/main.rs](src/main.rs) | Finds the game, follows it, handles keys and options |
| [src/alerts.rs](src/alerts.rs) | Reads the alert files |
| [src/condition.rs](src/condition.rs) | Conditions, such as `helmet is on and oxygen < 90` |
| [src/engine.rs](src/engine.rs) | Decides when which alert speaks |
| [src/facts.rs](src/facts.rs) | What is known about the game right now |
| [src/telemetry.rs](src/telemetry.rs) | Turns telemetry into facts |
| [src/gamelog.rs](src/gamelog.rs) | What happens in `Game.log`, and whether the helmet is on |
| [src/contracts.rs](src/contracts.rs) | Which contracts you take most often |
| [src/voice.rs](src/voice.rs), [src/wav.rs](src/wav.rs) | Which sound to play, and its volume |
| [src/window.rs](src/window.rs) | The window: the story, the alerts and the console |
| [src/controls.rs](src/controls.rs) | What the window is made of: buttons, lists and text of Windows |
| [src/screen.rs](src/screen.rs) | Tells the window what there is to show, or shows it in a console |
| [src/settings.rs](src/settings.rs) | What it remembers |
| [src/journal.rs](src/journal.rs) | Its log. Apart from this, the settings, updates and packages, nothing writes files |
| [src/visits.rs](src/visits.rs) | How you got into the game, and whether it crashed |
| [src/profile.rs](src/profile.rs) | Reads the passphrase from the game's settings |
| [src/http2.rs](src/http2.rs), [src/hpack.rs](src/hpack.rs) | The connection to the game. It connects only to `127.0.0.1` and can make only one call, which reads telemetry |
| [src/update.rs](src/update.rs) | The only code that uses the internet. It asks GitHub for the number of the latest release, and downloads it if you want |
| [src/install.rs](src/install.rs) | Puts a new version in the place of the old one, and everything back if that fails |
| [src/win.rs](src/win.rs) | Every other call to Windows. Only this file and controls.rs have `unsafe` code |
| [build.rs](build.rs) | Puts the icon, [icon/StarParable.ico](icon/StarParable.ico), into the program |
| [tools/prepare-recordings.ps1](tools/prepare-recordings.ps1) | Makes new recordings as loud as ours. The program does not use it |

</details>

The passphrase goes nowhere but to the game. While it looks for the game's port, it asks without the
passphrase, and only ports that `StarCitizen.exe` itself has open. With `--port` you choose the port, and it
trusts you. The telemetry connection is not encrypted, so leave *Local Services Access* on *Local Only*.

## Help and privacy questions

Open an issue in this repository. For anything that should not be public, see [SECURITY.md](SECURITY.md).

## Licences

- **The code, documentation and alert files:** [MIT](LICENSE).
- **The telemetry field numbers** come from the API definitions in CIG's Star Citizen SDK 5.0.4. They were
  rewritten as a table in [src/telemetry.rs](src/telemetry.rs). They are under the
  [Star Citizen Developer Terms and Licence](licenses/Star%20Citizen%20SDK%20-%20LICENSE.txt), see also its
  [notice](licenses/Star%20Citizen%20SDK%20-%20NOTICE.txt): free, non-commercial use for Star Citizen only.
  That limits what you can do with The Star Parable as a whole, too.
- **The recordings** are not under MIT. They were generated with [ElevenLabs](https://elevenlabs.io)
  (elevenlabs.io), voices "Giles - Aristocratic British Narrator" (English and German) and "Rupert - Your
  Proper Gentleman" (German legacy), and are meant for use with The Star Parable.
- **The picture at the top** was generated with Google's Nano Banana for this project.
- **Finished builds** contain Rust's standard library ([MIT](licenses/Rust%20-%20LICENSE-MIT.txt) or Apache
  2.0).

Star Citizen®, Roberts Space Industries® and Cloud Imperium® are registered trademarks of Cloud Imperium
Rights LLC. The Stanley Parable belongs to its owners. Nothing from either game is included: no sounds, no
voices and no lines.
