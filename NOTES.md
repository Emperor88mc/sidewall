# Sidewall source

A bookshelf for every game on your PC, for Windows 10 and 11. Written in Rust with egui.
What it does and how to use it is in `public/Read me.txt`.

## Building on Windows

You need Rust (stable, target `x86_64-pc-windows-gnu`) and w64devkit 2.12.1, unpacked in
`%USERPROFILE%\Tools\w64devkit-2.12.1`. Then:

    powershell -ExecutionPolicy Bypass -File build-windows.ps1

It builds `target/x86_64-pc-windows-gnu/release/Sidewall.exe` and runs every test. Checked on
28 December 2026 with Rust 1.101.0. The script explains the workarounds it needs.

It can also be built on Linux with MinGW-w64 13 (3.2.0 and 3.3.0 were):

    cargo build --release --locked --target x86_64-pc-windows-gnu --bin Sidewall

The MSVC target has not been tried.

## Layout

- `src/main.rs` start-up; `src/engine.rs` the working thread; `src/ui/` everything drawn
- `src/scan.rs` finds games; `src/owned.rs` owned but not installed; `src/shop.rs` the store
- `src/tuner.rs`, `src/settings.rs` tuning and undo; `src/store.rs` saved settings
- `src/sys/windows.rs` the real PC; `src/sys/fake.rs` a pretend PC used by tests
- `assets/` fonts, icons and the template for my-style.txt

## Tests

`ui`, `engine`, `launchers`, `old_undo`, `bare` and `monkey` play out on a made-up PC built by
`tests/pretend/mod.rs`, with its own games, settings files and store. On Windows they need
`--features pretend`, which swaps `src/sys/windows.rs` for `src/sys/fake.rs`; never ship an exe
built with it. The others (`picks`, `store_screen`, `stopping` and the unit tests) run without it.
`build-windows.ps1` does all of this.

`bare` is somebody's first day: no launchers, no internet, nowhere to save. `monkey` presses
everything at random and damages files at random; set `MONKEY_SECS` for a longer run and
`MONKEY_SEED` for a different one.

`examples/sweep.rs` measures frame times (Linux only); `examples/list.rs` prints owned games;
`examples/shot.rs` draws a page to a PNG without opening a window (works on Windows). The README's
pictures come from it, with the invented games in `examples/made_up`.
