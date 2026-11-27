//! タイトルロゴを 1 枚の画像に描き，端末の画像プロトコルで置く．
//!
//! «TIC TAC TOE» の 1 段を内蔵の線画フォント（[`super::strokes`]）で描く．
//! 線の端は丸め，同じ色の太い半透明の線を下に重ねて外側に弱い光を出す．
//! 画像の大きさは文字のロゴの領域（`draw_title` の `logo`．空行，ロゴの 3 行，空行の 5 行）
//! と同じ [`LOGO_COLUMNS`] × [`LOGO_ROWS`] セルにぴったり合わせる．
//! [`TitleImageCache`] は «1 セルの画素数＋セル数» を鍵に，画像と protocol を作り直さずに使い回す．

use image::DynamicImage;
use ratatui::layout::Size;
use ratatui_image::protocol::Protocol;
use ratatui_image::{Resize, picker::Picker};
use tiny_skia::{Color, Pixmap};

use super::board_image::pixmap_to_image;
use super::strokes::{GlyphStroke, TextStyle, draw_glyph, glyph, glyph_aspect};
use super::{ACCENT, BG, O_COLOR, Rgb, X_COLOR};
use crate::graphics::{CellPixels, GraphicsDetection, GraphicsMode};

/// ロゴの幅（セル）．文字のロゴの行の幅．
pub const LOGO_COLUMNS: u16 = 37;
/// ロゴの高さ（セル）．文字のロゴの領域（5 行）と同じ高さなので，タイトル画面の配置は変わらない．
pub const LOGO_ROWS: u16 = 5;

/// ロゴの文字列．
pub const LOGO_TEXT: &str = "TIC TAC TOE";

/// ロゴの字の色．O は O の色（盤面と同じ），T・C は X の色，I・A・E はアクセント色．
pub fn logo_color(character: char) -> Rgb {
    match character {
        'O' => O_COLOR,
        'T' | 'C' => X_COLOR,
        _ => ACCENT,
    }
}

/// ロゴの画像の大きさ（画素）．
pub fn logo_pixel_size(cell_pixels: CellPixels, columns: u16, rows: u16) -> (u32, u32) {
    (
        u32::from(columns) * u32::from(cell_pixels.width),
        u32::from(rows) * u32::from(cell_pixels.height),
    )
}

/// 置いた 1 字（字形の箱と色と線の太さ）．
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedGlyph {
    pub character: char,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub stroke: f32,
    pub color: Rgb,
}

impl PlacedGlyph {
    /// 光を含めた，この字が画素を描きうる範囲の左右（画素）．
    pub fn ink_span(&self) -> (f32, f32) {
        let reach = glow_reach(self.stroke);
        (self.left - reach, self.left + self.width + reach)
    }
}

/// 光の線の太さ（本体の線の太さに対する倍率）と不透明度．
const GLOW_FACTOR: f32 = 2.6;
const GLOW_ALPHA: u8 = 56;

/// 字形の箱から光の外縁（アンチエイリアスの 1 画素を含む）までの距離．
fn glow_reach(stroke: f32) -> f32 {
    stroke * GLOW_FACTOR / 2.0 + 1.0
}

/// 字の並べ方．
struct RowStyle {
    /// 字と字の間の空き（字の高さに対する比）．
    letter_gap: f32,
    /// 語と語の間の空き（字の高さに対する比）．空白 1 字の代わり．
    word_gap: f32,
    /// 字の高さの上限（段の高さに対する比）．
    fill: f32,
    /// 線の太さ（字の高さに対する比）と最小値（画素）．
    stroke: f32,
    min_stroke: f32,
}

const LOGO_STYLE: RowStyle = RowStyle {
    letter_gap: 0.3,
    word_gap: 0.75,
    fill: 0.66,
    stroke: 0.12,
    min_stroke: 2.0,
};

/// 字の高さを 1 としたときの行の幅．
fn row_units(text: &str, style: &RowStyle) -> f32 {
    let mut units = 0.0;
    let mut previous_letter = false;
    for character in text.chars() {
        if character == ' ' {
            units += style.word_gap;
            previous_letter = false;
        } else {
            if previous_letter {
                units += style.letter_gap;
            }
            units += glyph_aspect(character);
            previous_letter = true;
        }
    }
    units
}

/// 字を，箱 `(left, top, width, height)` の中央に並べる．
fn layout_row(text: &str, style: &RowStyle, area: (f32, f32, f32, f32), color: impl Fn(usize, char) -> Rgb) -> Vec<PlacedGlyph> {
    let (left, top, width, height) = area;
    let units = row_units(text, style).max(f32::EPSILON);
    // 光が箱の外に出ないように，光の半分の太さぶん内側に収める．
    let mut glyph_height = (height * style.fill).min(width / units);
    let stroke = (glyph_height * style.stroke).max(style.min_stroke);
    let margin = glow_reach(stroke);
    glyph_height = glyph_height.min(((width - margin * 2.0) / units).max(1.0));
    let mut x = left + (width - glyph_height * units) / 2.0;
    let y = top + (height - glyph_height) / 2.0;
    let mut placed = Vec::new();
    let mut previous_letter = false;
    for (index, character) in text.chars().enumerate() {
        if character == ' ' {
            x += glyph_height * style.word_gap;
            previous_letter = false;
            continue;
        }
        if previous_letter {
            x += glyph_height * style.letter_gap;
        }
        let glyph_width = glyph_height * glyph_aspect(character);
        placed.push(PlacedGlyph {
            character,
            left: x,
            top: y,
            width: glyph_width,
            height: glyph_height,
            stroke,
            color: color(index, character),
        });
        x += glyph_width;
        previous_letter = true;
    }
    placed
}

/// ロゴの全字の位置（«TIC TAC TOE» の 9 字の順）．
pub fn layout_logo(cell_pixels: CellPixels, columns: u16, rows: u16) -> Vec<PlacedGlyph> {
    let (width, height) = logo_pixel_size(cell_pixels, columns, rows);
    layout_row(LOGO_TEXT, &LOGO_STYLE, (0.0, 0.0, width as f32, height as f32), |_, character| {
        logo_color(character)
    })
}

fn draw_placed(pixmap: &mut Pixmap, placed: &PlacedGlyph, strokes: &[GlyphStroke], width: f32, alpha: u8) {
    draw_glyph(
        pixmap,
        strokes,
        placed.left,
        placed.top,
        placed.width,
        placed.height,
        TextStyle {
            height: placed.height,
            width,
            color: placed.color,
            alpha,
        },
    );
}

/// ロゴを 1 枚の画像に描く．大きさは «セル数 × 1 セルの画素数» にぴったり合う．
pub fn render_logo(cell_pixels: CellPixels, columns: u16, rows: u16) -> Pixmap {
    let (width, height) = logo_pixel_size(cell_pixels, columns, rows);
    let mut pixmap = Pixmap::new(width.max(1), height.max(1)).expect("nonzero logo dimensions");
    pixmap.fill(Color::from_rgba8(BG.0, BG.1, BG.2, 255));
    let placed = layout_logo(cell_pixels, columns, rows);
    // 光を先にすべて描き，本体の線を上に重ねる（隣の字の光で本体の色が変わらないように）．
    for item in &placed {
        if let Some(strokes) = glyph(item.character) {
            draw_placed(&mut pixmap, item, strokes, item.stroke * GLOW_FACTOR, GLOW_ALPHA);
        }
    }
    for item in &placed {
        if let Some(strokes) = glyph(item.character) {
            draw_placed(&mut pixmap, item, strokes, item.stroke, 255);
        }
    }
    pixmap
}

/// 画像のキャッシュ鍵．
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TitleImageKey {
    pub cell_pixels: CellPixels,
    pub columns: u16,
    pub rows: u16,
}

/// ロゴの画像と protocol のキャッシュ（盤面の `BoardImageCache` と同じ作り）．
///
/// ロゴは状態を持たないので，鍵が変わらない限り 1 枚を使い回す．タイトル画面に戻っても作り直さない．
pub struct TitleImageCache {
    signature: Option<(GraphicsMode, CellPixels)>,
    picker: Option<Picker>,
    entry: Option<(TitleImageKey, Protocol)>,
    builds: usize,
}

impl Default for TitleImageCache {
    fn default() -> Self {
        Self::new()
    }
}

impl TitleImageCache {
    pub fn new() -> Self {
        Self {
            signature: None,
            picker: None,
            entry: None,
            builds: 0,
        }
    }

    /// これまでに画像と protocol を作った回数．
    pub fn build_count(&self) -> usize {
        self.builds
    }

    pub fn is_empty(&self) -> bool {
        self.entry.is_none()
    }

    pub fn clear(&mut self) {
        self.signature = None;
        self.picker = None;
        self.entry = None;
    }

    /// ロゴの protocol を返す．同じ鍵の protocol があれば作り直さない．
    pub fn protocol(&mut self, detection: &GraphicsDetection, columns: u16, rows: u16) -> Option<&Protocol> {
        let cell_pixels = detection.cell_pixels?;
        if detection.mode == GraphicsMode::Off {
            return None;
        }
        let signature = (detection.mode, cell_pixels);
        if self.signature != Some(signature) {
            self.entry = None;
            self.picker = detection.picker();
            self.signature = Some(signature);
        }
        let key = TitleImageKey { cell_pixels, columns, rows };
        if self.entry.as_ref().map(|(cached, _)| *cached) != Some(key) {
            let image = DynamicImage::ImageRgba8(pixmap_to_image(render_logo(cell_pixels, columns, rows)));
            let protocol = self
                .picker
                .as_ref()?
                .new_protocol(image, Size::new(columns, rows), Resize::Fit(None))
                .ok()?;
            self.builds += 1;
            self.entry = Some((key, protocol));
        }
        self.entry.as_ref().map(|(_, protocol)| protocol)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphics::GraphicsReason;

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

    /// 字の箱（光を含む左右，箱の上下）の中の画素．
    fn pixels_of(pixmap: &Pixmap, placed: &PlacedGlyph) -> Vec<Rgb> {
        let (from, to) = placed.ink_span();
        let reach = glow_reach(placed.stroke);
        let x0 = from.max(0.0).floor() as u32;
        let x1 = (to.ceil() as u32).min(pixmap.width());
        let y0 = (placed.top - reach).max(0.0).floor() as u32;
        let y1 = ((placed.top + placed.height + reach).ceil() as u32).min(pixmap.height());
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .map(|(x, y)| rgb_at(pixmap, x, y))
            .collect()
    }

    #[test]
    fn logo_size_is_cells_times_cell_pixels() {
        for cell in CELLS {
            let pixmap = render_logo(cell, LOGO_COLUMNS, LOGO_ROWS);
            assert_eq!(pixmap.width(), 37 * u32::from(cell.width), "{cell:?}");
            assert_eq!(pixmap.height(), 5 * u32::from(cell.height), "{cell:?}");
            let image = pixmap_to_image(pixmap);
            assert_eq!(image.dimensions(), logo_pixel_size(cell, LOGO_COLUMNS, LOGO_ROWS));
        }
    }

    #[test]
    fn glyphs_stay_inside_the_image_without_overlapping() {
        for cell in CELLS {
            let (width, height) = logo_pixel_size(cell, LOGO_COLUMNS, LOGO_ROWS);
            let placed = layout_logo(cell, LOGO_COLUMNS, LOGO_ROWS);
            assert_eq!(placed.iter().map(|item| item.character).collect::<String>(), "TICTACTOE");
            for item in &placed {
                let (from, to) = item.ink_span();
                assert!(from >= -0.01 && to <= width as f32 + 0.01, "{cell:?} {item:?}");
                assert!(item.top >= 0.0 && item.top + item.height <= height as f32, "{cell:?} {item:?}");
            }
            for pair in placed.windows(2) {
                assert!(pair[0].left + pair[0].width < pair[1].left, "{cell:?} {pair:?}");
            }
            // 字の高さは 1 セルの高さより大きい（文字のロゴの 3 行に近い大きさ）．
            assert!(placed[0].height > f32::from(cell.height), "{cell:?} logo is too small: {:?}", placed[0]);
        }
    }

    #[test]
    fn the_o_of_toe_has_the_o_colour_and_no_other_letter_does() {
        for cell in CELLS {
            let pixmap = render_logo(cell, LOGO_COLUMNS, LOGO_ROWS);
            let placed = layout_logo(cell, LOGO_COLUMNS, LOGO_ROWS);
            // ロゴの中の O は «TOE» の 1 字だけ．
            assert_eq!(placed.iter().filter(|item| item.character == 'O').count(), 1);
            for item in &placed {
                let has_o = pixels_of(&pixmap, item).contains(&O_COLOR);
                assert_eq!(has_o, item.character == 'O', "{cell:?} {item:?}");
            }
        }
    }

    #[test]
    fn letters_alternate_x_and_accent_colours() {
        let placed = layout_logo(CELLS[0], LOGO_COLUMNS, LOGO_ROWS);
        for item in placed {
            let expected = match item.character {
                'O' => O_COLOR,
                'T' | 'C' => X_COLOR,
                _ => ACCENT,
            };
            assert_eq!(item.color, expected, "{}", item.character);
        }
    }

    #[test]
    fn cache_without_images_returns_nothing() {
        let mut cache = TitleImageCache::new();
        assert!(cache.protocol(&GraphicsDetection::default(), LOGO_COLUMNS, LOGO_ROWS).is_none());
        assert_eq!(cache.build_count(), 0);
        assert!(cache.is_empty());
    }

    #[test]
    fn cache_builds_once_per_key() {
        let mut detection = GraphicsDetection {
            mode: GraphicsMode::Kitty,
            cell_pixels: Some(CELLS[0]),
            reason: GraphicsReason::QueryUnavailable,
        };
        let mut cache = TitleImageCache::new();
        assert!(cache.protocol(&detection, LOGO_COLUMNS, LOGO_ROWS).is_some());
        assert!(cache.protocol(&detection, LOGO_COLUMNS, LOGO_ROWS).is_some());
        assert_eq!(cache.build_count(), 1, "the logo was rebuilt for the same key");
        detection.cell_pixels = Some(CELLS[1]);
        assert!(cache.protocol(&detection, LOGO_COLUMNS, LOGO_ROWS).is_some());
        assert_eq!(cache.build_count(), 2);
    }

    /// ロゴを PNG に書き出す（目で確かめる用）．`UI_IMAGE_PNG_DIR` に出力先のディレクトリを渡す．
    #[test]
    #[ignore]
    fn logo_png_export() {
        let Some(dir) = std::env::var_os("UI_IMAGE_PNG_DIR") else {
            println!("UI_IMAGE_PNG_DIR is not set; nothing written");
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("logo_9x20.png");
        pixmap_to_image(render_logo(CELLS[0], LOGO_COLUMNS, LOGO_ROWS)).save(&path).unwrap();
        println!("wrote {}", path.display());
    }
}
