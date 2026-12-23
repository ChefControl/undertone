# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.2.1]

- Coughing, sniffing and clearing your throat no longer lower the music. Undertone
  now waits until it hears words in your microphone, so the music drops slightly
  later when you start talking.

## [0.2.0]

- Listens to other apps too, several at once. Pick them under "Apps to listen to"
  in the menu. Claude is still the only one to start with.
- A new menu with switches, a volume slider and app icons. It stays open while you
  change things, also from the keyboard.
- A menu bar icon of its own: a note with a speech bubble for a flag.
- Can lower the music while macOS 27 reads selected text aloud.
- Stops listening altogether while it's off.
- No longer crashes when you click the menu while macOS is asking for permission.
- Recognizes sound that an app plays through a web view or a command it runs.
- `undertone run --bundle` takes a whole bundle ID, or whole parts of one from the
  start, and no longer matches partway through a word.

## [0.1.0]

First release.

- Lowers Spotify and Apple Music while Claude speaks, and while you talk back.
- Reacts to voices only, not to chimes and alerts.
- Puts your volume back exactly, even after a crash. If you change the volume
  while the music is lowered, your change stays.
- Menu bar settings for how far the music drops, talking, and opening at login.
- `undertone install` builds the app from the command line tool.
