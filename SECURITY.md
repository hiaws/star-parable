# Security and privacy

Please don't open a public issue for a security problem, or for anything with personal data in it. Use
**Report a vulnerability** on the Security tab of this repository instead. Only the maintainers can read it.

Worth reporting, for example:

- A way for another program or PC to get the telemetry passphrase through The Star Parable
- A `Game.log`, `alert.ini` or `.wav` file that makes it crash, or do anything but speak
- Any data that leaves the PC, apart from the question to GitHub whether there is a new release, and its download
- A way to make it install something that does not come from this repository, without the player dropping it there

Already known: any program that runs under your Windows account can read the passphrase in the game's own settings,
where it is not encrypted, and decrypt the one that The Star Parable saves if you type it in. Windows offers no
protection against that. If you think somebody has it, make a new one in the game's options.

Updates come from this repository over HTTPS, and Windows checks that it is GitHub who answers. The program is not
signed, so nothing else proves where an update comes from. A `.zip` that you drop on the window is only checked for being
complete and looking like The Star Parable: drop only one that you trust, as with any program you start.

Only the latest release gets fixes.
