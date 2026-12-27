# Contributing

## An alert

1. Make it in `my-alerts` until you like it: [docs/making-alerts.md](docs/making-alerts.md).
2. Copy its folder to `alerts`. Give it a `title` and an `about`, and `enabled = no` unless it is urgent.
3. Run `build.ps1`. Its tests also check every alert.
4. Open a pull request and say whether you tried it in the game, and in which version.

It must not rely on lines in `Game.log` about other players. For sounds, the rules below count too.

## A voice, or more lines for the narrator

1. Write and record them as in [docs/narrator-voice.md](docs/narrator-voice.md).
2. Put the `.wav` files in the folder of the alert and the voice, such as `alerts/fuel/narrator`. Number them
   on from ours.
3. Add every line to the `script.txt` there, with its tags. For a new voice, make that file and say at the top
   which model and voice you used.
4. Run `build.ps1`, listen to your lines with `StarParable.exe --test --filter NAME`, and open a pull request.

Only add sounds that you may give away, and say where they come from. For ElevenLabs, that means a paid plan:
what the free plan makes must not be used commercially and needs a credit in the title. Sounds or voices from
the game, from The Stanley Parable or of real people who did not agree cannot be accepted.

## A bug

Open an issue with the version of the game, what you expected and what happened. The lines of its log (**Troubleshooting**, **Open log**)
around that time help most, though they tell where you were. Text from its window
helps. Read it before you post it, and don't post your `Game.log`: it contains your name and those of other
players. Never post your telemetry passphrase.

## Code

- No dependencies, so that anyone can read all of it.
- Each rule of the supplied alerts needs a scenario in [src/smoke.rs](src/smoke.rs), which lists all that is said when it
  happens. `cargo test smoke` runs them with every alert switched on, and names the rules that have none.
  [src/smoke/mixed.rs](src/smoke/mixed.rs) mixes them with injuries, gaps in telemetry and random evenings.
- A report from a player, made with **Record a problem**, can be played back: see [tests/reports](tests/reports/README.md).
- Players can change the limits and times of every rule, and updates must keep that. If you change a rule so that their values
  would be wrong for it, raise its `behavior`, and only then: see
  [What players change](docs/making-alerts.md#what-players-change). Renaming a rule loses them, too.
- Players know a folder with an `alert.ini` as a group of alerts, and each rule in it as an alert, with a switch of its own.
- Every rule needs `title` and `about`, and every limit a `note`, because players see them in the editor.
- It must work with Rust 1.64. Run `cargo fmt` before you commit.
- The program only reads and speaks. Anything that presses a key, calls `TriggerGameAction` or sends data off
  the PC cannot be accepted: CIG's developer terms do not allow it, and it is not what this is for. The only
  connections to the internet, in `src/update.rs`, ask GitHub for the number of the latest release, and download it
  if the player wants that.
- If you add a fact in `src/telemetry.rs`, update the table in `docs/facts.md` with the output of
  `StarParable.exe --facts`. A test compares them.
- Something new for a rule goes into `set` in `src/alerts.rs` and the table in `docs/making-alerts.md`. A
  new key goes into `HELP` in `src/main.rs`, `keys` in `src/screen.rs`, `README.md` and `player-readme.txt`, and
  gets a button in `src/window.rs`.

## A release

For maintainers:

1. Set the new `version` in `Cargo.toml` and run `cargo check`, which brings `Cargo.lock` up to date.
   `build.ps1` refuses to build without that.
2. Add a section for the version at the top of `CHANGELOG.md`, written for players. If the second number went up, also say
   in `WHATS_NEW` in `src/window.rs` what is new: players see that once, on top of the window. A test asks for it.
3. Run `build.ps1` and try `dist\StarParable` in the game.
4. Commit, then push a tag with the same version, such as `v3.1.0`. The Release workflow builds
   `StarParable.zip` and makes a draft release with it. It also brings the release
   `packages` up to date at once, with `publish-packages.ps1`: a package whose files changed goes up with the new
   version as the oldest program that it works with.
5. Read the draft on GitHub and publish it as the latest release, or push a tag such as `publish-v3.1.0`, which the
   Publish workflow takes as the word to do that. From then on, everybody who starts an older
   version, from 3.1.0 on, is told about it, and from 4.0.1 on can install it with a click.

Versions that players already have install the new one, so some things must never change: the name of the `.zip`,
the folder `StarParable` in it with `StarParable.exe`, `README.txt` and `alerts`, the version in the first line
of that `README.txt` (`build.ps1` puts it there), the folders `narrator-german`, and that a new version deletes
`update-in-progress.tmp` once it runs. The old one waits for that, and takes everything back if it does not happen. The
release `packages` must stay a pre-release, its list `packages.txt`, and the folder of each package in its `.zip` with
the name of the package. Versions up to 4.3.0 with German look for a `StarParable-German.zip`, which releases no longer
have since 4.5.1.
