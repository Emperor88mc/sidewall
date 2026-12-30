<p align="center"><img src="assets/icon.png" width="96" alt=""></p>
<h1 align="center">Sidewall</h1>
<p align="center"><b>Every game on your PC, on one bookshelf.</b><br>Steam, Epic, Xbox, Riot, Ubisoft, Rockstar, GOG, EA, Battle.net and Minecraft, side by side.</p>

<p align="center">
  <a href="https://github.com/Emperor88mc/sidewall/releases/download/v3.7.3/Sidewall-Open-Alpha-1.zip"><b>⬇ Download for Windows</b></a>
  &nbsp;·&nbsp; free, under 3 MB, nothing to install &nbsp;·&nbsp;
  <a href="#questions">Questions</a>
  &nbsp;·&nbsp; <a href="#build-it-yourself">Build it</a>
</p>

![Sliding the mouse along the shelf opens each game as you pass it](docs/sidewall.webp)

Slide the mouse along the shelf and every game opens as you pass it, with a small wooden knock.
Click Play. That's the whole idea.

> **This is an open alpha.** It has been tested on very few PCs so far, and GOG, EA and Battle.net
> support hasn't met many real libraries yet. If something's wrong,
> [tell me](https://github.com/Emperor88mc/sidewall/issues/new/choose).

## What it does

**One shelf for everything.** Own a game in two stores? It shows once, and Play uses the best launcher.
All your Minecraft versions sit behind one Minecraft.

**Stop, not just Play.** Sidewall sees what's running, even if it was closed when the game started.
Stop asks a game nicely first, and there's a force button for the ones that freeze.

![Stopping a game that's running](docs/stop.png)

**Tune.** Suggests better settings for games it knows, such as Counter-Strike 2, Apex Legends, Fortnite and
Minecraft. Tick the ones you want. One button puts everything back.

![Four suggested changes for a game](docs/tune.png)

**What should I play?** Spins along your shelf and lands on something you haven't touched in a while.

**A store page that's nice to look at.** Free games and sales from Steam and Epic with big pictures.
Buying and installing always finish in Steam or Epic itself.

![The store page](docs/store.png)

**Full screen for the couch.** Mouse, keyboard or controller.

![Full screen](docs/full-screen.png)

<sub>The games in these pictures are invented.</sub>

## Fast and light

It's one small exe written in Rust. There's no browser hidden inside, and it sits still while you play.
**No account, no ads, no tracking.**

## Get started

1. [Download the zip](https://github.com/Emperor88mc/sidewall/releases/download/v3.7.3/Sidewall-Open-Alpha-1.zip) and unzip it anywhere.
2. Run `Sidewall.exe`. Windows 10 or 11, 64-bit.
3. Your games are already there. Press F11 for full screen, or just start typing to find one.

Every key and button is in the [Read me](public/Read%20me.txt) that comes with it.

## Questions

**Why does Windows warn me about it?**
Sidewall isn't signed, because signing certificates cost money. Choose *More info*, then *Run anyway*. If you'd
rather not trust that, the source is all here and you can build it yourself. The
[release page](https://github.com/Emperor88mc/sidewall/releases) has the SHA-256 of the zip so you can check yours.

**Does it replace Steam and the others?**
No. It opens your games through them, so you still need them installed.

**What does it read, and what does it send?**
It reads your launchers' own files to list your games, never passwords. It goes online only for pictures and for
the store page, straight to Steam and Epic. Nothing is sent to me.

**Can Tune get me banned?**
Tune only changes the same settings files a game's own video menu writes, only when you press Apply, and only while
the game is closed. It never touches a running game. Every change can be undone.

**Mac or Linux?**
Windows only for now.

## Build it yourself

You need a recent Rust toolchain, the `x86_64-pc-windows-gnu` target, and MinGW-w64:

    rustup target add x86_64-pc-windows-gnu
    cargo build --release --locked --target x86_64-pc-windows-gnu --bin Sidewall

That writes `target/x86_64-pc-windows-gnu/release/Sidewall.exe`. On Windows, `build-windows.ps1`
builds the exe and runs every test. [NOTES.md](NOTES.md) has the layout of the code, the tests and
the details of building on Windows.

## Help out

Bug reports from PCs that aren't mine are the most useful thing right now.
[CONTRIBUTING.md](CONTRIBUTING.md) says how, and the
[good first issues](https://github.com/Emperor88mc/sidewall/labels/good%20first%20issue) are small jobs to start with.
Please follow the [Code of Conduct](CODE_OF_CONDUCT.md).

If you like Sidewall, a star helps other people find it.

## How it was made

Sidewall is one gamer's idea, built with a lot of help from AI (Claude). Every change runs through a test suite that
includes pressing everything at random. Reviews from people who know Rust are very welcome.

## Licence

[MIT](LICENSE). Fonts and libraries have their own licences: see [assets/LICENSES.txt](assets/LICENSES.txt) and
[public/Licenses.txt](public/Licenses.txt).

Sidewall is an independent project. It isn't made, endorsed or sponsored by Valve, Epic Games, Microsoft, Riot Games,
Ubisoft, Rockstar Games or any other game company. Names, logos and pictures belong to their owners.
