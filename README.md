# Undertone

A macOS menu bar app that lowers your music while Claude speaks, and while you
talk back. Then it puts the volume back exactly where it was.

![The music drops while Claude speaks, then comes back](docs/demo.gif)

It works with voice calls and dictation in the Claude desktop app, and with
Spotify and Apple Music. Only voices lower the music. Chimes and alerts don't.
You can have it listen to [other apps](#apps-to-listen-to) too.

## Install

You need macOS 14.4 or later.

**Homebrew**

```sh
brew tap ChefControl/undertone https://github.com/ChefControl/undertone
brew install ChefControl/undertone/undertone
undertone install
```

**Cargo**

```sh
cargo install undertone
undertone install
```

`undertone install` puts `Undertone.app` in `~/Applications`. Run it again after
each upgrade.

**Download**

Get `Undertone.zip` from the
[latest release](https://github.com/ChefControl/undertone/releases/latest). The
app isn't notarized by Apple, so macOS blocks it the first time. Allow it in
System Settings → Privacy & Security → Open Anyway. With Homebrew or Cargo, the
app is put together on your Mac, which avoids this.

### Permissions

macOS asks for three things:

| Permission | Why |
| --- | --- |
| System audio recording | To hear when Claude speaks. Undertone listens only to the apps you choose. |
| Microphone | To hear when you talk. It's open only while one of those apps has it open. |
| Control of Spotify or Music | To change the volume. |

macOS may ask again after an upgrade, because the app isn't signed with an Apple
developer certificate.

## Use

Click the note with a speech bubble in the menu bar to choose how far the music
drops, turn off lowering while you talk, or open Undertone at login. **Try for 3
seconds** lowers the music so you can hear the difference. The bubble fills in
while the music is lowered.

If you change the volume while the music is lowered, Undertone leaves it alone.

### Apps to listen to

Undertone starts with Claude only. Under **Apps to listen to** you can tick as
many apps as you like, and the menu stays open while you do. It offers ChatGPT and
GitHub Copilot if you have them, and on macOS 27 the Mac's own Speak selection
(Option-Esc). **Other app…** adds any other, such as Visual Studio Code.

Undertone recognizes a voice by its sound, so an app needs no plugin. It has heard
Claude, ChatGPT and Speak selection for real. If an app doesn't work, please
[open an issue](https://github.com/ChefControl/undertone/issues).

- **Any voice in a chosen app counts.** If you choose a browser, a video with
  talking lowers the music too.
- **For an agent in a terminal**, choose the terminal app. That covers sound from
  the commands it runs.

## Privacy

Undertone never records, stores or sends audio. Sound stays in memory for about a
second while a small [voice detector](https://github.com/pykeio/earshot) on your
Mac decides whether it's a voice. For your microphone, the sound classifier that
comes with macOS then tells words from coughs, also on your Mac. While Undertone
is off, it doesn't listen at all. It makes no network connections.

It keeps a log of when voices start and stop, how loud they were, and which
microphone was used, but never what was said. It's in
`~/Library/Logs/Undertone`.

## Limits

- **Speakers:** there's no echo cancellation. If music plays through speakers,
  singing can reach the microphone and keep the music low. Use headphones, or turn
  off "Lower music while I talk".
- **Any voice counts:** someone else talking near your microphone lowers the music
  too.
- **Very short replies** may end before Undertone is sure it's hearing a voice. A
  quiet "no" from you can go unnoticed too.
- **When you talk**, the music drops a little under half a second after you start.
  That's how long it takes to tell words from a cough.
- **Other players**, including ones in a browser, aren't supported yet.

## How it works

Claude doesn't announce when it starts speaking, so Undertone listens. It uses a
[Core Audio process tap](https://developer.apple.com/documentation/coreaudio/capturing-system-audio-with-core-audio-taps)
on each app you chose, so your music and your own voice aren't part of what it
hears. For your side, it opens whichever microphone the app is using, and ignores
coughs, sniffs and throat clearing.

macOS has its own voice detection for microphones. Undertone doesn't use it,
because turning it on makes Bluetooth headphones go silent for about 1.5 seconds.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you prefer.

Undertone is an independent project. It isn't affiliated with Anthropic,
OpenAI, GitHub, Microsoft, Spotify or Apple.
