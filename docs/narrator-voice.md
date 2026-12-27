# Sounding like the narrator

How to record more lines with [ElevenLabs](https://elevenlabs.io) that fit the ones we have, either
with the same narrator or with a voice of your own. Everything here is how our own lines were made.

1. [Know who is speaking](#who-is-speaking)
2. [Write the lines](#writing-a-line), short enough [for their moment](#how-long-a-line-may-be)
3. [Say how they are spoken](#tags-how-it-is-spoken) with tags
4. [Record them](#recording-with-elevenlabs)
5. [Make them as loud as ours, and name them](#from-mp3-to-the-game)

## Who is speaking

A storyteller with good manners, who has already written how this story goes. In his version, the
pilot puts the helmet on. You are the pilot, and you keep ruining it.

- **He tells what you do as if it had already happened:** "The pilot put the helmet on, because
  there was no air." Sometimes he gives up on the story and speaks to you directly: "Put your helmet
  on, there's no air here."
- **He wants you to live.** He is fond of you, and worried. The sarcasm comes from that. He is never
  cruel, never swears and never makes fun of who you are, only of what you just did.
- **He is dry, not silly.** He says absurd things in a serious voice. He doesn't tell jokes.
- **He only raises his voice when you could die.** Without air or with a missile behind you, he is alarmed.
  Everything else is a chore that he has to mention: he sighs, and is weary and a little annoyed. See
  [how urgent it may sound](#how-urgent-it-may-sound).
- **He loses his patience in steps:** first polite, then irritated, then fed up. When you finally
  listen, he is relieved, and takes the credit.

## Writing a line

**Say the problem first, in plain words.** You hear it in the middle of a fight. If you have to think
about what he means, the line has failed, however clever it is.

**Write one flowing sentence.** Join the parts with "and", "so", "because" or "which". Many short
chunks in a row sound like a robot and get tiring fast. A single "Missile!" at the start is fine,
because there it is urgent.

| Not like this | Why | Like this |
|---|---|---|
| No air. No helmet. Bad idea. | Chopped up | With no air here, the pilot put the helmet on. |
| Something was missing, and it was not courage. | A riddle | The helmet was off, and there was no air. |
| Once upon a time there was a pilot, who one day noticed a missile. | The danger comes last | There's a missile coming, and it's coming for you! |
| Put your helmet on, you idiot! | Cruel | I keep telling you, the helmet goes ON! |
| Warning: hull integrity critical. | A machine, not a person | The ship is badly damaged, so please land it while it's still a ship. |

**Also:**

- Don't repeat what the game says itself. It already shouts that a missile is coming. The narrator adds what
  it leaves out: "Switch to SCM, or your decoys won't work against that missile!"
- Only say what the alert really knows. `[hull]` means that less than half is left, not who shot you.
- Don't claim that the pilot is silent, asleep or alone. Many talk to friends or to the viewers of a stream, and then the
  line is simply wrong: he cannot hear them.
- Don't say a number. A recording always says the same one.
- Say "the pilot", never "he" or "she": anybody can be the pilot.
- It must still be bearable the tenth time. Surprise wears off, a dry remark lasts longer.
- Write at least six lines for each kind of moment, and start each one differently. Every line plays
  once before any comes again.
- Don't take lines from The Stanley Parable or any other game. Write your own.

## How long a line may be

Time is what decides. Without air you have about 10 seconds to live, and two warnings must fit in.
These are our own lines. The names are those of the rules and sounds in each `alert.ini`:

| Alert | Sound | When | Words | Seconds |
|---|---|---|---|---|
| suffocation | `helmet_off` | The first warning | 7 to 11 | 2.5 to 3.7 |
| | `still_off` | Again, if the helmet stays off | 8 to 10 | 2.6 to 3.5 |
| | `fed_up` | You keep forgetting it | 7 to 11 | 3.3 to 4.6 |
| | `check_helmet` | No air, but the helmet could not be read | 8 to 10 | 3.0 to 3.6 |
| | `helmet_on` | You put it on at last | 15 to 29 | 5.6 to 8.9 |
| | `air_again` | You found air, with the helmet still off | 19 to 23 | 6.7 to 9.0 |
| | `oxygen_low` | Oxygen is low while the helmet is on | 18 to 30 | 6.9 to 9.8 |
| | `oxygen_ok` | Oxygen is back to normal | 11 to 15 | 3.6 to 6.6 |
| ship-damage | `missile` | A missile is coming in NAV mode, where decoys do not work | 7 to 13 | 2.8 to 4.8 |
| | `shields_down` | The shields have been down for 10 seconds | 11 to 17 | 3.4 to 5.0 |
| | `hull` | Less than half of the hull is left | 13 to 16 | 3.6 to 4.7 |
| | `missile_gone` | No missile is coming any more | 7 to 11 | 2.5 to 4.3 |
| | `shields_back` | The shields have recovered | 8 to 12 | 2.7 to 3.7 |
| | `hull_fixed` | The ship is repaired | 12 to 18 | 3.6 to 5.4 |
| falling | `falling` | Falling without thrust, but still high up | 11 to 15 | 4.3 to 5.6 |
| | `falling_low` | The same, close to the ground | 8 to 12 | 3.3 to 4.5 |
| | `thrust_back` | There is thrust again, and the fall is over | 10 to 13 | 3.5 to 4.8 |
| landing-gear | `gear_up` | About to land without it | 10 to 14 | 3.5 to 4.8 |
| | `gear_down` | It comes out at last | 8 to 11 | 3.0 to 4.6 |
| | `still_out` | Climbing away with it still out (switched off for now) | 13 to 18 | 3.9 to 6.1 |
| | `gear_in` | It goes in at last (switched off for now) | 12 | 4.0 to 4.3 |
| take-off | `left_fuel` | Took off with less than 35 percent fuel | 11 to 14 | 3.7 to 5.0 |
| | `left_unstocked` | Took off without replacing used decoys or noise | 12 to 15 | 4.4 to 5.9 |
| | `left_decoys` | Took off with fewer than 5 decoys | 11 to 14 | 3.9 to 5.8 |
| | `left_damaged` | Took off with less than 75 percent of the hull | 11 to 14 | 3.8 to 5.3 |
| | `doors_open` | Took off with open doors | 11 to 14 | 3.3 to 5.0 |
| | `doors_closed` | Closed them after that | 8 to 14 | 3.3 to 4.6 |
| | `restocked` | Turned around, and now nothing is missing | 11 to 16 | 3.8 to 5.8 |
| fuel | `very_low` | Less than 17 percent is left | 14 to 21 | 4.6 to 5.8 |
| | `quantum_low` | Less than 10 percent quantum fuel is left | 14 to 19 | 4.3 to 6.7 |
| | `refuelled` | The tank is at least half full again | 12 to 15 | 4.1 to 5.0 |
| food-and-water | `hungry` | Less than 20 percent food is left | 12 to 18 | 4.2 to 6.0 |
| | `thirsty` | Less than 20 percent water is left | 10 to 15 | 4.1 to 4.8 |
| intoxicated | `mild` | Flying while mildly intoxicated | 12 to 13 | 4.4 to 6.3 |
| | `intoxicated` | Flying while intoxicated | 12 to 14 | 4.7 to 5.9 |
| temperature | `cold` | The body temperature is below 35 degrees | 11 to 14 | 3.8 to 4.2 |
| | `hot` | It is above 38.5 degrees | 11 to 14 | 3.8 to 4.5 |
| | `normal_again` | It is normal again | 8 to 14 | 3.0 to 4.5 |
| law | `crime_stat` | Your CrimeStat went up | 7 to 17 | 3.4 to 5.6 |
| anyone-there | `still_there` | The ship has not moved for 30 seconds after a quantum jump | 14 to 20 | 4.4 to 6.3 |
| | `moving_again` | It moves after all | 12 to 13 | 3.6 to 5.1 |
| favorite-contracts | `favorite_first` | Took the contract that is taken most often | 10 to 20 | 3.2 to 6.4 |
| | `favorite_second` | The same for the second place | 13 to 18 | 5.1 to 6.0 |
| | `favorite_third` | And for the third | 9 to 16 | 3.9 to 6.1 |
| | `contract_failed` | A contract failed | 12 to 14 | 4.4 to 5.3 |
| quantum-travel | `arriving` | A long quantum jump is over in 15 seconds. No number: it may be fewer | 8 to 17 | 3.9 to 5.3 |
| out-of-the-blue | `gone` | You dropped dead in a safe place. He is surprised, and then makes something up | 21 to 29 | 7.6 to 11.1 |
| | `back` | You are on your feet again after that. He gets out of the story he told: `back_3` ends `gone_3` | 19 to 26 | 6.1 to 8.8 |
| last-words | `crashed` | The ship you fly hit something and broke. Surprised and ironic, and he does not say you are dead | 16 to 22 | 6.4 to 9.3 |
| | `another_crash` | The same, from the fourth time in a session. Weary, but amused | 12 to 20 | 5.3 to 7.6 |
| | `blown_up` | Your ship came apart with you inside. He does not guess why | 17 to 22 | 5.9 to 7.7 |
| | `suffocated` | You died without air. A little embarrassed for you | 18 to 22 | 6.2 to 8.5 |
| | `frozen`, `overheated` | You died of cold or heat, which is nobody's fault, so he is kind | 15 to 20 | 5.1 to 8.0 |
| comings-and-goings | `hello` | You enter the game, for the first time in an evening | 8 to 18 | 2.7 to 5.7 |
| | `menu` | Back in the menu. It may be a server error, so nobody is blamed | 10 to 16 | 3.2 to 5.2 |
| | `crash` | The game crashed, which is never the pilot's fault | 7 to 16 | 2.9 to 5.4 |
| | `after_crash` | Back in the game after that | 7 to 13 | 2.8 to 4.5 |

In short: about **3 seconds while somebody can still die**, and up to 9 once the danger is over. That
is when he has time for a story. In a fight, keep the relief short as well: the next missile may be on
its way.

Lines for `oxygen_low` and `oxygen_ok` must never mention the helmet. They play while it is on, and
somebody who acts on a half-heard word could take it off.

**The relief must be true, too.** The alert knows that the missile is gone, but not whether it hit. So
he says "you're still here", and not "it missed".

All our lines are in the `script.txt` files next to the recordings, for example
[alerts/suffocation/narrator/script.txt](../alerts/suffocation/narrator/script.txt). Read a few
aloud before you write your own.

## Tags: how it is spoken

The model Eleven v4 reads words in square brackets as directions and does not speak them. A tag
counts until the next one.

| Mood | Tags we used |
|---|---|
| Telling the story | `[warmly]` `[calmly]` `[dryly]` `[matter of fact]` `[cheerfully]` `[curious]` `[politely]` |
| Something is wrong | `[concerned]` `[worried]` `[nervous]` `[cautiously]` `[serious]` |
| Danger | `[urgently]` `[alarmed]` `[panicked]` `[shouting]` |
| Losing his patience | `[irritated]` `[annoyed]` `[impatiently]` `[exasperated]` `[angry]` `[tired]` `[resigned]` `[flatly]` `[pleading]` |
| Caught off guard | `[startled]` `[surprised]` `[confused]` |
| Afterwards | `[relieved]` `[pleased]` `[smugly]` `[delighted]` `[surprised]` `[sarcastic]` |
| Sounds and pauses | `[sighs]` `[exhales]` `[gasps]` `[clears throat]` `[short pause]` `[whispers]` |

- **A warning gets one tag, at the start.** There is no time for more.
- **A story can turn once or twice.** That turn is often what makes it funny:
  `[delighted] The helmet went on! [clears throat] I mean, [calmly] the pilot put the helmet on,
  exactly as planned, and the narrator was not worried at all.`
- Mix the moods within a kind. Eight lines that are all `[sarcastic]` sound like one line.
- Write one word in CAPITALS to stress it: `I said the pilot put the helmet ON.` Once per line at most.
- Describe the voice, not the body. `[grinning]` does nothing.
- If a line sounds wrong, change the tag first and the words second.

### How urgent it may sound

Somebody who always shouts is ignored when it matters, and gets on your nerves before that.

| What is at stake | How he sounds | Tags | Example |
|---|---|---|---|
| Your life: no air, a missile, no shields, a broken hull, the ground coming closer | Alarmed, with exclamation marks | `[urgently]` `[alarmed]` `[panicked]` `[shouting]` `[worried]` | `[panicked] Missile! Get out of nav mode, quickly!` |
| Nothing yet, but soon: falling from high up | Puzzled, then worried | `[curious]` `[politely]` `[nervous]` `[concerned]` | `[politely] Excuse me, are we falling? There doesn't seem to be any thrust.` |
| Your health, and it's nobody's fault: too cold or too hot | Calm, and without any mockery | `[calmly]` `[matter of fact]` `[concerned]` `[warmly]` | `[warmly] You're getting too cold, so please warm up before you carry on.` |
| Everything else: landing gear, take-off, fuel, food, water, the law, contracts | Weary and mildly annoyed, with full stops | `[tired]` `[sighs]` `[resigned]` `[annoyed]` `[flatly]` `[dryly]` | `[sighs] The landing gear, please, I really shouldn't have to ask.` |

The problem still comes first in all of them. Only the voice is different.

Once it is too late, he has time to be silly: `gone` starts with real surprise, `[startled]` or `[gasps]`, and then a
second tag for the lie, told as if nothing had ever been more certain. The more needless details it has, the better.

## Recording with ElevenLabs

| | |
|---|---|
| Model | **Eleven v4** (`eleven_v4`). Older models such as Multilingual v2 read the tags aloud |
| Voice | **Giles - Aristocratic British Narrator**, from the Voice Library (`Qnp3tqhQHIbPOCt45v0T`) |
| Voice settings | Leave them alone. Ours use the defaults, with stability at 0.5. The tags make the mood |

1. Open Text to Speech on the ElevenLabs website, and choose this model and voice.
2. Paste **one line at a time**, with its tags. Each recording must be its own file.
3. Listen to it. Every try comes out a little different, so if the words are right but the voice is
   not, generate it again.
4. Download it as MP3.

In December 2026, our lines cost half a credit per character, tags included: about 30 credits for a
warning and 70 for a story. Every new try costs the same again.

**Listen for:**

- a tag that is spoken as a word
- a word that is swallowed, or a breath or noise at the end
- the problem: can you tell what is wrong with the game's own sound on?
- the mood: next to one of our lines, does it sound like the same evening?

## A voice of your own

A new voice does not have to be British or a man. To fit the tone, it needs to:

- sound like somebody telling a story, not reading the news or selling something
- be believable both warm and annoyed. Many voices can only do one of them
- speak clearly when it is fast, because the urgent warnings are

In the Voice Library, try searching for words such as *narrator*, *storytelling*, *dry* or *classy*.
Then record these three lines with each candidate. Together they ask for everything the narrator does:

```
[politely] Put your helmet on, there's no air here.
[exasperated] I keep telling you, the helmet goes ON!
[relieved] Good, the helmet is on. [warmly] The pilot carried on with the adventure, and promised never, EVER to take it off again in a place with no air.
```

Take the voice whose second line makes you smile and whose first line you still understand with
engines running.

A different character is welcome too, such as a bored flight attendant or an overly proud ship
computer. Change who is speaking, and keep the rest: the problem first, one flowing sentence, short
while there is danger.

**Give it every kind of sound.** Where a voice has no fitting recording, the Windows voice speaks
instead, and not the narrator. For suffocation, you need at least `helmet_off`, `oxygen_low`,
`helmet_on` and `air_again`. Without the last two, it just stays quiet in those moments, and so it does
without any of the reliefs, such as `oxygen_ok` or `missile_gone`. `still_off`
and `fed_up` are what make it lose its patience; without them, it repeats `helmet_off`.

**Other languages:** Eleven v4 speaks many. Write the lines anew instead of translating them word for
word, since dry humour rarely survives that. The tags stay in English. Our German lines are an example.
They are in the repository and the German package, in `script.txt` in the `narrator-german` folder of each
alert, and are spoken by Giles, too. The first German lines, by "Rupert - Your Proper Gentleman"
(`89gcX1AeMGgcsN8ypHLu`), are in the folders `narrator-german-legacy` and the package German Legacy. They
sounded stiff next to the English ones, also because they were written like a book. Write as people talk:
"hab" instead of "habe", "rein" and "raus", and the short word before the proper one.

## From MP3 to the game

**1. Name the files** like the sounds in the table above, with a number: `helmet_off_1.mp3`,
`helmet_off_2.mp3`, `missile_1.mp3`. The name decides when a line plays.

**2. Convert them.** The program only plays `.wav` files, and your lines should be as loud as ours. This
script does both, and cuts off the silence at the ends. It needs [ffmpeg](https://ffmpeg.org), which
you can install with `winget install Gyan.FFmpeg`. Then open a new terminal in the folder of The Star
Parable:

```powershell
powershell -ExecutionPolicy Bypass -File tools\prepare-recordings.ps1 -From "C:\my recordings" -To my-alerts\suffocation\butler
```

It prints how long each line is. Compare that with the table.

Without ffmpeg, you can use [Audacity](https://www.audacityteam.org): cut off the silence, normalize
the loudness to **-18 LUFS**, and export as WAV, mono, 24000 Hz, 16 bit.

**3. Put them in the right folder.** The folder inside the alert is the name of the voice:

```
my-alerts
├── suffocation
│   ├── narrator             more lines for our narrator. They play in turn with his
│   │   └── helmet_off_20.wav
│   └── butler               a new voice. Choose it under Language
│       ├── helmet_off_1.wav
│       └── helmet_on_1.wav
└── ship-damage
    └── butler
        └── missile_1.wav
```

**4. Try them out.** New files are noticed within two seconds. Choose your voice under **Language** in the window, and
click **Test a line**. To hear only some of them, each once, open a terminal in the folder of the program:

```
.\StarParable.exe --test --language butler --filter helmet_off
```

## Letting an AI help with the writing

A chatbot can write a first draft. Paste this, and fill in the last paragraph:

```
Write voice lines for a tool that warns players of the space game Star Citizen. They are
spoken by a narrator: a well-mannered, dry British storyteller who has already written how
this story goes, and takes it personally when the player, "the pilot", does something else.

- Name the problem at once and in plain words. No riddles, no metaphors for the danger.
- One flowing sentence, joined with "and", "so" or "because". Not several short chunks.
- He either tells it in the past tense, as if the pilot had already done the right thing,
  or speaks to the player directly. Mix both.
- He is worried about the pilot, so he is never cruel and never swears.
- No numbers, no "he" or "she" for the pilot, no quotes from existing games.
- Start every line differently.
- Begin each line with one tag for how it is spoken, such as [warmly], [dryly], [worried],
  [urgently], [irritated] or [exasperated]. Use a different one for most lines.

Good examples:
[dryly] The pilot wanted to breathe, so the helmet went on.
[irritated] The helmet is still off, and there's still no air.
[exasperated] Look at the state of this ship! Get it repaired before it explodes!

Write 15 lines for this moment: <what happened, and what the player should do>.
Each must be <8 to 10> words long.
```

Then throw away half of them. Read the rest aloud, and keep those you would still like to hear next
week.

## What you may use and share

- **Plans:** in December 2026, ElevenLabs' free plan is for non-commercial use only, and if you publish
  what you made with it, the title must say "elevenlabs.io". Every paid plan comes with a commercial
  licence. Their [terms](https://elevenlabs.io/terms-of-use) and
  [help page](https://elevenlabs.io/docs/help-center/legal/can-i-publish-the-content-i-generate-on-the-platform)
  say what counts today.
- **Real people:** never clone the voice of somebody who did not agree to it. That includes the actors
  of Star Citizen and The Stanley Parable. Our narrator is inspired by a way of telling a story, and
  is not a copy of anybody's voice.
- **Sharing your lines with everybody:** please do! Put them in the folder of the alert with a
  `script.txt` like ours, which names the model and the voice and has every line in it:

  ```
  # Sent to ElevenLabs (model eleven_v4, voice "Giles - Aristocratic British Narrator").

  low_1 | [politely] The fuel is getting low, so the pilot began to look for a place to refuel.
  ```

  CONTRIBUTING.md in the repository explains the rest. These moments are not urgent, so they have no
  recording and use the Windows voice: `complete` and `paid` of contracts. Where the Windows voice says
  a number or a name, a recording has to do without it.
