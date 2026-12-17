# Undertone's menu and menu bar icon

Undertone is a macOS menu bar app. It lowers your music (Spotify, Apple Music)
while an AI app such as Claude, ChatGPT or GitHub Copilot speaks to you out loud,
and while you talk back. Then it puts the volume back. You designed its demo and
app icon: see `../NOTES.md`, `../icon.svg` and `../demo.html`.

I want your advice as a Mac interface designer, and your drawings for the icon.
I'll write the Rust code (AppKit through objc2), so don't write app code.

## What's wrong now

It's a plain text `NSMenu`, 280 pt wide or so:

    Listening                              (grey)
    ---
    ✓ Lower music while apps speak
    ✓ Lower music while I talk
      Apps to listen to                  ▸  ✓ Claude / ✓ ChatGPT / GitHub Copilot /
      Lower music to:                        Visual Studio Code / --- / Other app…
         Silent
         20%
         40%
       ✓ 60%
         80%
    ---
    ✓ Open at login
      Try it for 3 seconds
      Open log
    ---
      Quit Undertone                     ⌘Q

Ticking an app closes the menu, so choosing several takes several visits, and it
looks dated. It also needs its own menu bar icon. Today it's the SF Symbol
`music.note`, `speaker.wave.1.fill` while the music is lowered and `speaker.slash`
when off.

## What I know

- Apple's guidelines say: "Display a menu — not a popover — when people click your
  menu bar extra", unless it's too complex for a menu. Apple's own Sound, Wi-Fi and
  Battery menus are menus with custom rows: a bold title with a switch, a slider,
  and rows with round icons that fill with the accent color when on. Clicking those
  rows doesn't close the menu.
- So my plan is an `NSMenu` whose items hold custom views. It keeps the system's own
  background, corners and dismissal. Tell me if you disagree.
- Available: NSSwitch, NSSlider, NSImageView, SF Symbols, real app icons, accent
  color, system text styles, NSMenuItem section headers, submenus.
- It must work in light and dark, with VoiceOver and with the keyboard.
- It has to run on macOS 14.4 up to 27.

## Every function that has to survive

On or off; lowering while I talk on or off; how far the music drops (0, 20, 40, 60
or 80% of its volume today, and it may become continuous); which apps to listen to,
several at once, with "Other app…" to add any; open at login; try it for 3
seconds; open log; quit; and a live status line: Off / Claude is speaking / You're
talking / Waiting for Claude to open / Listening / No apps chosen / microphone not
allowed / no sound from Claude yet. You may reorder, rename, regroup or demote.

## Please make, in this folder

1. `ADVICE.md`, at most one page: what goes where and why, exact widths, heights,
   insets, font sizes, weights and colors by system name, the exact wording of every
   label, what each row does when clicked, and what you'd leave out. Be decisive.
2. `menu.html`: a still mockup of the open menu, in dark and light side by side,
   with three states: listening, Claude speaking, and off.
3. The menu bar icon as template glyphs (solid black on transparent, no text, no
   gradients, 18 x 18 viewBox with the drawing within about 16 x 16):
   `listening.svg`, `lowered.svg` and `off.svg`. It must be readable at 18 px next to
   Apple's icons, with strokes no thinner than 1.25 pt, and the three must be clearly
   one family. It should say "music steps back for a voice" and not look like a
   generic speaker or a plain music note. Use only `<path>`, `<circle>`, `<rect>` and
   `<line>`, with no masks or clip paths.
4. `icons.html`: the three glyphs at 18 px and enlarged, on a dark and a light menu
   bar, plus up to two rejected alternatives with one line each on why not.

Don't copy the logos of Anthropic, OpenAI, GitHub, Spotify or Apple.
