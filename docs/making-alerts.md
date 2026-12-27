# Making alerts

An alert is a folder with a text file called `alert.ini` and, if you like, sounds:

```
my-alerts
└── fuel-panic
    ├── alert.ini
    ├── low_1.wav
    └── low_2.wav
```

Put it in the `my-alerts` folder next to `StarParable.exe`. New and changed files are
noticed within two seconds, also while it runs, so you can try things out as you go. If something is
wrong, it says in which line.

## The shortest alert

```ini
title = Fuel panic

[low]
when = fuel < 15
say = Fuel at {fuel} percent.
```

While `when` holds, the rule `[low]` speaks. It plays a sound whose name starts with `low`. If
there is none, the Windows voice says the text. The text is also shown in the window. Without
a `say`, the window shows the name of the rule, so pick one that reads well, such as `air_again`.

## Try it out

1. Press **I** in the window of The Star Parable to see everything it knows right now.
2. Pick something from [facts.md](facts.md), the list of all facts and moments.
3. Write the alert, and choose a limit that is already reached, such as `fuel < 101`. You hear
   it at once, and can then change the limit to the right one.

`StarParable.exe --check` checks all alerts without the game.

## Conditions

| You write | It holds when |
|---|---|
| `fuel < 20` | the number is below 20. Also `<=`, `>`, `>=`, `=` and `!=` |
| `oxygen is falling` | the number went down when it last changed. Also `rising` |
| `landed`, `landed is yes` | a yes-or-no fact is yes |
| `not landed`, `landed is no` | it is no |
| `gear is deployed`, `gear is not deployed` | a fact has, or does not have, this value |
| `location contains "Hurston"` | a text has this in it. Capitals don't matter |
| `helmet is unknown` | the log does not say |

Join them with `and`, `or` and brackets: `in_vehicle and (fuel < 20 or hull < 50)`. Without
brackets, `and` goes first.

Nothing holds because of something unknown. Without a vehicle, `fuel < 20` does not hold, and
`not fuel < 20` does not either.

## Things that happen

Some things are over as soon as they happen. Use `on` instead of `when` for them:

```ini
[paid]
on = notice Awarded * aUEC
say = You were paid {1} credits.
```

| You write | It speaks when |
|---|---|
| `on = event downed` | the game reports this event |
| `on = notice Awarded * aUEC` | a notice that starts like this appears on your HUD |
| `on = log <some text>*more` | a line with this in it is added to `Game.log` |

`*` stands for anything. In `say`, `{1}` is what the first `*` stood for, `{2}` the second.
Capitals matter here. A rule can have several `on` lines, and a `when` that must hold as well.

While something else is playing, the news waits up to 10 seconds. After that it is dropped.

## Everything a rule can have

| Line | Meaning | Without it |
|---|---|---|
| `when` | The condition | Needed, unless there is an `on` |
| `on` | Something that happens, see above | |
| `say` | The text, with `{fact}` for what a fact is right now | Only a sound can play |
| `sounds` | How the names of fitting sounds start, best first, with commas | The name of the rule |
| `after` | How many seconds `when` must hold before it speaks | 0.5 |
| `repeat` | Pauses between repeats in seconds. `1, 1, 5`: twice after 1 second, then every 5 | It speaks once |
| `ends` | How many seconds `when` must not hold before it counts as over, so that it can speak anew | 1 |
| `priority` | `low`, `normal` or `high`. Higher ones cut lower ones off, all others wait until it is quiet | `normal` |
| `again` | Like `sounds`, for repeats | The same sounds |
| `fed_up` | Like `sounds`, for when it has happened too often | Never |
| `answers` | The name of another rule. This one plays the sound with the same number: `back_3` after `gone_3`. If there is none, any of its sounds | Any of its sounds |
| `patience` | How many times is too often, over the whole session | 3 |
| `follows` | Names of other rules. Once one of them has spoken, this one speaks a single time when `when` holds. See [The relief afterwards](#the-relief-afterwards) | |
| `within` | With `follows`: how many seconds after the other rule was last true this one may still speak | The `ends` of the other rule |
| `silent` | `yes` if it says nothing itself, and is only there for rules that follow it | It speaks |
| `anew` | Names of other rules. Once one of them has spoken, this one counts as over, so that it can speak anew. They can be `silent` | Only `ends` decides |
| `title`, `about` | A name for the rule and what it is for, in the editor. See [What players change](#what-players-change) | `very_low` becomes "Very low", and nothing explains it |
| `note` | What a setting is for, in the editor: `note = food <: He speaks below this.` Several lines are fine | A general text |
| `behavior` | A number that goes up when the rule works differently: see [What players change](#what-players-change) | 1 |
| `cancel` | Something that happens, written like `on`. It ends the wait of a rule with `follows`. Several lines are fine | Nothing does |

With `on` or `follows`, the first number of `repeat` is the shortest time between two times it speaks. What
happens sooner is let go. `again` and `ends` do nothing then, and with `on`, neither does `after`.

### Keeping it quiet

An alert that speaks too often gets switched off. Before you keep one, ask:

- **Would you do something about it at once?** If not, leave it out, or show it with `show` instead.
- **Does the game say it already?** Then don't talk over it. Say what it leaves out, or wait, see
  [below](#if-it-is-still-not-over).
- **Does it have to come again?** Without `repeat` it speaks once, which is usually enough.
- **Can the value waver?** A value that goes up and down around your limit sets the alert off again and
  again. A longer `ends` prevents that.
- **Is it true on the ground, too?** Ships report 0 for much of what is switched off, and `shields` are 0
  after every change from NAV to SCM, until they have recharged. So our alerts ask for more:
  `shields < 5 and shields is falling and power.shields and not landed`.

### The relief afterwards

A warning is nicer when somebody also notices that it is over. That is what `follows` is for:

```ini
[hull]
when = hull < 50
say = The hull is badly damaged.

[hull_fixed]
follows = hull
when = hull >= 90
within = 1800
cancel = event leave_seat
cancel = event dead
say = The ship is repaired.
priority = low
```

`[hull_fixed]` only speaks if `[hull]` has spoken before, and once per warning.

- **Give it time with `within`.** A repair takes minutes. Without `within`, the relief would have to come
  right after the warning ends, which is a second by default.
- **Leave a gap between the two limits,** here 50 and 90. Otherwise a value that wavers around the limit
  brings warning and relief in turns.
- **Use `cancel` where it would not be true.** After leaving the seat, a healthy hull could be that of
  another ship.
- It may cut off the warning that it follows, because that is no longer true. Other warnings are only
  cut off by a higher `priority`, so use `low` unless it is urgent.
- If two rules follow the same one, only the first to speak does.

### If it is still not over

The game tells you itself when your shields are down. A reminder only helps if they stay down. For that, one
silent rule notices the moment, and a second one waits:

```ini
[shields_lost]
when = shields < 5 and shields is falling and power.shields
silent = yes
ends = 30

[shields_down]
follows = shields_lost
when = shields < 2 and power.shields
after = 10
say = Shields still down.
```

If the shields recover within the 10 seconds, nobody says anything.

Before the first rule, the file can have:

| Line | Meaning |
|---|---|
| `title` | The name that you see in the window |
| `about` | One sentence on what it is for |
| `note` | What a setting is for, in all rules: see [What players change](#what-players-change) |
| `enabled` | `no` if it starts switched off. Press **A** to switch it on |
| `show` | Facts to show in the window when they change, with commas |

Lines that start with `#` are comments.

## When an alert goes wild

Press **B** in the window of The Star Parable to block the rule that spoke last, or click what it said and
then **Block this**. That stops the rule, keeps it quiet until you close the program, and shows its name, such
as `Ship damage [missile]`. The other rules of the alert still work. Press **B** again if the next one is wild
too, and **U** to let all of them speak again.

If it keeps happening, a longer `repeat` or `ends` usually helps, or a limit that is further away. You
can set those without touching a file: press **E**. To switch off a whole alert for good, press **A**.

## What players change

With **E**, players change the limits in `when`, and `after`, `repeat`, `ends`, `within`, `patience` and `priority`. That goes on
top of the alert file, also of your own ones, and into `changes.txt` in `%LOCALAPPDATA%\StarParable`:

```ini
[food-and-water/hungry]
behavior = 1
food < = 30
```

You can edit that file, too: it is read again at once. If a condition has the same comparison twice, the second one is
`food < #2`.

The editor explains each of them, so tell players what they need to know:

```ini
[hungry]
title = Hungry
about = You need to eat. At 0 percent, you start to lose health.
note = food <: He speaks once food drops below this. Raise it to be reminded earlier.
when = food < 20
say = You are starving.
```

Each limit needs a `note`: without one, there is only what the fact means. The other settings have a text
that usually fits, and a `note = after: ...` replaces it. A `note` before the first rule is for all rules. What
the rule says is added on its own. A test makes sure that our own alerts explain everything.

A new version of an alert can have other defaults and other conditions, and all of this stays. It is only removed if
its rule or its limit is gone, or if the rule has a higher `behavior` now. So **raise `behavior`** if a value that somebody
chose for the old rule would be wrong for the new one, for example because a limit is about something else now,
or because `climb < -30` has another `climb <` in front of it. Raise it for nothing else: players lose what they set.

## Your own facts

An alert can remember what happened and use it as a fact:

```ini
[fact monitored]
yes = notice Entered Monitored Space
no = notice Exited Monitored Space

[alone]
when = monitored is no and in_vehicle
say = Nobody is watching this space.
```

The values can be any words: `[fact door]` with `open = ...` and `shut = ...`. The fact is
unknown until one of these things happens, and only this alert can use it.

## Places

An alert can name places, and then hear when you arrive at one:

```ini
[place levski]
match = Nyx > Levski

[levski]
when = arrived is levski
say = Levski.
after = 0
priority = low
```

The fact `arrived` names each place once a session: half a minute after you got there, and not while
you fight or travel. It stays unknown until you have made a quantum jump or gone through a jump
tunnel, so that it never names the place where you spawned or woke up. After it, the next place waits
four minutes, so that arrivals don't pile up. If you are at several places at once, only the deepest
is named: the station, and not the planet around it. `jump_to` names the system ahead while you are
still in a jump tunnel, such as `nyx`, as soon as the game knows it.

`match` looks at each level of `location` and of `location_id`, outermost first: `Nyx System > Nyx >
Delamar > Levski`. A level fits if it has the words in it: `Levski` fits `Levski`, and `Pyro I` does
not fit `Pyro IV`. `=` asks for the whole level: `=ArcCorp` is the planet and not `ArcCorp Mining
Area 045`. Parts with `>` must fit in this order, each deeper than the one before: `Pyro > Nyx
Gateway` is the Nyx Gateway in Pyro, not the one in Stanton. A place can have several `match`
lines; any of them will do. Capitals don't matter, but the names shown are in the language of your
game, while `location_id` has the same names everywhere.

## Sounds

Only `.wav` files with 8, 16, 24 or 32 bits can play. Others, such as `.mp3`, must be converted
first: `tools\prepare-recordings.ps1` does that and makes them as loud as ours. How to use it, and
how to record lines like the narrator's, is in [narrator-voice.md](narrator-voice.md).

The start of the name says which rule a sound is for: `low.wav`, `low_2.wav` and
`Low fuel siren.wav` are all for `[low]`. A sound with any other name is for the first rule in
the file. With several that fit, each plays once in random order before any comes again.

**More sounds for an alert that came with the program:** make a folder with the same name in
`my-alerts`, for example `my-alerts\suffocation`, and put your sounds in it. They play in turn
with ours. To change its rules too, copy its `alert.ini` there and edit the copy, which then
counts instead of ours. Don't change anything in `alerts`: a new version replaces that folder.
Packages (press **P**) are in `packages`, one folder each, with alerts in them that work the same way: they
add to ours, and yours in `my-alerts` win over both.

**Voices:** sounds in a folder inside the alert, such as `suffocation\narrator\helmet_off_1.wav`,
belong to the voice `narrator`. Press **V** to change the voice. `narrator` is shown as the
language English, a folder such as `narrator-german` as German, and `narrator-german-legacy`, our first
German voice, as German legacy. An alert that does not have the
chosen voice uses its first one, by the alphabet. If a voice has no sound for a rule, the Windows
voice says the text. Sounds outside such a folder play with every voice.

## A longer example

[alerts/suffocation/alert.ini](../alerts/suffocation/alert.ini) uses almost everything on this
page. It warns quickly while there is little time, gets annoyed if you keep forgetting your
helmet, and has something to say when you finally put it on, or find air without it.

## What an alert cannot do

Alerts only speak. They cannot press keys, start programs or send anything, and there is no way
to add that: CIG's developer terms do not allow telemetry to set off an action in the game. An
`alert.ini` from somebody else can therefore annoy you, but not harm you.
