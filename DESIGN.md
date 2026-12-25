# Design

For people who play and want an FPS limit without thinking about anything else.
The window is the list of games itself: each game is a row, and its icon is dragged to the limit.

## Composition

- **Fixed width of 380**, height set by the content, without the Windows title bar. Above nine games, the list scrolls.
- **One row per game:** icon, name and, beside it, the number, which can be edited. **All other games** comes last.
- **Dragging to the start turns the limit off.** There is no separate switch.
- **Same scale in every row**, from 30 to 240 or up to the end of scale the limit or the monitor calls for, so limits can be compared.
- **Footer:** **Add game**, then the mode of the selected game and what limits it: *Precise, own engine*, *Precise, RTSS*, *NVIDIA driver* or *Not limited*. The menu, which right-clicking the row also opens, explains each mode that this PC has, says why the engine is not in the game, changes the limiter and removes the game.
- **Title bar:** the FPS and latency of the open game.
- **Ticks on the row:** where the FPS went in the last few seconds. A single tick next to the line means smooth motion.

## Brand

- **A line of light holding back an arrow**, in steel over graphite: the frame rises to the limit and stops there.
- `assets/logo.py` draws it and generates the `.ico` and the `.png`. Below 48 px the strokes get thicker.

## Color

The colors are at the top of `src/paint.rs`.

- **Near black**, with rows and tiles one shade above.
- **Each row's color comes from the game's icon:** the program has no accent color of its own.
- **Cold light (`LIGHT`):** the limit line and the keyboard focus.
- **Red (`DANGER`):** only for a rejected value.
- **Text contrast of 4.5:1 or more** against the actual background.

## Text

- **Everything in English**, interface, documentation and code, in short sentences.
- **Segoe UI Variable** (Segoe UI on Windows 10): 13 for text, 12 in the footer and title bar, 17 for the number.
- **Icons** only from Segoe MDL2 Assets, with text beside them or a name for screen readers.

## Behavior

- **Native Windows controls**, painted by us: the row is a slider, so the arrow keys, Page Up and Page Down work, and Delete removes the game.
- **On the engine the limit follows the drag; on RTSS it is only written on release** of the mouse or key, since each write costs the game one slow frame, and on the driver too, with a notice that an open game has to reopen.
- **A game that never had a limit starts in Precise**, not in the Async that RTSS uses by default.
- **No animation, and only what changed is redrawn**, to spare the game's CPU.
- **Removal is immediate and can be undone**, with no confirmation prompt.
- **One question is asked:** whether a game nobody can vouch for has no anticheat, because the wrong answer could cost an account.
