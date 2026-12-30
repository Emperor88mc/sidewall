# Helping with Sidewall

Please follow the [Code of Conduct](CODE_OF_CONDUCT.md). Be kind, and keep other people's private
details out of issues and pull requests.

## You don't have to write code

The best help right now is trying Sidewall on your own PC and saying what's wrong: a game that's missing, one that's
listed but isn't yours, a picture that doesn't fit. In Sidewall, **Settings, Report a problem** copies a short report
without your Windows user name. Read it over, then paste it into a
[new issue](https://github.com/Emperor88mc/sidewall/issues/new/choose). Don't paste passwords,
account names, or anything else you'd rather keep to yourself.

Security problems go through [SECURITY.md](SECURITY.md), not a public issue.

## Code

1. For anything bigger than a small fix, open an issue first, so nobody does the same work twice.
2. [NOTES.md](NOTES.md) shows where things are and how to build and test.
3. Tests play out on a made-up PC, so they never read or change your real games:

       cargo test --target x86_64-pc-windows-gnu --features pretend --test ui --test engine --test launchers --test old_undo --test bare --test monkey
       cargo test --target x86_64-pc-windows-gnu --lib --test picks --test store_screen --test stopping

4. Add a test for what you fixed. GitHub runs all of them on every pull request.

## What fits

- **Fast and light.** No browser engine, no background service, and nothing that costs a running game frames.
- **Plain words.** If a label needs explaining, it needs different words.
- **Its own look.** Not a copy of another launcher.
- **Private.** No accounts and no tracking. Sidewall only talks to the game stores.
- **Careful.** Never delete or change a player's files without asking, and always offer an undo.
- **No borrowed pictures.** Screenshots use the invented games in `examples/made_up`.

To see a page without opening a window:

    cargo run --target x86_64-pc-windows-gnu --example shot -- store 1280 720 store.png
