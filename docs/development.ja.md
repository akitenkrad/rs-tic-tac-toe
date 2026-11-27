[English](development.md) | **日本語**

# 開発者向け情報

## ビルド

```sh
cargo build --release
cargo run --release                      # play
cargo run --release -- replay FILE       # replay a record
```

rs-tic-tac-toe は Rust edition 2024 で，描画に [ratatui](https://ratatui.rs)，コマンドラインに [clap](https://docs.rs/clap) を使っています．構成は [rs-nim](https://github.com/akitenkrad/rs-nim) にならっています．

## ソース構成

| ファイル | 役割 |
|---|---|
| `build.rs` | ビルドした git コミットの短いハッシュを埋め込む（git が使えない場合は `unknown`） |
| `src/main.rs` | コマンドラインの解析，端末の初期化と復元（term-graphics の `terminal::init_terminal` を使う．終了時の kitty 画像の消去も crate が行う），イベントループ（33 ms ごとの tick），`replay --print`，`graphics` サブコマンド |
| `src/lib.rs` | 以下のモジュールをライブラリとして公開する（結合テストから使うため） |
| `src/game.rs` | 盤，ルール，マスの表記，メモ化したミニマックス探索（`solve`，`best_moves`）．UI に依存しない |
| `src/analysis.rs` | 結果画面の評価の推移の帯．各手を指した後の値を指定した側から見て並べる（`evaluation_trail`．手番の側から見た `position_value` の値を変換する）ことと，悪手の判定．UI に依存しない |
| `src/ai.rs` | CPU の着手選択（難易度ごとの正答率）と小さな xorshift 乱数 |
| `src/record.rs` | `.tttrec` 棋譜の読み書きと，任意の手数の局面の再構成 |
| `src/graphics.rs` | `term_graphics::graphics`（端末の画像表示方式の判定．`--graphics`，tmux / screen，端末への問い合わせ，1 セルの画素数，試験画像）を `crate::graphics` として再エクスポートする |
| `src/build_info.rs` | タイトル画面と About 画面に出すバージョン文字列（整形は `term_graphics::version::short_version_for`） |
| `src/app.rs` | 画面遷移，入力，通常モードとリプレイモード，CPU の思考演出，アニメーション，セッション戦績，紙吹雪と雨，結果画面の評価の推移の帯の値（終局時に一度だけ求める） |
| `src/ui/mod.rs` | 文字による描画（全画面と，画像を使わない場合の盤面），盤面とロゴの画像の配置，結果の枠の配置（見出し，縮図とカード，帯，凡例，キー）と画像を使わない場合の受け皿．画像は `term_graphics::image_cache::place_image` で置き，パーティクルは画像の領域（`ImageRegions`）に書かない |
| `src/ui/result_image.rs` | tiny-skia による結果画面の画像．最終盤面の縮図（`board_image.rs` の盤面の描き方を小さい大きさで使う．マス番号は描かない）と，悪手の三角つきの評価の推移の帯，長い帯の切り詰め方，画像と画像プロトコルのキャッシュ．画像プロトコルのキャッシュは `term_graphics::image_cache::ImageCache` を使う |
| `src/ui/board_image.rs` | tiny-skia による盤面の画像（マス，X/O，枠，置くアニメーション，勝ちの線，評価の輪，マス番号），マスごとの部品画像のキャッシュ，盤面の状態と 1 セルの画素数を鍵にした画像と画像プロトコルのキャッシュ．画像プロトコルのキャッシュは `term_graphics::image_cache::ImageCache` を使う |
| `src/ui/title_image.rs` | タイトルロゴの画像（線の端を丸め光を重ねた `TIC TAC TOE`）と，1 セルの画素数とセル数を鍵にしたそのキャッシュ．画像プロトコルのキャッシュは `term_graphics::image_cache::ImageCache` を使う |

ほかの rs-games の端末ゲームと共通の画像まわりの部品は [term-graphics](https://github.com/akitenkrad/rs-term-graphics) から使います（`Cargo.toml` で git の revision を固定）．画像表示方式の判定（`graphics`），panic フックつきの端末の初期化と復元（`terminal`），ロゴとマス番号の線画フォント（`strokes`），画像プロトコルのキャッシュと画像の配置（`image_cache`），バージョンの整形（`version`）です．これらのテストは crate の側にあります．

`App` は 2 つのモードのどちらかで動きます．`Mode::Normal`（CPU との対局）と `Mode::Replay`（`Record` の再生）です．リプレイモードは盤の描画を通常モードと共有します．1 手戻るときは着手を取り消すのではなく，棋譜から局面を作り直します．

## テスト

```sh
cargo test                              # unit and integration tests
cargo test -- --ignored --nocapture     # text dump of the screens and a full game against the CPU
cargo test --release -- --ignored --nocapture board_image  # time to build one board image
UI_IMAGE_PNG_DIR=/some/dir cargo test -- --ignored png_export  # write the board, logo and result screen images as PNG
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

主なテスト:

- `game` のテストは，8 本のライン，引き分け，不正な手を確かめ，到達可能なすべての局面で `solve` がメモ化なしのミニマックスと一致することを確かめます．
- `ai` のテストは，最強の CPU が X でも O でも，相手のあらゆる着手列に対して一度も負けないこと，最強同士が必ず引き分けになることを確かめます．
- `record` のテストは，2 通りの表記，行番号付きの各エラー，`to_text` → `parse` の往復，`examples/records/` の全ファイルを確かめます．
- `app` と `ui` のテストは，リプレイの前進・後退・先頭・末尾への移動，保存した対局を読み戻せることを確かめ，最小サイズ 80 × 24 で全画面を描画します．
- `tests/regression/` には，テスト中に見つかった境界条件（パーサの端のケースと状態遷移）と，埋め込んだバージョン文字列の結合テストを置いています（画像表示方式の判定は term-graphics でテストします）．`result_trail.rs` は，全サンプル棋譜の評価の推移の帯が `position_value` を手ごとに呼んだ値と X・O どちらの側から見ても一致し，最後が実際の結果で，最善手どうしの引き分けに悪手が無く，`x-wins.tttrec` の悪手が O の `c1` の 1 つだけであること，勝ち → 引き分けの手は悪手で，勝ちの手数が延びただけの手は悪手でないことを確かめます．
- `tests/regression/ui_baseline/` には，タイトル・対局中・終局・リプレイの画面のテキストダンプを両言語で置いています．`src/ui/mod.rs` の単体テストが，画像を使わずに描いた画面がこれと一致することを確かめます．
- `ui::board_image` と `ui::title_image` のテストは画像の画素を読み，マスの中心付近の X/O の色，3 マスの中心を通る勝ちの線，評価ごとに違う輪の色，画像の大きさ（セル数 × 1 セルの画素数），アニメーションの進みとキャッシュ鍵，`TOE` の O の O の色を確かめます．`ui::result_image` のテストは，縮図の勝ちの線の赤，帯の各区画の色とその上の悪手の三角，画像の大きさを確かめます．`ui` のテストは，複数の端末の大きさで結果の枠とその中の画像が盤面の画像に重ならないこと，80 × 24 で結果の枠の文言が両言語とも切れずに収まることも確かめます．
