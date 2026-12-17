# Undertone in one menu

Keep `NSMenu` and its system material, corners, scrolling and dismissal. Replace the submenu with visible app rows so people can select Copilot and Code in one visit. **Custom controls handle clicks directly.** Save and redraw in place, preserving tracking, order and focus. Rebuild only on reopening. Use native items for commands that dismiss. Omit the percentage list and separate settings window.

**Measurements in points.** 296 × 458 with four apps. Insets 14 horizontally, 6 vertically. Center content vertically. Use a 1-point rule in a 9-point gap after the master, microphone, picker and log. System regular 13/16 in `labelColor`. Use `secondaryLabelColor` for captions and shortcut, `separatorColor` for rules, `disabledControlTextColor` when unavailable and `controlAccentColor` for active controls. Whole switch rows toggle, with a trailing 32 × 20 switch.

| Height | Row and action |
|---|---|
| 46 | **Undertone** (14/18 semibold), 1 gap, live status (12/16 regular). Switching off stops detection and restores music. Settings stay editable. |
| 22 + 26 | **Lower music to** with trailing **60%** (13 medium, tabular). Click or drag the centered 256-wide slider. Snap to 0, 20, 40, 60 or 80% of pre-speech volume. Zero means silence. Update live. Drop ticks and snapping for continuous control. |
| 26 | **Try for 3 seconds** with 16-point `play.circle.fill`, 6 gap. Preview then restore unless speech continues or volume changed manually. Disable while off or previewing. |
| 32 | **Lower music while I talk** switches microphone detection. |
| 24 | **Apps to listen to** (12 semibold, secondary). Inert, like the volume caption. |
| 30 each | **Claude**, **ChatGPT**, **GitHub Copilot**, **Visual Studio Code**, then additions. Use installed icons at 20, gap 8. Toggle each row independently, allowing none. Center an 18-point `circle` or accented `checkmark.circle.fill` below the switch. |
| 30 | **Other app…** with `plus` in the icon slot. Dismiss for picker. **Listen** adds and checks once. |
| 32 + 26 | **Open at login** toggles launch. **Open log** dismisses and opens the file. |
| 26 | **Quit Undertone** (⌘Q) restores music and exits. |

**Status in priority order.** “Off”, “Claude is speaking”, “You’re talking”, “Trying 60%”, “No apps chosen”, “Waiting for Claude to open”, “Microphone not allowed”, “No sound from Claude yet”, “Listening”. Substitute actual name or level. Prefix speech with a 14-point accent waveform. Update during tracking. Use the slash when off, the filled bubble while lowered and the outline otherwise.

**Access on macOS 14.4–27.** Keep menu item titles. [Route keys through the menu](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/MenuList/Articles/ViewsInMenuItems.html). ↑↓ navigate, Space/Return activate, ←→ adjust, Esc dismisses. Mirror the system highlight on focus and hover. Give VoiceOver one labeled switch, checkbox, adjustable percentage or button per action, with state and equivalent actions. Expose status as the menu extra’s value.
