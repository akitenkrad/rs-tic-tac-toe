//! 結果画面の画像: 最終盤面の縮図と評価の推移の帯（設計書 §5）．
//!
//! 縮図は盤面の画像（[`super::board_image`]）と同じ描き方を小さい大きさで使う（[`render_board_scaled`]）．
//! 帯は 1 手 1 区画で，各手を指した後の局面の理論値を «有利な側の色» で塗り，悪手の区画の上に指した側の色の三角を付ける．
//! どちらも大きさは «セル数 × 1 セルの画素数» にぴったり合わせる．
//! [`ResultImageCache`] は «中身＋1 セルの画素数＋セル数» を鍵に，画像と protocol を作り直さずに使い回す．

use std::collections::HashMap;

use image::DynamicImage;
use ratatui::layout::Size;
use ratatui_image::protocol::Protocol;
use ratatui_image::{Resize, picker::Picker};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

use super::board_image::{BoardScene, color, pixmap_to_image, render_board_scaled};
use super::{BG, PURPLE, Rgb, mark_color};
use crate::analysis::TrailPoint;
use crate::game::{Evaluation, Mark};
use crate::graphics::{CellPixels, GraphicsDetection, GraphicsMode};

/// 縮図の幅と高さ（セル）．
pub const MINI_COLUMNS: u16 = 11;
pub const MINI_ROWS: u16 = 5;
/// 帯の高さ（セル）．
pub const BAND_ROWS: u16 = 2;
/// 1 区画の最小の幅（画素）．これより細くなるときは最後の «帯の幅 ÷ 2» 手だけを描く
/// （三目並べは最大 9 手なので通常は起きない）．
pub const MIN_SEGMENT_PIXELS: u32 = 2;

/// 同時に持っておく画像（protocol）の数の上限．
const CACHE_LIMIT: usize = 16;

/// 帯の 1 区画の絵．
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BandSegment {
    /// 区画の色（有利な側の色．引き分けは紫）．
    pub color: Rgb,
    /// 悪手なら，指した側の色（三角の印の色）．
    pub blunder: Option<Rgb>,
}

/// `perspective` の側から見た値の色: 勝ち＝`perspective` の色，負け＝相手の色，引き分け＝紫．
pub fn trail_color(value: Evaluation, perspective: Mark) -> Rgb {
    match value {
        Evaluation::Win(_) => mark_color(perspective),
        Evaluation::Draw => PURPLE,
        Evaluation::Loss(_) => mark_color(perspective.other()),
    }
}

/// 帯の値を区画の絵にする．
pub fn band_segments(points: &[TrailPoint], perspective: Mark) -> Vec<BandSegment> {
    points
        .iter()
        .map(|point| BandSegment {
            color: trail_color(point.value, perspective),
            blunder: point.blunder.then(|| mark_color(point.mover)),
        })
        .collect()
}

/// 帯をどう切り詰めるか．
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BandWindow {
    /// 前を省いたか（左端の 1 セルに «…» を出し，画像はその右から始まる）．
    pub ellipsis: bool,
    /// 描く最初の手（0 始まり）．
    pub start: usize,
    /// 画像の幅（セル）．
    pub columns: u16,
}

/// `count` 手を `columns` セルの帯に描くときの切り詰め方．1 区画が 2 px 未満になるなら，
/// 左端の 1 セルを «…» に使い，残りの幅で最後の «帯の幅 ÷ 2» 手だけを描く．
pub fn band_window(count: usize, columns: u16, cell_pixels: CellPixels) -> BandWindow {
    let width = u32::from(columns) * u32::from(cell_pixels.width);
    if count as u64 * u64::from(MIN_SEGMENT_PIXELS) <= u64::from(width) || columns < 2 {
        return BandWindow {
            ellipsis: false,
            start: 0,
            columns,
        };
    }
    let columns = columns - 1;
    let visible = (u32::from(columns) * u32::from(cell_pixels.width) / MIN_SEGMENT_PIXELS) as usize;
    BandWindow {
        ellipsis: true,
        start: count.saturating_sub(visible),
        columns,
    }
}

/// `count` 区画のうち `index` 番目の左右の端（画素．右端は含まない）．
pub fn segment_span(index: usize, count: usize, width: u32) -> (u32, u32) {
    let count = count.max(1) as u64;
    let left = (index as u64 * u64::from(width) / count) as u32;
    let right = ((index as u64 + 1) * u64::from(width) / count) as u32;
    (left, right)
}

/// 帯の画像の縦の配置（画素）: 上の `marker` に悪手の三角，下の `bar` に区画を描く．
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandRows {
    pub marker_top: f32,
    pub marker_bottom: f32,
    pub bar_top: f32,
    pub bar_bottom: f32,
}

pub fn band_rows(height: u32) -> BandRows {
    let height = height as f32;
    BandRows {
        marker_top: (height * 0.04).floor(),
        marker_bottom: (height * 0.4).round(),
        bar_top: (height * 0.48).round(),
        bar_bottom: (height * 0.94).round(),
    }
}

/// 評価の推移の帯を `columns` × `rows` セルの画像に描く．
pub fn render_band(segments: &[BandSegment], cell_pixels: CellPixels, columns: u16, rows: u16) -> Pixmap {
    let width = u32::from(columns) * u32::from(cell_pixels.width);
    let height = u32::from(rows) * u32::from(cell_pixels.height);
    let mut pixmap = Pixmap::new(width.max(1), height.max(1)).expect("nonzero band dimensions");
    pixmap.fill(color(BG, 255));
    let layout = band_rows(height);
    let count = segments.len();
    for (index, segment) in segments.iter().enumerate() {
        let (left, right) = segment_span(index, count, width);
        // 区画が広いときは右に 1 px の隙間を空けて区切りを見せる．
        let right = if right - left >= 4 { right - 1 } else { right };
        if right <= left {
            continue;
        }
        if let Some(rect) = Rect::from_ltrb(left as f32, layout.bar_top, right as f32, layout.bar_bottom) {
            pixmap.fill_rect(rect, &solid(segment.color), Transform::identity(), None);
        }
        if let Some(tint) = segment.blunder {
            let center = (left + right) as f32 / 2.0;
            let marker_height = layout.marker_bottom - layout.marker_top;
            let half = (marker_height * 0.6).max(3.0);
            let mut builder = PathBuilder::new();
            builder.move_to(center, layout.marker_top);
            builder.line_to(center + half, layout.marker_bottom);
            builder.line_to(center - half, layout.marker_bottom);
            builder.close();
            if let Some(path) = builder.finish() {
                let mut paint = solid(tint);
                paint.anti_alias = true;
                pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
    }
    pixmap
}

fn solid(rgb: Rgb) -> Paint<'static> {
    let mut paint = Paint {
        anti_alias: false,
        ..Paint::default()
    };
    paint.set_color(color(rgb, 255));
    paint
}

/// 画像のキャッシュ鍵．
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ResultImageKey {
    Mini {
        scene: BoardScene,
        cell_pixels: CellPixels,
        columns: u16,
        rows: u16,
    },
    Band {
        segments: Vec<BandSegment>,
        cell_pixels: CellPixels,
        columns: u16,
        rows: u16,
    },
}

/// 結果画面の画像と protocol のキャッシュ（盤面の `BoardImageCache` と同じ作り）．
pub struct ResultImageCache {
    signature: Option<(GraphicsMode, CellPixels)>,
    picker: Option<Picker>,
    entries: HashMap<ResultImageKey, Protocol>,
    builds: usize,
}

impl Default for ResultImageCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ResultImageCache {
    pub fn new() -> Self {
        Self {
            signature: None,
            picker: None,
            entries: HashMap::new(),
            builds: 0,
        }
    }

    /// これまでに画像と protocol を作った回数．
    pub fn build_count(&self) -> usize {
        self.builds
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.signature = None;
        self.picker = None;
        self.entries.clear();
    }

    /// 最終盤面の縮図の protocol．
    pub fn mini_protocol(&mut self, detection: &GraphicsDetection, scene: &BoardScene, columns: u16, rows: u16) -> Option<&Protocol> {
        let cell_pixels = self.prepare(detection)?;
        let key = ResultImageKey::Mini {
            scene: *scene,
            cell_pixels,
            columns,
            rows,
        };
        self.protocol(key, columns, rows, || render_board_scaled(scene, cell_pixels, columns, rows))
    }

    /// 評価の推移の帯の protocol．
    pub fn band_protocol(&mut self, detection: &GraphicsDetection, segments: &[BandSegment], columns: u16, rows: u16) -> Option<&Protocol> {
        let cell_pixels = self.prepare(detection)?;
        let key = ResultImageKey::Band {
            segments: segments.to_vec(),
            cell_pixels,
            columns,
            rows,
        };
        self.protocol(key, columns, rows, || render_band(segments, cell_pixels, columns, rows))
    }

    fn prepare(&mut self, detection: &GraphicsDetection) -> Option<CellPixels> {
        let cell_pixels = detection.cell_pixels?;
        if detection.mode == GraphicsMode::Off {
            return None;
        }
        let signature = (detection.mode, cell_pixels);
        if self.signature != Some(signature) {
            self.entries.clear();
            self.picker = detection.picker();
            self.signature = Some(signature);
        }
        Some(cell_pixels)
    }

    fn protocol(&mut self, key: ResultImageKey, columns: u16, rows: u16, render: impl FnOnce() -> Pixmap) -> Option<&Protocol> {
        if !self.entries.contains_key(&key) {
            if self.entries.len() >= CACHE_LIMIT {
                self.entries.clear();
            }
            let image = DynamicImage::ImageRgba8(pixmap_to_image(render()));
            let protocol = self
                .picker
                .as_ref()?
                .new_protocol(image, Size::new(columns, rows), Resize::Fit(None))
                .ok()?;
            self.builds += 1;
            self.entries.insert(key.clone(), protocol);
        }
        self.entries.get(&key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::evaluation_trail;
    use crate::game::{Game, Side};
    use crate::ui::board_image::{BOARD_COLUMNS, BOARD_ROWS, CellGeometry};
    use crate::ui::{DANGER, O_COLOR, X_COLOR};

    const CELLS: [CellPixels; 4] = [
        CellPixels::new(9, 20),
        CellPixels::new(8, 16),
        CellPixels::new(10, 21),
        CellPixels::new(7, 15),
    ];

    fn rgb_at(pixmap: &Pixmap, x: u32, y: u32) -> Rgb {
        let pixel = pixmap.pixel(x, y).expect("pixel inside the image");
        (pixel.red(), pixel.green(), pixel.blue())
    }

    /// X が 0・1・2 の横一列で勝つ対局．
    fn won_game() -> Game {
        let mut game = Game::new(Side::Human);
        for cell in [0, 3, 1, 4, 2] {
            game.apply(cell).unwrap();
        }
        game
    }

    fn scale_and_origin(cell_pixels: CellPixels) -> (f32, f32, f32) {
        let width = f32::from(MINI_COLUMNS) * f32::from(cell_pixels.width);
        let height = f32::from(MINI_ROWS) * f32::from(cell_pixels.height);
        let full_width = f32::from(BOARD_COLUMNS) * f32::from(cell_pixels.width);
        let full_height = f32::from(BOARD_ROWS) * f32::from(cell_pixels.height);
        let scale = (width / full_width).min(height / full_height);
        (
            scale,
            ((width - full_width * scale) / 2.0).floor(),
            ((height - full_height * scale) / 2.0).floor(),
        )
    }

    #[test]
    fn image_sizes_are_cells_times_cell_pixels() {
        let scene = BoardScene::final_position(&won_game());
        let segments = vec![
            BandSegment {
                color: X_COLOR,
                blunder: None,
            };
            7
        ];
        for cell in CELLS {
            let mini = render_board_scaled(&scene, cell, MINI_COLUMNS, MINI_ROWS);
            assert_eq!(
                (mini.width(), mini.height()),
                (
                    u32::from(MINI_COLUMNS) * u32::from(cell.width),
                    u32::from(MINI_ROWS) * u32::from(cell.height)
                ),
                "{cell:?}"
            );
            let band = render_band(&segments, cell, 30, BAND_ROWS);
            assert_eq!(
                (band.width(), band.height()),
                (30 * u32::from(cell.width), u32::from(BAND_ROWS) * u32::from(cell.height)),
                "{cell:?}"
            );
        }
    }

    #[test]
    fn mini_board_draws_the_winning_line_in_danger_colour() {
        let game = won_game();
        let scene = BoardScene::final_position(&game);
        assert_eq!(scene.winning, Some([0, 1, 2]));
        for cell in CELLS {
            let pixmap = render_board_scaled(&scene, cell, MINI_COLUMNS, MINI_ROWS);
            let (scale, x, y) = scale_and_origin(cell);
            for index in [0, 1, 2] {
                let (cx, cy) = CellGeometry::scaled(index, cell, scale, x, y).center();
                assert_eq!(
                    rgb_at(&pixmap, cx.round() as u32, cy.round() as u32),
                    DANGER,
                    "{cell:?}: winning line misses cell {index}"
                );
            }
            // 勝ちの線の無いマスの中心は線の色ではない．
            let (cx, cy) = CellGeometry::scaled(4, cell, scale, x, y).center();
            assert_ne!(rgb_at(&pixmap, cx.round() as u32, cy.round() as u32), DANGER);
        }
    }

    #[test]
    fn mini_board_does_not_draw_cell_numbers() {
        // 空きマスだけの縮図は，マスの内側がすべてマスの地の色になる（番号を描かない）．
        let scene = BoardScene::final_position(&Game::new(Side::Human));
        let cell = CellPixels::new(9, 20);
        let pixmap = render_board_scaled(&scene, cell, MINI_COLUMNS, MINI_ROWS);
        let (scale, x, y) = scale_and_origin(cell);
        for index in 0..9 {
            let geometry = CellGeometry::scaled(index, cell, scale, x, y);
            let pad = geometry.inset + geometry.inner * 0.2;
            let colours: std::collections::HashSet<Rgb> = ((geometry.left + pad) as u32..(geometry.left + geometry.width - pad) as u32)
                .flat_map(|px| ((geometry.top + pad) as u32..(geometry.top + geometry.height - pad) as u32).map(move |py| (px, py)))
                .map(|(px, py)| rgb_at(&pixmap, px, py))
                .collect();
            assert_eq!(colours.len(), 1, "cell {index} has marks inside: {colours:?}");
        }
    }

    #[test]
    fn band_segments_have_the_colour_of_their_value_and_blunders_have_a_marker() {
        let segments = [
            BandSegment {
                color: X_COLOR,
                blunder: None,
            },
            BandSegment {
                color: PURPLE,
                blunder: Some(X_COLOR),
            },
            BandSegment {
                color: O_COLOR,
                blunder: Some(O_COLOR),
            },
            BandSegment {
                color: PURPLE,
                blunder: None,
            },
        ];
        for cell in CELLS {
            let pixmap = render_band(&segments, cell, 30, BAND_ROWS);
            let rows = band_rows(pixmap.height());
            let bar_y = ((rows.bar_top + rows.bar_bottom) / 2.0) as u32;
            let marker_y = ((rows.marker_top + rows.marker_bottom) / 2.0 + 1.0) as u32;
            for (index, segment) in segments.iter().enumerate() {
                let (left, right) = segment_span(index, segments.len(), pixmap.width());
                let center = (left + right) / 2;
                assert_eq!(rgb_at(&pixmap, center, bar_y), segment.color, "{cell:?} segment {index}");
                match segment.blunder {
                    Some(tint) => assert_eq!(rgb_at(&pixmap, center, marker_y), tint, "{cell:?} marker {index}"),
                    None => assert_eq!(rgb_at(&pixmap, center, marker_y), BG, "{cell:?} no marker {index}"),
                }
            }
        }
    }

    #[test]
    fn band_colours_follow_the_trail_values_of_a_real_game() {
        let game = won_game();
        let points = evaluation_trail(&game.history, Mark::X);
        let segments = band_segments(&points, Mark::X);
        let cell = CellPixels::new(9, 20);
        let pixmap = render_band(&segments, cell, 30, BAND_ROWS);
        let rows = band_rows(pixmap.height());
        let bar_y = ((rows.bar_top + rows.bar_bottom) / 2.0) as u32;
        let marker_y = ((rows.marker_top + rows.marker_bottom) / 2.0 + 1.0) as u32;
        for (index, point) in points.iter().enumerate() {
            let (left, right) = segment_span(index, points.len(), pixmap.width());
            let center = (left + right) / 2;
            assert_eq!(rgb_at(&pixmap, center, bar_y), trail_color(point.value, Mark::X), "segment {index}");
            let expected_marker = if point.blunder { mark_color(point.mover) } else { BG };
            assert_eq!(rgb_at(&pixmap, center, marker_y), expected_marker, "marker {index}");
        }
        // O の 1 手目（3）は引き分けから負けにする悪手．ほかの手は悪手ではない．
        assert_eq!(
            points.iter().map(|point| point.blunder).collect::<Vec<_>>(),
            [false, true, false, false, false]
        );
        assert_eq!(points[1].mover, Mark::O);
        // 最後の手は X の勝ち（X の色）．O から見ると負けなので，O から見た帯でも X の色になる．
        assert_eq!(trail_color(points.last().unwrap().value, Mark::X), X_COLOR);
        let from_o = evaluation_trail(&game.history, Mark::O);
        assert_eq!(trail_color(from_o.last().unwrap().value, Mark::O), X_COLOR);
    }

    #[test]
    fn long_trails_keep_the_last_half_width_moves_and_show_an_ellipsis() {
        let cell = CellPixels::new(9, 20);
        // 30 セル × 9 px = 270 px．135 手までは 2 px 以上になる．
        assert_eq!(
            band_window(135, 30, cell),
            BandWindow {
                ellipsis: false,
                start: 0,
                columns: 30
            }
        );
        // 三目並べの最大の 9 手は切り詰めない．
        assert!(!band_window(9, 30, cell).ellipsis);
        let window = band_window(200, 30, cell);
        assert!(window.ellipsis);
        assert_eq!(window.columns, 29);
        assert_eq!(200 - window.start, 29 * 9 / 2);
        let width = u32::from(window.columns) * 9;
        for index in 0..200 - window.start {
            let (left, right) = segment_span(index, 200 - window.start, width);
            assert!(right - left >= MIN_SEGMENT_PIXELS, "segment {index} is {left}..{right}");
        }
    }

    #[test]
    fn cache_reuses_the_same_images() {
        let detection = GraphicsDetection {
            mode: GraphicsMode::Kitty,
            cell_pixels: Some(CellPixels::new(9, 20)),
            reason: crate::graphics::GraphicsReason::QueryUnavailable,
        };
        let mut cache = ResultImageCache::new();
        let scene = BoardScene::final_position(&won_game());
        let segments = vec![
            BandSegment {
                color: X_COLOR,
                blunder: None,
            };
            5
        ];
        for _ in 0..3 {
            assert!(cache.mini_protocol(&detection, &scene, MINI_COLUMNS, MINI_ROWS).is_some());
            assert!(cache.band_protocol(&detection, &segments, 30, BAND_ROWS).is_some());
        }
        assert_eq!(cache.build_count(), 2);
        let off = GraphicsDetection::default();
        assert!(cache.mini_protocol(&off, &scene, MINI_COLUMNS, MINI_ROWS).is_none());
    }

    /// 結果画面の画像を PNG に書き出す（目で確かめる用）．`UI_IMAGE_PNG_DIR` に出力先のディレクトリを渡す．
    #[test]
    #[ignore]
    fn result_image_png_export() {
        let Some(dir) = std::env::var_os("UI_IMAGE_PNG_DIR") else {
            println!("UI_IMAGE_PNG_DIR is not set; nothing written");
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let records = [
            ("win", include_str!("../../examples/records/x-wins.tttrec")),
            ("draw", include_str!("../../examples/records/perfect-draw.tttrec")),
            // 悪手を含む対局（X の 3・5・7 手目と O の 2・4・6・8 手目が悪手．人間が先手の X）．
            (
                "blunders",
                "# rs-tic-tac-toe record v1\nfirst = human\n\na1\nb1\nc1\na2\nc2\nb2\nb3\na3\nc3\n",
            ),
        ];
        let cell = CellPixels::new(9, 20);
        for (name, text) in records {
            let record = crate::record::parse(text).unwrap();
            let game = record.game_at(record.moves.len()).unwrap();
            let perspective = game.mark_for(Side::Human);
            let points = evaluation_trail(&game.history, perspective);
            println!("{name}: perspective {perspective:?}, trail {points:?}");
            let mini = render_board_scaled(&BoardScene::final_position(&game), cell, MINI_COLUMNS, MINI_ROWS);
            let band = render_band(&band_segments(&points, perspective), cell, 30, BAND_ROWS);
            // 結果の枠の中と同じ並び（縮図は内側の左から 1 セル，帯は縮図の 1 行下）にまとめた 1 枚も書く．
            let columns = 30_u32;
            let mut sheet = Pixmap::new(columns * u32::from(cell.width), 8 * u32::from(cell.height)).unwrap();
            sheet.fill(color(BG, 255));
            let paint = tiny_skia::PixmapPaint::default();
            sheet.draw_pixmap(i32::from(cell.width), 0, mini.as_ref(), &paint, Transform::identity(), None);
            sheet.draw_pixmap(0, 6 * i32::from(cell.height), band.as_ref(), &paint, Transform::identity(), None);
            let sheet_path = dir.join(format!("result_{name}_9x20.png"));
            let mini_path = dir.join(format!("result_{name}_9x20_mini.png"));
            let band_path = dir.join(format!("result_{name}_9x20_band.png"));
            pixmap_to_image(sheet).save(&sheet_path).unwrap();
            pixmap_to_image(mini).save(&mini_path).unwrap();
            pixmap_to_image(band).save(&band_path).unwrap();
            println!("wrote {}, {} and {}", sheet_path.display(), mini_path.display(), band_path.display());
        }
    }
}
