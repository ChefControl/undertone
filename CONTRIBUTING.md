# Contributing

## Build and run

```sh
cargo test
cargo run -- install --dir dist
open dist/Undertone.app
```

Run it as an app rather than with `undertone run`. In a terminal, macOS ties the
audio permissions to the terminal. Each build has a new signature, so macOS may
ask for permissions again.

You can test without a voice call by listening to another process:

```sh
afplay some-speech.wav & open dist/Undertone.app --args --pid $!
```

Quit any running copy first. The log in `~/Library/Logs/Undertone` shows what was
heard, including sounds that were ignored and how voice-like they were.

## The code

| File | What it does |
| --- | --- |
| `apps.rs` | The apps the menu offers, and which app a process belongs to |
| `audio.rs` | Listens to apps and opens their microphone, through Core Audio |
| `voice.rs` | Scores how much a sound is like a voice |
| `duck.rs` | Decides when someone is talking and how loud the music should be |
| `player.rs` | Controls Spotify and Apple Music |
| `engine.rs` | Ties those together |
| `app.rs` | Runs the app and fills its menu |
| `menu.rs` | The menu's rows, which take a click without closing it |
| `icon.rs` | The menu bar icon |
| `bundle.rs` | Builds `Undertone.app` from the binary |

To add a music player that has a `sound volume` and `player state` in AppleScript,
add it to `PLAYERS` in `player.rs`. To offer another app to listen to, add its
bundle ID to `VOICE_APPS` in `apps.rs`.

Before opening a pull request, run:

```sh
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

## The demo and app icon

`docs/demo.gif` is made from `design/demo.html`, and `assets/Undertone.icns` from
`design/icon.svg`. Run `design/render.sh` to make both again. It needs Chrome, Node
and ffmpeg.

## Release

`main` only takes changes through a pull request, so a release starts with one.

1. On a new branch, set the new version in `Cargo.toml` and run `cargo check` to
   update `Cargo.lock`.
2. Move the notes in `CHANGELOG.md` from "Unreleased" to the new version.
3. Open a pull request and merge it once the checks pass.
4. Tag the merged commit on `main`. Pushing the tag starts the release:

   ```sh
   git switch main && git pull
   git tag -a v1.2.3 -m "Undertone 1.2.3"
   git push origin v1.2.3
   ```

5. Once it's released, open a second pull request for Homebrew. In
   `Formula/undertone.rb`, put the new version in `url` and the new checksum in
   `sha256`. This shows the checksum:

   ```sh
   gh release download v1.2.3 -p '*.sha256' -O -
   ```

   The pull request tries a real install. Homebrew users get the new version once
   it's merged.

The release workflow tests, builds an app for Apple silicon and Intel, and
publishes it on GitHub. If the repository variable `PUBLISH_CRATE` is `true`, it
also publishes to crates.io through
[trusted publishing](https://crates.io/docs/trusted-publishing). That has to be set
up on crates.io, and the first version has to be published by hand.
