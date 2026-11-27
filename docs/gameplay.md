**English** | [日本語](gameplay.ja.md)

# Playing rs-tic-tac-toe

## Rules

Two players take turns placing their mark on a 3 × 3 board. The first player plays **X**, the second plays **O**. The first to get three of their marks in a row — horizontally, vertically or diagonally — wins. If the board fills up with no line, the game is a draw.

## Cell names

Cells can be named in two ways, both on screen and in [record files](replay.md):

```text
    a    b    c          1  2  3
1   a1   b1   c1         4  5  6
2   a2   b2   c2         7  8  9
3   a3   b3   c3
```

- Coordinates: a column letter `a`–`c` (left to right) and a row number `1`–`3` (top to bottom).
- Numbers: `1`–`9` in reading order, starting at the top left. Note that this is **not** the numeric-keypad layout.

## Starting a game

Run `rs-tic-tac-toe` (or `cargo run --release`) to open the title screen.

| Key | Setting | Values |
|---|---|---|
| `d` | Difficulty | Easy / Normal / Perfect |
| `f` | First player (plays X) | You / CPU |
| `l` | Language | English / 日本語 |
| `Enter` / `Space` | Start | |
| `a` | About screen | Rules, difficulty levels, how to read the evaluation, controls, version and repository URL. `Esc`, `a` or `q` returns to the title |
| `q` | Quit | |

The CPU picks one of the best moves (see [strategy](strategy.md)) with a probability that depends on the difficulty — 20 % on Easy, 65 % on Normal — and otherwise plays a random empty cell. On Perfect it always plays a best move and never loses.

The bottom-right corner of the title screen shows the version, e.g. `v0.1.0 (abc1234)` (the version and the short git commit hash of the build; only the version when the hash is not available).

## Controls during a game

| Key | Action |
|---|---|
| `←` `↑` `↓` `→` | Move the cursor |
| `1`-`9` | Select that cell (press the same number again, or `Enter`, to place) |
| `Enter` / `Space` | Place your mark on the selected cell |
| `h` | Hint: highlight the best move, or tell you when only a draw or a loss is left |
| `e` | Toggle the evaluation panel |
| `s` | Save the current game as a record file (see [replay](replay.md)) |
| `n` | New game |
| `t` / `Esc` | Back to the title screen |
| `q` / `Ctrl-C` | Quit |

The CPU briefly highlights the cell it has chosen before placing its mark, and new marks fade in. When someone wins, the winning line flashes; winning showers the screen with confetti and losing makes it rain. The side panel keeps a win / loss / draw tally for the session.

## The evaluation panel

Press `e` to label every empty cell with the result of playing there, assuming perfect play afterwards, from the point of view of the player to move:

- **Win n** — you win, and the game ends after `n` moves counting this one (`Win 1` is an immediate win).
- **Draw** — best play from both sides leads to a draw.
- **Loss n** — the opponent can force a win, ending the game after `n` moves.

## The result screen

When a game ends, the whole right-hand column becomes the result frame (the status, session score and move log panels are hidden until the next game). From top to bottom it shows:

1. **Headline** — who won, or a draw, in the winner's colour. The frame border blinks.
2. **Miniature and card** — on the left a miniature of the final board (11 × 5 cells) with the red winning line, without cell numbers or evaluations (images only); on the right a card with the number of moves, the session score (`W` wins, `L` losses, `D` draws) and the difficulty.
3. **Evaluation strip** — one block per move, left to right, coloured by the theoretical value of the position after that move (perfect play from then on, the same values as [the evaluation panel](#the-evaluation-panel)), seen from your side: your colour means you could force a win, the CPU's colour that the CPU could, purple a draw. The last block is the actual result. A small triangle above a block marks a **blunder**: a move that made the value worse for the player who made it (from a win to a draw or a loss, or from a draw to a loss). A winning move that only makes the win take longer is not a blunder. The triangle has the colour of the player who blundered.
4. **Legend and blunder count** — `■X win ■Draw ■O win ▲Blunder`, and the number of blunders by X and by O.
5. **Keys** — `Enter` new game, `t` title.

With images the strip is an image 30 cells wide and 2 rows high, with the triangles in the upper row. Without images the miniature is not shown, the card moves to the left, and the strip is one coloured `■` per move (`▲` for a blunder) on a single line.

For example, if you play X, open in a corner (`a1`) and the CPU answers on an edge next to it (`a2`), the second block is already your colour with a triangle in the CPU's colour: that reply turned a draw into a forced win for you.

## Language

The interface is in English by default. Switch to Japanese with `l` on the title screen, or start the game with `--lang ja` (this also works for `replay`).

## Terminal images

`--graphics` selects the terminal image protocol. It is also valid with `replay`.

| Value | Meaning |
|---|---|
| `auto` (default) | Ask the terminal at start-up and use kitty, iTerm2 or Sixel, in that order, if supported. Inside tmux or GNU screen, or when standard input or output is not a terminal, or when the terminal does not answer within two seconds, images are not used |
| `kitty`, `sixel`, `iterm2` | Use that protocol whatever the terminal reports, also inside tmux or GNU screen (the terminal is still asked for the size of one cell in pixels; images are not used when standard input or output is not a terminal, or when that size is unknown) |
| `off` | Never use images |

When images can be used, the board is drawn as one image in the same 35 × 15 cells as the text board. Cells are rounded squares, X is two thick diagonal strokes and O a thick ring, both anti-aliased. The selected cell has a blue frame, hinted cells a green frame, and the three cells of a winning line a flashing red frame; a thick red line is drawn through the centres of the winning cells. A placed mark grows into place (X one stroke after the other, O clockwise from twelve o'clock). Empty cells show their number, small and faint, in the top-left corner.

The title logo is also drawn as one image, in the same 37 × 5 cells as the text logo, as a single row `TIC TAC TOE` with rounded strokes and a faint glow. The O has the colour of O on the board and the other letters alternate between the colour of X (T, C) and the accent colour (I, A, E). When images are not used, or the logo does not fit, the text logo is drawn as before.

With the evaluation panel on (`e`), every empty cell gets a coloured ring: green for a win, purple for a draw and red for a loss, with the number of moves `n` inside (a draw has no number). A legend under the board reads `Win n / Draw / Loss n  n = moves incl. this one`; see [the evaluation panel](#the-evaluation-panel) for what the values mean. On the result screen the miniature of the final board and the evaluation strip are also images (see [the result screen](#the-result-screen)). The rest of the screen (status, side panels, move log, help, the title screen apart from the logo, and the text of the result screen) is still drawn with text, and the result frame takes the right-hand column so that it never covers the board image. Without images the board is drawn with text as before and there is no legend.

`rs-tic-tac-toe graphics` prints the detected protocol, the size of one cell in pixels and, if images are not used, the reason, and shows a test image when images can be used. With kitty, images are deleted when the game exits (normally, on `Ctrl-C` or on a crash).

## Terminal requirements

- At least **80 × 24** cells. A smaller terminal shows a message asking you to enlarge it.
- A true-colour (24-bit) terminal is recommended: WezTerm, iTerm2, kitty, Alacritty, …
- Marks are drawn with background-coloured cells, so no special font is required.
- If box-drawing characters look misaligned in a CJK locale, set your terminal's *East Asian Ambiguous width* to 1 (narrow).
