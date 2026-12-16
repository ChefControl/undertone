# Brief: Undertone's demo animation and app icon

You own the visual direction. Work only inside this folder.

## The product
Undertone is a small macOS menu bar app, written in Rust. It lowers your music
(Spotify or Apple Music) while Claude, an AI coding assistant, speaks to you out
loud, and while you talk back. Then it brings the music back to exactly where it
was. Chimes and alerts don't trigger it, only voices.

The feeling to get across: the music politely leans back so you can talk, and
you never touch a volume slider.

## Deliverable 1: `demo.html`
A short looping animation that explains the product to someone seeing the
project's README for the first time, with no sound and little text.

- One self-contained file. No network, no external fonts, libraries or images.
- Stage of exactly 1200 x 675 CSS pixels, filling the viewport at that size.
- Deterministic: define `window.DURATION` (seconds, 10 to 12) and
  `window.renderAt(t)`, which draws the exact state for time `t` and depends on
  nothing else. When opened normally the page plays itself in a loop in real
  time. With `?capture` in the URL it doesn't autoplay. The last frame must lead
  into the first without a jump.
- It will be turned into a GIF about 1200 px wide. Avoid large gradients, grain,
  blur and full-frame motion, which make GIFs huge and banded. Text must be
  readable at half size.

The story, in order:
1. Music plays at its normal volume (show 66).
2. A chime plays in Claude's app. The music doesn't react.
3. Claude speaks. The music fades down fast, in 0.15 s, to 60% of its level (40).
4. Claude stops. After a 0.9 s wait the music fades back up over 0.9 s, to 66.
5. You talk. The music drops to 40 again, then comes back to 66.

Somewhere it must be clear that this lives in the macOS menu bar, and at some
point the open menu should be seen. Its exact contents, top to bottom:

    Listening            (grey status line; also "Claude is speaking", "You're talking")
    ---
    ✓ Lower music while Claude speaks
    ✓ Lower music while I talk
    Lower music to:      (grey label)
        Silent
        20%
        40%
      ✓ 60%
        80%
    ---
    Open at login
    Try it for 3 seconds
    Open log
    ---
    Quit Undertone    ⌘Q

The menu bar icon is a music note at rest and a small speaker while the music is
lowered.

## Deliverable 2: `icon.svg`
A 1024 x 1024 macOS app icon: the standard rounded square, about 824 px across
and centred, with transparent margins. One clear idea, readable at 32 px. No
text.

## Rules
- Don't use or imitate the logos of Claude, Anthropic, Spotify or Apple. Write
  the names as plain text where needed.
- Don't invent features, numbers, quotes or artist and song names that exist.
- Copy is plain and short. No slogans.
- Avoid the generic look of AI-made pages: purple gradients, glows, glass cards,
  emoji, uppercase tracked labels.

Check your work by rendering frames and looking at them, if you can. Finish with
a few lines in `NOTES.md` on the idea behind the direction.
