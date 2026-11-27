**English** | [日本語](development.ja.md)

# Development

## Building

```sh
cargo build --release
cargo run --release                      # play
cargo run --release -- replay FILE       # replay a record
```

rs-tic-tac-toe uses Rust edition 2024, [ratatui](https://ratatui.rs) for drawing and [clap](https://docs.rs/clap) for the command line. Its structure follows [rs-nim](https://github.com/akitenkrad/rs-nim).

## Source layout

| File | Role |
|---|---|
| `build.rs` | Embeds the short git commit hash of the build (`unknown` when git is not available) |
| `src/main.rs` | Command-line parsing, terminal set-up and restoration through term-graphics (`terminal::init_terminal`, which also deletes kitty images on exit), the event loop (33 ms tick), `replay --print` and the `graphics` subcommand |
| `src/lib.rs` | Exposes the modules below as a library, so integration tests can use them |
| `src/game.rs` | Board, rules, cell notation, and the memoised minimax solver (`solve`, `best_moves`). Independent of the UI |
| `src/analysis.rs` | The evaluation strip of the result screen: the value after each move seen from a given side (`evaluation_trail`, converting `position_value`, which is from the side to move), and the blunder test. Independent of the UI |
| `src/ai.rs` | CPU move selection (per-difficulty accuracy) and a small xorshift RNG |
| `src/record.rs` | Reading and writing `.tttrec` records, and rebuilding the position after any number of moves |
| `src/graphics.rs` | Re-exports `term_graphics::graphics` (choosing the terminal image protocol: `--graphics`, tmux / screen, terminal query, cell size in pixels, and the test image) as `crate::graphics` |
| `src/build_info.rs` | The version string shown on the title and About screens (formatted by `term_graphics::version::short_version_for`) |
| `src/app.rs` | Screens, input, normal and replay modes, CPU "thinking", animations, session tally, confetti and rain, and the evaluation strip values of the result screen (computed once when a game ends) |
| `src/ui/mod.rs` | Drawing with text (every screen, and the board when images are not used), placing the board and logo images, and the layout of the result frame (headline, miniature and card, strip, legend, keys) with its text fallback; images are placed with `term_graphics::image_cache::place_image`, and particles skip the cells an image covers (`ImageRegions`) |
| `src/ui/result_image.rs` | The result screen images with tiny-skia: the miniature of the final board (the board drawing of `board_image.rs` at a smaller size, without cell numbers) and the evaluation strip with blunder triangles, how a long strip is cut, and a cache of images and image protocols; the protocol cache is `term_graphics::image_cache::ImageCache` |
| `src/ui/board_image.rs` | The board as one image with tiny-skia (cells, X and O, frames, placing animation, winning line, evaluation rings, cell numbers), a cache of per-cell part images, and a cache of images and image protocols keyed by the board state and the cell size in pixels; the protocol cache is `term_graphics::image_cache::ImageCache` |
| `src/ui/title_image.rs` | The title logo as one image (`TIC TAC TOE` with rounded strokes and a glow) and its cache keyed by the cell size in pixels and the size in cells; the protocol cache is `term_graphics::image_cache::ImageCache` |

The image parts shared with the other rs-games terminal games come from [term-graphics](https://github.com/akitenkrad/rs-term-graphics), pinned to a git revision in `Cargo.toml`: image protocol detection (`graphics`), terminal set-up and teardown with the panic hook (`terminal`), the stroke font of the logo and the cell numbers (`strokes`), the image protocol cache and image placement (`image_cache`) and the version format (`version`). Their tests live in that crate.

`App` runs in one of two modes: `Mode::Normal` (play against the CPU) and `Mode::Replay` (play back a `Record`). Replay mode reuses the same board drawing; stepping backwards rebuilds the position from the record instead of undoing moves.

## Tests

```sh
cargo test                              # unit and integration tests
cargo test -- --ignored --nocapture     # text dump of the screens and a full game against the CPU
cargo test --release -- --ignored --nocapture board_image  # time to build one board image
UI_IMAGE_PNG_DIR=/some/dir cargo test -- --ignored png_export  # write the board, logo and result screen images as PNG
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Highlights:

- `game` tests check all eight lines, draws, illegal moves, and that `solve` agrees with an unmemoised minimax on every reachable position.
- `ai` tests check that the Perfect CPU never loses, as X or O, against every possible sequence of opponent moves, and that Perfect against Perfect always draws.
- `record` tests cover both notations, every error kind with its line number, the `to_text` → `parse` round trip and every file in `examples/records/`.
- `app` and `ui` tests drive replay forward, backward, to the start and to the end, check that saved games parse back, and render every screen at the minimum 80 × 24 size.
- `tests/regression/` holds integration tests for boundary cases found while testing: parser edge cases and state transitions, and the embedded version string (the image protocol decision is tested in term-graphics). `result_trail.rs` checks that the evaluation strip of every sample record matches `position_value` called move by move from both sides, ends with the actual result, has no blunder in the perfect draw and exactly one (O's `c1`) in `x-wins.tttrec`, and that a win → draw move is a blunder while a slower win is not.
- `tests/regression/ui_baseline/` holds text dumps of the title, game, game-over and replay screens in both languages; a unit test in `src/ui/mod.rs` checks that the screens drawn without images still match them.
- `ui::board_image` and `ui::title_image` tests read pixels of the images: mark colours near the cell centres, the winning line through the three centres, a different ring colour per evaluation, the image size (cells × cell pixels), animation progress and cache keys, and the O colour in the O of `TOE`. `ui::result_image` tests check the red winning line of the miniature, the colour of each strip block and the blunder triangle above it, and the image sizes. `ui` tests also check that the result frame and its images never overlap the board image at several terminal sizes, and that every text of the result frame fits at 80 × 24 in both languages.
