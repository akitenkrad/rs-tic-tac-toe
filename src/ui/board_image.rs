//! 盤面を 1 枚の画像に描き，端末の画像プロトコルで置く．
//!
//! 盤面の状態を [`BoardScene`] に写し取り，[`render_board`] で `tiny-skia` の [`Pixmap`] に描く．
//! [`BoardImageCache`] は «状態＋1 セルの画素数» を鍵に，画像と protocol を作り直さずに使い回す．

use std::collections::HashMap;

use image::{DynamicImage, RgbaImage};
use ratatui::layout::Size;
use ratatui_image::protocol::Protocol;
use ratatui_image::{Resize, picker::Picker};
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform};

use super::strokes::{TextStyle, draw_text, draw_text_centered};
use super::{ACCENT, BG, CELL_BG, CELL_EDGE, DANGER, DIM, PURPLE, Rgb, X_COLOR, mark_color};
use crate::app::{App, PLACEMENT_ANIM};
use crate::game::{Evaluation, Game, Mark, Outcome, solve};
use crate::graphics::{CellPixels, GraphicsDetection, GraphicsMode};

/// 盤面の幅（セル）．
pub const BOARD_COLUMNS: u16 = 35;
/// 盤面の高さ（セル）．
pub const BOARD_ROWS: u16 = 15;
/// 1 マスの幅と横の間隔（セル）．縦は間を空けずに `CELL_ROWS` ずつ並ぶ．
pub const CELL_COLUMNS: u16 = 11;
pub const CELL_STRIDE_X: u16 = 12;
pub const CELL_ROWS: u16 = 5;

/// アニメーションの進み具合を何段に量子化するか．
/// 1 回のアニメーション（`PLACEMENT_ANIM`）で画像を作り直すのが毎秒 30 回以下になる段数．
pub const PROGRESS_STEPS: u8 = (PLACEMENT_ANIM.as_millis() * 30 / 1000) as u8;

/// 同時に持っておく画像（protocol）の数の上限．
const CACHE_LIMIT: usize = 64;

/// 進み具合 0.0〜1.0 を 0〜[`PROGRESS_STEPS`] に量子化する．
pub fn quantize_progress(progress: f32) -> u8 {
    (progress.clamp(0.0, 1.0) * f32::from(PROGRESS_STEPS)).round() as u8
}

fn step_progress(step: u8) -> f32 {
    f32::from(step.min(PROGRESS_STEPS)) / f32::from(PROGRESS_STEPS)
}

/// マスの枠の種類（色の優先順位は文字の盤面と同じく，勝ちの点滅 > ヒント > 選択 > 通常）．
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CellEdge {
    Normal,
    Selected,
    Hinted,
    Winning,
}

impl CellEdge {
    fn color(self) -> Rgb {
        match self {
            Self::Normal => CELL_EDGE,
            Self::Selected => ACCENT,
            Self::Hinted => X_COLOR,
            Self::Winning => DANGER,
        }
    }
}

/// マスの中身．
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CellContent {
    /// 空きマス．評価を出しているときは `evaluation` を持つ．
    Empty { evaluation: Option<Evaluation> },
    /// 置かれているマーク．`step` は置くアニメーションの進み（量子化済み）．
    Mark { mark: Mark, step: u8 },
    /// 番号も評価も描かない空きマス（結果画面の縮図）．
    Blank,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CellScene {
    pub edge: CellEdge,
    pub content: CellContent,
}

/// 盤面の画像を決めるすべての状態．キャッシュ鍵にもなる．
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoardScene {
    pub cells: [CellScene; 9],
    pub winning: Option<[usize; 3]>,
}

impl BoardScene {
    /// 今の App の状態から盤面の画像の状態を作る．文字描画（`draw_cell`）と同じ条件を使う．
    pub fn from_app(app: &App) -> Self {
        let evaluations = app.show_evaluation.then(|| solve(&app.game));
        let winning = match app.game.outcome() {
            Some(Outcome::Win { line, .. }) => Some(line),
            _ => None,
        };
        let cells = std::array::from_fn(|cell| {
            let flags = super::cell_flags(app, cell, winning, false);
            let edge = if flags.winning {
                CellEdge::Winning
            } else if flags.hinted {
                CellEdge::Hinted
            } else if flags.selected {
                CellEdge::Selected
            } else {
                CellEdge::Normal
            };
            let content = if let Some(mark) = app.game.board[cell] {
                let progress = app
                    .placement
                    .as_ref()
                    .filter(|placement| placement.cell == cell)
                    .map_or(1.0, crate::app::Placement::progress);
                CellContent::Mark {
                    mark,
                    step: quantize_progress(progress),
                }
            } else {
                CellContent::Empty {
                    evaluation: evaluations.and_then(|items| items[cell]),
                }
            };
            CellScene { edge, content }
        });
        Self { cells, winning }
    }

    /// 結果画面の縮図の状態: 最終盤面のマークと勝ちの線だけを持つ（選択枠・マス番号・評価は描かない）．
    pub fn final_position(game: &Game) -> Self {
        let winning = match game.outcome() {
            Some(Outcome::Win { line, .. }) => Some(line),
            _ => None,
        };
        let cells = std::array::from_fn(|cell| CellScene {
            edge: if winning.is_some_and(|line| line.contains(&cell)) {
                CellEdge::Winning
            } else {
                CellEdge::Normal
            },
            content: match game.board[cell] {
                Some(mark) => CellContent::Mark { mark, step: PROGRESS_STEPS },
                None => CellContent::Blank,
            },
        });
        Self { cells, winning }
    }

    /// アニメーションの途中か．
    pub fn animating(&self) -> bool {
        self.cells.iter().any(|cell| match cell.content {
            CellContent::Mark { step, .. } => step < PROGRESS_STEPS,
            CellContent::Empty { .. } | CellContent::Blank => false,
        })
    }
}

/// 画像のキャッシュ鍵．
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoardImageKey {
    pub scene: BoardScene,
    pub cell_pixels: CellPixels,
}

pub fn board_image_key(scene: &BoardScene, cell_pixels: CellPixels) -> BoardImageKey {
    BoardImageKey { scene: *scene, cell_pixels }
}

/// 評価の輪の色（文字描画の `evaluation_label` と同じ色）．
pub fn evaluation_color(evaluation: Evaluation) -> Rgb {
    match evaluation {
        Evaluation::Win(_) => X_COLOR,
        Evaluation::Draw => PURPLE,
        Evaluation::Loss(_) => DANGER,
    }
}

/// マス 1 つの画素上の位置．
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellGeometry {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    /// 角丸の四角の内側の一辺（短い方）．
    pub inner: f32,
    pub inset: f32,
}

impl CellGeometry {
    pub fn new(cell: usize, cell_pixels: CellPixels) -> Self {
        let cw = f32::from(cell_pixels.width);
        let ch = f32::from(cell_pixels.height);
        let col = (cell % 3) as f32;
        let row = (cell / 3) as f32;
        let left = col * f32::from(CELL_STRIDE_X) * cw;
        let top = row * f32::from(CELL_ROWS) * ch;
        let width = f32::from(CELL_COLUMNS) * cw;
        let height = f32::from(CELL_ROWS) * ch;
        Self::from_box(left, top, width, height)
    }

    /// 盤面全体を `scale` 倍して `(x, y)` に置いたときのマス（結果画面の縮図）．
    pub fn scaled(cell: usize, cell_pixels: CellPixels, scale: f32, x: f32, y: f32) -> Self {
        let full = Self::new(cell, cell_pixels);
        Self::from_box(x + full.left * scale, y + full.top * scale, full.width * scale, full.height * scale)
    }

    /// マスの箱（画素）からマスを作る．
    fn from_box(left: f32, top: f32, width: f32, height: f32) -> Self {
        let inset = (width.min(height) * 0.04).max(1.0);
        Self {
            left,
            top,
            width,
            height,
            inner: (width.min(height) - inset * 2.0).max(1.0),
            inset,
        }
    }

    /// 同じマスを，マスの箱の左上を原点にして表したもの（部品画像用）．
    pub fn local(&self) -> Self {
        Self {
            left: 0.0,
            top: 0.0,
            ..*self
        }
    }

    pub fn center(&self) -> (f32, f32) {
        (self.left + self.width / 2.0, self.top + self.height / 2.0)
    }

    /// X/O の半径（中心から端まで）．
    pub fn mark_half(&self) -> f32 {
        self.inner * 0.3
    }

    pub fn mark_width(&self) -> f32 {
        (self.inner * 0.11).max(2.0)
    }

    /// 評価の輪の半径．
    pub fn evaluation_radius(&self) -> f32 {
        self.inner * 0.3
    }

    pub fn evaluation_width(&self) -> f32 {
        (self.inner * 0.05).max(2.0)
    }
}

/// 盤面の画像の大きさ（画素）．
pub fn board_pixel_size(cell_pixels: CellPixels) -> (u32, u32) {
    (
        u32::from(BOARD_COLUMNS) * u32::from(cell_pixels.width),
        u32::from(BOARD_ROWS) * u32::from(cell_pixels.height),
    )
}

/// 盤面全体を 1 枚の画像に描く．大きさは «セル数 × 1 セルの画素数» にぴったり合う．
///
/// 部品画像のキャッシュを持たない版．結果は [`BoardRenderer::render`] と同じ画素になる．
pub fn render_board(scene: &BoardScene, cell_pixels: CellPixels) -> Pixmap {
    BoardRenderer::new().render(scene, cell_pixels)
}

/// マスごとの部品画像のキャッシュ鍵．
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct TileKey {
    index: u8,
    cell: CellScene,
    cell_pixels: CellPixels,
}

/// 同時に持っておく部品画像の数の上限．
const TILE_LIMIT: usize = 256;

/// マスごとの部品画像をキャッシュして盤面を合成する（設計書 §5.2）．
///
/// 盤面 1 枚を毎回すべて描くと release で 2 ms を超えたため，マス 1 つを部品画像として描いて使い回し，
/// 盤面は部品画像の転写と勝ちの線だけで作る．部品画像は整数画素の位置に置くので，直接描いた場合と同じ画素になる．
#[derive(Default)]
pub struct BoardRenderer {
    tiles: HashMap<TileKey, Pixmap>,
    tile_builds: usize,
}

impl BoardRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    /// これまでに描いた部品画像の数．
    pub fn tile_build_count(&self) -> usize {
        self.tile_builds
    }

    pub fn clear(&mut self) {
        self.tiles.clear();
    }

    /// 盤面全体を 1 枚の画像に描く．
    pub fn render(&mut self, scene: &BoardScene, cell_pixels: CellPixels) -> Pixmap {
        let (width, height) = board_pixel_size(cell_pixels);
        let mut pixmap = Pixmap::new(width.max(1), height.max(1)).expect("nonzero board dimensions");
        pixmap.fill(color(BG, 255));
        for (index, cell) in scene.cells.iter().enumerate() {
            let key = TileKey {
                index: index as u8,
                cell: *cell,
                cell_pixels,
            };
            if !self.tiles.contains_key(&key) {
                if self.tiles.len() >= TILE_LIMIT {
                    self.tiles.clear();
                }
                self.tiles.insert(key, render_tile(index, cell, cell_pixels));
                self.tile_builds += 1;
            }
            let geometry = CellGeometry::new(index, cell_pixels);
            blit(&mut pixmap, &self.tiles[&key], geometry.left as u32, geometry.top as u32);
        }
        draw_winning_line(&mut pixmap, scene, |cell| CellGeometry::new(cell, cell_pixels));
        pixmap
    }
}

/// 盤面全体を縮小して `columns` × `rows` セルの画像に描く（結果画面の縮図）．
///
/// 大きさは «セル数 × 1 セルの画素数» にぴったり合わせ，盤面は縦横比を保って中央に置く．
/// 部品画像は使わず，[`render_board`] と同じ描き方（`draw_cell` と勝ちの線）をマスの大きさだけ変えて使う．
pub fn render_board_scaled(scene: &BoardScene, cell_pixels: CellPixels, columns: u16, rows: u16) -> Pixmap {
    let width = u32::from(columns) * u32::from(cell_pixels.width);
    let height = u32::from(rows) * u32::from(cell_pixels.height);
    let mut pixmap = Pixmap::new(width.max(1), height.max(1)).expect("nonzero scaled board dimensions");
    pixmap.fill(color(BG, 255));
    let (full_width, full_height) = board_pixel_size(cell_pixels);
    let scale = (width as f32 / full_width.max(1) as f32).min(height as f32 / full_height.max(1) as f32);
    let x = ((width as f32 - full_width as f32 * scale) / 2.0).floor();
    let y = ((height as f32 - full_height as f32 * scale) / 2.0).floor();
    let geometry = |cell: usize| CellGeometry::scaled(cell, cell_pixels, scale, x, y);
    for (index, cell) in scene.cells.iter().enumerate() {
        draw_cell(&mut pixmap, geometry(index), index, cell);
    }
    draw_winning_line(&mut pixmap, scene, geometry);
    pixmap
}

/// マス 1 つの部品画像（マスの箱の大きさ）を描く．
fn render_tile(index: usize, cell: &CellScene, cell_pixels: CellPixels) -> Pixmap {
    let geometry = CellGeometry::new(index, cell_pixels).local();
    let mut tile = Pixmap::new((geometry.width as u32).max(1), (geometry.height as u32).max(1)).expect("nonzero tile dimensions");
    tile.fill(color(BG, 255));
    draw_cell(&mut tile, geometry, index, cell);
    tile
}

/// 不透明な部品画像を `(x, y)` にそのまま写す．
fn blit(target: &mut Pixmap, tile: &Pixmap, x: u32, y: u32) {
    let target_width = target.width();
    let target_height = target.height();
    if x >= target_width || y >= target_height {
        return;
    }
    let columns = tile.width().min(target_width - x) as usize;
    let rows = tile.height().min(target_height - y);
    let tile_stride = tile.width() as usize * 4;
    let target_stride = target_width as usize * 4;
    let source = tile.data();
    let destination = target.data_mut();
    for row in 0..rows as usize {
        let from = row * tile_stride;
        let to = (y as usize + row) * target_stride + x as usize * 4;
        destination[to..to + columns * 4].copy_from_slice(&source[from..from + columns * 4]);
    }
}

fn draw_winning_line(pixmap: &mut Pixmap, scene: &BoardScene, geometry: impl Fn(usize) -> CellGeometry) {
    if let Some(line) = scene.winning {
        let first = geometry(line[0]);
        let last = geometry(line[2]);
        let (x0, y0) = first.center();
        let (x1, y1) = last.center();
        let (dx, dy) = (x1 - x0, y1 - y0);
        let length = (dx * dx + dy * dy).sqrt().max(1.0);
        let extend = first.mark_half() * 0.8;
        let (ex, ey) = (dx / length * extend, dy / length * extend);
        stroke_segments(
            pixmap,
            &[((x0 - ex, y0 - ey), (x1 + ex, y1 + ey))],
            DANGER,
            255,
            (first.inner * 0.08).max(3.0),
        );
    }
}

fn draw_cell(pixmap: &mut Pixmap, geometry: CellGeometry, index: usize, cell: &CellScene) {
    let CellGeometry {
        left,
        top,
        width,
        height,
        inner,
        inset,
    } = geometry;
    let edge_width = if cell.edge == CellEdge::Normal {
        (inner * 0.02).max(1.0)
    } else {
        (inner * 0.045).max(2.0)
    };
    let half_edge = edge_width / 2.0;
    if let Some(path) = round_rect(
        left + inset + half_edge,
        top + inset + half_edge,
        width - inset * 2.0 - edge_width,
        height - inset * 2.0 - edge_width,
        inner * 0.12,
    ) {
        let mut paint = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        paint.set_color(color(CELL_BG, 255));
        pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        paint.set_color(color(cell.edge.color(), 255));
        pixmap.stroke_path(
            &path,
            &paint,
            &Stroke {
                width: edge_width,
                line_join: LineJoin::Round,
                ..Stroke::default()
            },
            Transform::identity(),
            None,
        );
    }

    let (cx, cy) = geometry.center();
    match cell.content {
        CellContent::Mark { mark, step } => {
            draw_mark(pixmap, &geometry, mark, step_progress(step), mark_color(mark));
        }
        CellContent::Blank => {}
        CellContent::Empty { evaluation } => {
            draw_cell_number(pixmap, &geometry, index);
            if let Some(evaluation) = evaluation {
                let tint = evaluation_color(evaluation);
                stroke_circle(pixmap, cx, cy, geometry.evaluation_radius(), tint, 255, geometry.evaluation_width());
                let turns = match evaluation {
                    Evaluation::Win(turns) | Evaluation::Loss(turns) => Some(turns),
                    Evaluation::Draw => None,
                };
                if let Some(turns) = turns {
                    let text = turns.to_string();
                    let digit_height = inner * 0.24;
                    draw_text_centered(
                        pixmap,
                        &text,
                        cx,
                        cy,
                        TextStyle {
                            height: digit_height,
                            width: (inner * 0.045).max(1.5),
                            color: tint,
                            alpha: 255,
                        },
                    );
                }
            }
        }
    }
}

fn draw_cell_number(pixmap: &mut Pixmap, geometry: &CellGeometry, index: usize) {
    let height = (geometry.inner * 0.16).max(4.0);
    let pad = geometry.inset + geometry.inner * 0.09;
    draw_text(
        pixmap,
        &(index + 1).to_string(),
        geometry.left + pad,
        geometry.top + pad,
        TextStyle {
            height,
            width: (geometry.inner * 0.025).max(1.0),
            color: DIM,
            alpha: 255,
        },
    );
}

/// X/O を描く．`progress` は線の伸び（0〜1）．X は 1 画目 → 2 画目，O は 12 時から時計回りに伸びる．
fn draw_mark(pixmap: &mut Pixmap, geometry: &CellGeometry, mark: Mark, progress: f32, tint: Rgb) {
    if progress <= 0.0 {
        return;
    }
    let alpha = 255;
    let (cx, cy) = geometry.center();
    let half = geometry.mark_half();
    let width = geometry.mark_width();
    match mark {
        Mark::X => {
            let first = (progress * 2.0).min(1.0);
            let second = (progress * 2.0 - 1.0).clamp(0.0, 1.0);
            let mut segments = Vec::with_capacity(2);
            let a0 = (cx - half, cy - half);
            segments.push((a0, (a0.0 + 2.0 * half * first, a0.1 + 2.0 * half * first)));
            if second > 0.0 {
                let b0 = (cx + half, cy - half);
                segments.push((b0, (b0.0 - 2.0 * half * second, b0.1 + 2.0 * half * second)));
            }
            stroke_segments(pixmap, &segments, tint, alpha, width);
        }
        Mark::O => {
            if progress >= 1.0 {
                stroke_circle(pixmap, cx, cy, half, tint, alpha, width);
            } else {
                stroke_arc(pixmap, cx, cy, half, 270.0, 360.0 * progress, tint, alpha, width);
            }
        }
    }
}

pub(super) fn color(rgb: Rgb, alpha: u8) -> Color {
    Color::from_rgba8(rgb.0, rgb.1, rgb.2, alpha)
}

fn line_paint(rgb: Rgb, alpha: u8) -> Paint<'static> {
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    paint.set_color(color(rgb, alpha));
    paint
}

fn round_stroke(width: f32) -> Stroke {
    Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

/// 線分（始点と終点）．
type Segment = ((f32, f32), (f32, f32));

fn stroke_segments(pixmap: &mut Pixmap, segments: &[Segment], tint: Rgb, alpha: u8, width: f32) {
    let mut builder = PathBuilder::new();
    for &((x0, y0), (x1, y1)) in segments {
        builder.move_to(x0, y0);
        builder.line_to(x1, y1);
    }
    if let Some(path) = builder.finish() {
        pixmap.stroke_path(&path, &line_paint(tint, alpha), &round_stroke(width), Transform::identity(), None);
    }
}

fn stroke_circle(pixmap: &mut Pixmap, cx: f32, cy: f32, radius: f32, tint: Rgb, alpha: u8, width: f32) {
    if let Some(path) = PathBuilder::from_circle(cx, cy, radius.max(0.5)) {
        pixmap.stroke_path(&path, &line_paint(tint, alpha), &round_stroke(width), Transform::identity(), None);
    }
}

/// 時計回りの円弧（角度は度．0° が右，90° が下）．
#[allow(clippy::too_many_arguments)]
fn stroke_arc(pixmap: &mut Pixmap, cx: f32, cy: f32, radius: f32, start: f32, sweep: f32, tint: Rgb, alpha: u8, width: f32) {
    if sweep <= 0.0 {
        return;
    }
    let segments = ((sweep / 360.0) * 64.0).ceil().max(2.0) as usize;
    let mut builder = PathBuilder::new();
    for index in 0..=segments {
        let angle = (start + sweep * index as f32 / segments as f32).to_radians();
        let (x, y) = (cx + radius * angle.cos(), cy + radius * angle.sin());
        if index == 0 {
            builder.move_to(x, y);
        } else {
            builder.line_to(x, y);
        }
    }
    if let Some(path) = builder.finish() {
        pixmap.stroke_path(&path, &line_paint(tint, alpha), &round_stroke(width), Transform::identity(), None);
    }
}

fn round_rect(x: f32, y: f32, width: f32, height: f32, radius: f32) -> Option<Path> {
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let radius = radius.min(width / 2.0).min(height / 2.0).max(0.0);
    if radius <= 0.0 {
        return Some(PathBuilder::from_rect(Rect::from_xywh(x, y, width, height)?));
    }
    // 円弧を 3 次ベジェで近似する係数．
    const K: f32 = 0.552_284_8;
    let c = radius * K;
    let (right, bottom) = (x + width, y + height);
    let mut builder = PathBuilder::new();
    builder.move_to(x + radius, y);
    builder.line_to(right - radius, y);
    builder.cubic_to(right - radius + c, y, right, y + radius - c, right, y + radius);
    builder.line_to(right, bottom - radius);
    builder.cubic_to(right, bottom - radius + c, right - radius + c, bottom, right - radius, bottom);
    builder.line_to(x + radius, bottom);
    builder.cubic_to(x + radius - c, bottom, x, bottom - radius + c, x, bottom - radius);
    builder.line_to(x, y + radius);
    builder.cubic_to(x, y + radius - c, x + radius - c, y, x + radius, y);
    builder.close();
    builder.finish()
}

/// Pixmap を `image` の RGBA 画像にする（背景を不透明に塗っているので，乗算済みの値がそのまま使える）．
pub fn pixmap_to_image(pixmap: Pixmap) -> RgbaImage {
    let (width, height) = (pixmap.width(), pixmap.height());
    RgbaImage::from_raw(width, height, pixmap.take()).expect("pixmap buffer matches its dimensions")
}

/// 盤面の画像と protocol のキャッシュ．
pub struct BoardImageCache {
    signature: Option<(GraphicsMode, CellPixels)>,
    picker: Option<Picker>,
    entries: HashMap<BoardImageKey, Protocol>,
    renderer: BoardRenderer,
    builds: usize,
}

impl Default for BoardImageCache {
    fn default() -> Self {
        Self::new()
    }
}

impl BoardImageCache {
    pub fn new() -> Self {
        Self {
            signature: None,
            picker: None,
            entries: HashMap::new(),
            renderer: BoardRenderer::new(),
            builds: 0,
        }
    }

    /// これまでに画像と protocol を作った回数．
    pub fn build_count(&self) -> usize {
        self.builds
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.signature = None;
        self.picker = None;
        self.entries.clear();
        self.renderer.clear();
    }

    /// 盤面の protocol を返す．同じ鍵の protocol があれば作り直さない．
    pub fn protocol(&mut self, detection: &GraphicsDetection, scene: &BoardScene) -> Option<&Protocol> {
        let cell_pixels = detection.cell_pixels?;
        if detection.mode == GraphicsMode::Off {
            return None;
        }
        let signature = (detection.mode, cell_pixels);
        if self.signature != Some(signature) {
            self.entries.clear();
            self.renderer.clear();
            self.picker = detection.picker();
            self.signature = Some(signature);
        }
        let key = board_image_key(scene, cell_pixels);
        if !self.entries.contains_key(&key) {
            if self.entries.len() >= CACHE_LIMIT {
                self.entries.clear();
            }
            let image = DynamicImage::ImageRgba8(pixmap_to_image(self.renderer.render(scene, cell_pixels)));
            let protocol = self
                .picker
                .as_ref()?
                .new_protocol(image, Size::new(BOARD_COLUMNS, BOARD_ROWS), Resize::Fit(None))
                .ok()?;
            self.builds += 1;
            self.entries.insert(key, protocol);
        }
        self.entries.get(&key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::game::{Game, Side};
    use crate::i18n::Lang;
    use std::time::Instant;

    const CELL: CellPixels = CellPixels::new(9, 20);

    fn pixel(pixmap: &Pixmap, x: f32, y: f32) -> Rgb {
        let pixel = pixmap.pixel(x.round() as u32, y.round() as u32).expect("pixel inside the image");
        (pixel.red(), pixel.green(), pixel.blue())
    }

    fn empty_scene() -> BoardScene {
        BoardScene {
            cells: [CellScene {
                edge: CellEdge::Normal,
                content: CellContent::Empty { evaluation: None },
            }; 9],
            winning: None,
        }
    }

    fn placed(mark: Mark) -> CellScene {
        CellScene {
            edge: CellEdge::Normal,
            content: CellContent::Mark { mark, step: PROGRESS_STEPS },
        }
    }

    /// マスの中心から半径 `radius` の範囲にある画素．
    fn pixels_near(pixmap: &Pixmap, geometry: &CellGeometry, radius: f32) -> Vec<Rgb> {
        let (cx, cy) = geometry.center();
        let mut result = Vec::new();
        let r = radius.ceil() as i32;
        for dy in -r..=r {
            for dx in -r..=r {
                if ((dx * dx + dy * dy) as f32).sqrt() <= radius {
                    result.push(pixel(pixmap, cx + dx as f32, cy + dy as f32));
                }
            }
        }
        result
    }

    #[test]
    fn board_geometry_matches_the_text_board() {
        assert_eq!(BOARD_COLUMNS, CELL_STRIDE_X * 2 + CELL_COLUMNS);
        assert_eq!(BOARD_ROWS, CELL_ROWS * 3);
    }

    #[test]
    fn image_size_is_cells_times_cell_pixels() {
        for cell in [
            CellPixels::new(9, 20),
            CellPixels::new(8, 16),
            CellPixels::new(10, 21),
            CellPixels::new(7, 15),
        ] {
            let pixmap = render_board(&empty_scene(), cell);
            assert_eq!(pixmap.width(), 35 * u32::from(cell.width), "{cell:?}");
            assert_eq!(pixmap.height(), 15 * u32::from(cell.height), "{cell:?}");
            let image = pixmap_to_image(pixmap);
            assert_eq!(image.dimensions(), board_pixel_size(cell));
        }
    }

    #[test]
    fn x_and_o_cells_have_their_colour_near_the_centre_and_empty_cells_do_not() {
        let mut scene = empty_scene();
        scene.cells[0] = placed(Mark::X);
        scene.cells[4] = placed(Mark::O);
        let pixmap = render_board(&scene, CELL);

        let x = CellGeometry::new(0, CELL);
        assert!(pixels_near(&pixmap, &x, 3.0).contains(&X_COLOR), "X centre lacks X colour");

        let o = CellGeometry::new(4, CELL);
        let (cx, cy) = o.center();
        assert_eq!(pixel(&pixmap, cx + o.mark_half(), cy), super::super::O_COLOR, "O ring lacks O colour");
        assert_eq!(pixel(&pixmap, cx, cy - o.mark_half()), super::super::O_COLOR, "O ring lacks O colour");

        for empty in [1, 2, 3, 5, 6, 7, 8] {
            let geometry = CellGeometry::new(empty, CELL);
            let near = pixels_near(&pixmap, &geometry, geometry.mark_half() + geometry.mark_width());
            assert!(
                !near.contains(&X_COLOR) && !near.contains(&super::super::O_COLOR),
                "empty cell {empty} has a mark colour"
            );
        }
    }

    #[test]
    fn winning_line_passes_through_the_three_centres() {
        for line in [[0, 1, 2], [3, 4, 5], [0, 3, 6], [2, 5, 8], [0, 4, 8], [2, 4, 6]] {
            let mut scene = empty_scene();
            for &cell in &line {
                scene.cells[cell] = CellScene {
                    edge: CellEdge::Winning,
                    content: CellContent::Mark {
                        mark: Mark::X,
                        step: PROGRESS_STEPS,
                    },
                };
            }
            scene.winning = Some(line);
            let pixmap = render_board(&scene, CELL);
            for &cell in &line {
                let (cx, cy) = CellGeometry::new(cell, CELL).center();
                assert_eq!(pixel(&pixmap, cx, cy), DANGER, "line {line:?} misses centre of {cell}");
            }
        }
    }

    #[test]
    fn evaluation_rings_differ_by_evaluation() {
        let mut scene = empty_scene();
        scene.cells[0].content = CellContent::Empty {
            evaluation: Some(Evaluation::Win(3)),
        };
        scene.cells[1].content = CellContent::Empty {
            evaluation: Some(Evaluation::Draw),
        };
        scene.cells[2].content = CellContent::Empty {
            evaluation: Some(Evaluation::Loss(4)),
        };
        let pixmap = render_board(&scene, CELL);
        let ring = |cell: usize| {
            let geometry = CellGeometry::new(cell, CELL);
            let (cx, cy) = geometry.center();
            pixel(&pixmap, cx, cy + geometry.evaluation_radius())
        };
        let colours = [ring(0), ring(1), ring(2)];
        assert_eq!(colours, [X_COLOR, PURPLE, DANGER]);
        // 引き分けは輪だけで数字を描かない．
        let draw = CellGeometry::new(1, CELL);
        let inside = pixels_near(&pixmap, &draw, draw.evaluation_radius() * 0.6);
        assert!(!inside.contains(&PURPLE), "draw ring has a number inside");
        let win = CellGeometry::new(0, CELL);
        let inside = pixels_near(&pixmap, &win, win.evaluation_radius() * 0.6);
        assert!(inside.contains(&X_COLOR), "win ring lacks the move count");
    }

    #[test]
    fn animation_progress_changes_pixels_and_cache_key() {
        for mark in [Mark::X, Mark::O] {
            let mut start = empty_scene();
            start.cells[4].content = CellContent::Mark { mark, step: 0 };
            let mut middle = start;
            middle.cells[4].content = CellContent::Mark {
                mark,
                step: PROGRESS_STEPS / 2,
            };
            let mut end = start;
            end.cells[4].content = CellContent::Mark { mark, step: PROGRESS_STEPS };
            let start_pixels = render_board(&start, CELL);
            let middle_pixels = render_board(&middle, CELL);
            let end_pixels = render_board(&end, CELL);
            assert!(start_pixels.data() != end_pixels.data(), "{mark:?}: progress 0 and 1 look the same");
            assert!(middle_pixels.data() != end_pixels.data(), "{mark:?}: progress 1/2 and 1 look the same");
            assert!(start_pixels.data() != middle_pixels.data(), "{mark:?}: progress 0 and 1/2 look the same");
            assert_ne!(board_image_key(&start, CELL), board_image_key(&end, CELL));
            assert_eq!(board_image_key(&end, CELL), board_image_key(&end.clone(), CELL));
            assert_ne!(board_image_key(&end, CELL), board_image_key(&end, CellPixels::new(8, 16)));
            assert!(start.animating());
            assert!(!end.animating());
        }
    }

    #[test]
    fn x_draws_its_first_stroke_before_the_second_and_o_starts_at_twelve() {
        let geometry = CellGeometry::new(4, CELL);
        let (cx, cy) = geometry.center();
        let half = geometry.mark_half();
        let quarter = PROGRESS_STEPS / 4;

        // X: 半分まで進むと 1 画目（左上 → 右下）だけ．右上の端はまだ無い．
        let mut x = empty_scene();
        x.cells[4].content = CellContent::Mark {
            mark: Mark::X,
            step: PROGRESS_STEPS / 2,
        };
        let pixmap = render_board(&x, CELL);
        assert_eq!(pixel(&pixmap, cx - half * 0.7, cy - half * 0.7), X_COLOR, "first stroke");
        assert_ne!(pixel(&pixmap, cx + half * 0.7, cy - half * 0.7), X_COLOR, "second stroke is too early");

        // O: 4 分の 1 ほど進むと 12 時から 3 時の側にあり，9 時の側にはまだ無い．
        let mut o = empty_scene();
        o.cells[4].content = CellContent::Mark {
            mark: Mark::O,
            step: quarter + 1,
        };
        let pixmap = render_board(&o, CELL);
        let at = |degree: f32| {
            let angle = degree.to_radians();
            pixel(&pixmap, cx + half * angle.cos(), cy + half * angle.sin())
        };
        assert_eq!(at(300.0), super::super::O_COLOR, "O starts at twelve and runs clockwise");
        assert_ne!(at(200.0), super::super::O_COLOR, "O ran anticlockwise");
    }

    #[test]
    fn progress_is_quantized_to_at_most_thirty_steps_per_second() {
        const { assert!(PROGRESS_STEPS >= 2) };
        let per_second = f32::from(PROGRESS_STEPS) / PLACEMENT_ANIM.as_secs_f32();
        assert!(per_second <= 30.0, "{per_second} rebuilds per second");
        assert_eq!(quantize_progress(0.0), 0);
        assert_eq!(quantize_progress(1.0), PROGRESS_STEPS);
        assert_eq!(quantize_progress(2.0), PROGRESS_STEPS);
    }

    #[test]
    fn scene_from_app_matches_text_rules() {
        let mut app = App::with_lang(Lang::En);
        app.start();
        app.game = Game::new(Side::Human);
        for cell in [0, 3, 1, 4] {
            app.game.apply(cell).unwrap();
        }
        let scene = BoardScene::from_app(&app);
        assert_eq!(
            scene.cells[0].content,
            CellContent::Mark {
                mark: app.game.board[0].unwrap(),
                step: PROGRESS_STEPS,
            }
        );
        assert_eq!(scene.cells[2].content, CellContent::Empty { evaluation: None });
        assert_eq!(scene, BoardScene::from_app(&app), "same state gives the same scene");

        app.show_evaluation = true;
        let evaluations = solve(&app.game);
        let scene = BoardScene::from_app(&app);
        for (cell, evaluation) in evaluations.into_iter().enumerate() {
            if app.game.board[cell].is_none() {
                assert_eq!(scene.cells[cell].content, CellContent::Empty { evaluation });
            }
        }
    }

    #[test]
    fn cache_without_images_returns_nothing() {
        let mut cache = BoardImageCache::new();
        assert!(cache.protocol(&GraphicsDetection::default(), &empty_scene()).is_none());
        assert_eq!(cache.build_count(), 0);
        assert!(cache.is_empty());
    }

    #[test]
    fn tile_cache_gives_the_same_pixels_and_redraws_only_changed_cells() {
        let mut scene = empty_scene();
        scene.cells[0] = placed(Mark::X);
        scene.cells[4] = placed(Mark::O);
        scene.cells[2].content = CellContent::Empty {
            evaluation: Some(Evaluation::Win(5)),
        };
        scene.winning = Some([0, 4, 8]);
        for cell in [CELL, CellPixels::new(8, 16), CellPixels::new(11, 23)] {
            let mut renderer = BoardRenderer::new();
            let first = renderer.render(&scene, cell);
            assert_eq!(renderer.tile_build_count(), 9);
            let again = renderer.render(&scene, cell);
            assert_eq!(renderer.tile_build_count(), 9, "unchanged cells were redrawn");
            assert!(first.data() == again.data());

            let mut moved = scene;
            moved.cells[1].edge = CellEdge::Selected;
            let direct = render_board(&moved, cell);
            let cached = renderer.render(&moved, cell);
            assert_eq!(renderer.tile_build_count(), 10, "only the changed cell is redrawn");
            assert!(direct.data() == cached.data(), "{cell:?}");
        }
    }

    /// 盤面の画像を PNG に書き出す（目で確かめる用）．`UI_IMAGE_PNG_DIR` に出力先のディレクトリを渡す．
    #[test]
    #[ignore]
    fn board_image_png_export() {
        let Some(dir) = std::env::var_os("UI_IMAGE_PNG_DIR") else {
            println!("UI_IMAGE_PNG_DIR is not set; nothing written");
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut placing = empty_scene();
        placing.cells[0] = placed(Mark::X);
        placing.cells[4] = placed(Mark::O);
        placing.cells[8].content = CellContent::Mark {
            mark: Mark::X,
            step: PROGRESS_STEPS * 2 / 3,
        };
        placing.cells[2].content = CellContent::Mark {
            mark: Mark::O,
            step: PROGRESS_STEPS / 2,
        };
        placing.cells[5].edge = CellEdge::Selected;
        placing.cells[7].edge = CellEdge::Hinted;

        let mut evaluation = empty_scene();
        evaluation.cells[0] = placed(Mark::X);
        evaluation.cells[4] = placed(Mark::O);
        evaluation.cells[1] = placed(Mark::X);
        evaluation.cells[3].edge = CellEdge::Selected;
        for (cell, value) in [
            (2, Evaluation::Loss(4)),
            (3, Evaluation::Draw),
            (5, Evaluation::Loss(2)),
            (6, Evaluation::Win(3)),
            (7, Evaluation::Win(5)),
            (8, Evaluation::Loss(4)),
        ] {
            evaluation.cells[cell].content = CellContent::Empty { evaluation: Some(value) };
        }

        let mut win = empty_scene();
        for cell in [0, 1, 2] {
            win.cells[cell] = CellScene {
                edge: CellEdge::Winning,
                content: CellContent::Mark {
                    mark: Mark::X,
                    step: PROGRESS_STEPS,
                },
            };
        }
        win.cells[3] = placed(Mark::O);
        win.cells[4] = placed(Mark::O);
        win.winning = Some([0, 1, 2]);

        for (name, scene) in [("placing", placing), ("evaluation", evaluation), ("win", win)] {
            let path = dir.join(format!("board_{name}_9x20.png"));
            pixmap_to_image(render_board(&scene, CELL)).save(&path).unwrap();
            println!("wrote {}", path.display());
        }
    }

    #[test]
    #[ignore]
    fn board_image_render_time() {
        let mut scene = empty_scene();
        scene.cells[0] = placed(Mark::X);
        scene.cells[1] = placed(Mark::O);
        scene.cells[4] = placed(Mark::X);
        scene.cells[5] = placed(Mark::O);
        scene.cells[3].edge = CellEdge::Selected;
        for (cell, evaluation) in [(2, Evaluation::Win(3)), (6, Evaluation::Loss(4)), (7, Evaluation::Draw)] {
            scene.cells[cell].content = CellContent::Empty {
                evaluation: Some(evaluation),
            };
        }
        scene.cells[8].content = CellContent::Mark { mark: Mark::O, step: 5 };
        let runs = 300_u32;

        // 部品画像のキャッシュなし（毎回 9 マスすべてを描く）．参考値．
        for _ in 0..20 {
            std::hint::black_box(render_board(&scene, CELL));
        }
        let started = Instant::now();
        for _ in 0..runs {
            std::hint::black_box(pixmap_to_image(render_board(std::hint::black_box(&scene), CELL)));
        }
        let uncached = started.elapsed() / runs;

        // 部品画像のキャッシュあり．置くアニメーション中と同じく，毎回 1 マスの進み具合が変わる．
        let mut renderer = BoardRenderer::new();
        let frames: Vec<BoardScene> = (0..=PROGRESS_STEPS)
            .map(|step| {
                let mut frame = scene;
                frame.cells[8].content = CellContent::Mark { mark: Mark::O, step };
                frame
            })
            .collect();
        renderer.render(&scene, CELL);
        let started = Instant::now();
        for run in 0..runs {
            if (run as usize).is_multiple_of(frames.len()) {
                // 毎周，部品画像を捨てて «変わった 1 マスを描く» 状況を保つ．
                renderer.clear();
                renderer.render(&scene, CELL);
            }
            let frame = &frames[run as usize % frames.len()];
            std::hint::black_box(pixmap_to_image(renderer.render(std::hint::black_box(frame), CELL)));
        }
        let animating = started.elapsed() / runs;

        let started = Instant::now();
        for _ in 0..runs {
            std::hint::black_box(pixmap_to_image(renderer.render(std::hint::black_box(&scene), CELL)));
        }
        let unchanged = started.elapsed() / runs;

        println!("board image 35x15 cells at 9x20 px ({runs} runs each):");
        println!("  without tile cache (all 9 cells drawn): {uncached:?} per image");
        println!("  with tile cache, one cell changing per frame: {animating:?} per image");
        println!("  with tile cache, all tiles cached: {unchanged:?} per image");
        if !cfg!(debug_assertions) {
            assert!(animating.as_secs_f64() * 1000.0 <= 2.0, "board image took {animating:?}");
        }
    }
}
