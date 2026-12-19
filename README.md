# Helmet Alert

A rude voice that warns you when you are in bad air without your helmet, or when your oxygen is
running low in Star Citizen. It only warns: it never presses anything.

Unofficial, free fan project. Not endorsed or supported by Roberts Space Industries or Cloud Imperium
Games.

How to set it up and use it: [player-readme.txt](player-readme.txt).

## Build it yourself

You don't have to trust an .exe from a stranger. You need Windows 10 or 11 (64-bit) and
[Rust](https://rustup.rs) 1.64 or newer; its installer also offers the Microsoft build tools it needs.
Then, in this folder:

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

This runs the tests and makes `dist\HelmetAlert.zip`. There are no dependencies beyond Rust's standard
library, so the build downloads nothing and this repository is all the code there is.

The script prints the SHA-256 of `HelmetAlert.exe`. The build time is not stored in the file, so the same
source gives the same hash with the same versions of Rust, the Microsoft build tools and the Windows SDK.
With other versions the hash differs, and that alone means nothing. The original is built with Rust
1.64.0, MSVC 14.16.27023 and Windows SDK 10.0.17763.0.

## What to check

| File | What it does |
|---|---|
| [src/main.rs](src/main.rs) | Finds the game, follows it, handles keys and options |
| [src/http2.rs](src/http2.rs) | The only network code. It connects only to `127.0.0.1` and can make only one call, which reads telemetry |
| [src/win.rs](src/win.rs) | Every direct call to Windows, and the only `unsafe` code |
| [src/settings.rs](src/settings.rs) | The only code that writes files: the passphrase, encrypted with Windows DPAPI, and the volume |
| [src/gamelog.rs](src/gamelog.rs) | Reads from `Game.log` whether the helmet is on |
| [src/telemetry.rs](src/telemetry.rs) | Picks five values out of the game's telemetry |
| [src/alarm.rs](src/alarm.rs) | What to warn about, and when |
| [src/voice.rs](src/voice.rs) | Which line to play, and the volume |
| [src/hpack.rs](src/hpack.rs) | Decodes HTTP/2 headers |

- The program does not send the passphrase anywhere but to the game. While it looks for the game's port, it
  asks without the passphrase, and only ports that `StarCitizen.exe` itself has open. With `--port` you
  choose the port, and it trusts you.
- The game's telemetry connection is not encrypted. Leave *Local Services Access* on *Local Only*.
- Any program that runs under your Windows account can decrypt the saved passphrase.

## Limits

- The field numbers match Star Citizen SDK 5.0.4. A game patch can change them.
- CIG does not document `Game.log`. A patch can break how the helmet is read, and CIG's developer terms do
  not clearly allow reading the file.

## Licences

The telemetry field numbers come from the API definitions in CIG's Star Citizen SDK, which is under the
[Star Citizen Developer Terms and Licence](licenses/Star%20Citizen%20SDK%20-%20LICENSE.txt): free,
non-commercial use for Star Citizen only. Finished builds contain Rust's standard library
([MIT](licenses/Rust%20-%20LICENSE-MIT.txt) or Apache 2.0). The voice was generated with ElevenLabs, voice
"AGEIS-7".

The author has not chosen a licence for the rest of the code yet.
