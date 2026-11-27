//! 線画（ストローク）の内蔵フォント．
//!
//! 1 字を «単位正方形の中の折れ線と円弧» で定義し，`tiny-skia` の丸い端の線で描く．
//! 座標は左上が `(0, 0)`，右下が `(1, 1)` で，y は下向き．角度は度で，0° が右，90° が下（時計回り）．
//! 字を足すときは [`glyph`] に 1 行足す（幅が標準と違う字は [`glyph_aspect`] にも）．
//! 持っている字は数字 0〜9 と，タイトルロゴに要る英大文字 F・I・O・T・C・A・E．

use tiny_skia::{Color, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

/// 1 字を作る線 1 本．
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GlyphStroke {
    /// 点を順に結ぶ折れ線．
    Polyline(&'static [(f32, f32)]),
    /// 中心 `center`，半径 `radius` の円弧．`start` から `sweep` 度だけ時計回りに進む．
    Arc {
        center: (f32, f32),
        radius: f32,
        start: f32,
        sweep: f32,
    },
}

use GlyphStroke::{Arc, Polyline};

/// 字形の幅（高さを 1 としたとき）．
pub const GLYPH_ASPECT: f32 = 0.56;
/// 字送り（高さを 1 としたとき）．
pub const GLYPH_ADVANCE: f32 = 0.8;
/// 字と字の間の空き（高さを 1 としたとき）．字送りから字形の幅を引いたもの．
pub const GLYPH_GAP: f32 = GLYPH_ADVANCE - GLYPH_ASPECT;
/// 英大文字の O の幅（高さを 1 としたとき）．数字の 0（細長い楕円）と見分けがつくよう，ほぼ真円にする．
pub const ROUND_O_ASPECT: f32 = 0.96;

const ZERO: &[GlyphStroke] = &[Arc {
    center: (0.5, 0.5),
    radius: 0.5,
    start: 0.0,
    sweep: 360.0,
}];
const ONE: &[GlyphStroke] = &[Polyline(&[(0.2, 0.22), (0.58, 0.0), (0.58, 1.0)]), Polyline(&[(0.2, 1.0), (0.95, 1.0)])];
const TWO: &[GlyphStroke] = &[
    Arc {
        center: (0.5, 0.28),
        radius: 0.28,
        start: 180.0,
        sweep: 210.0,
    },
    Polyline(&[(0.742, 0.42), (0.0, 1.0), (1.0, 1.0)]),
];
const THREE: &[GlyphStroke] = &[
    Arc {
        center: (0.5, 0.25),
        radius: 0.25,
        start: 200.0,
        sweep: 250.0,
    },
    Arc {
        center: (0.5, 0.73),
        radius: 0.27,
        start: 270.0,
        sweep: 250.0,
    },
];
const FOUR: &[GlyphStroke] = &[Polyline(&[(0.72, 1.0), (0.72, 0.0), (0.0, 0.7), (1.0, 0.7)])];
const FIVE: &[GlyphStroke] = &[
    Polyline(&[(0.92, 0.0), (0.18, 0.0), (0.12, 0.47)]),
    Arc {
        center: (0.48, 0.67),
        radius: 0.33,
        start: 215.0,
        sweep: 280.0,
    },
];
const SIX: &[GlyphStroke] = &[
    Arc {
        center: (0.5, 0.68),
        radius: 0.32,
        start: 0.0,
        sweep: 360.0,
    },
    Polyline(&[(0.8, 0.02), (0.22, 0.5)]),
];
const SEVEN: &[GlyphStroke] = &[Polyline(&[(0.0, 0.0), (1.0, 0.0), (0.35, 1.0)])];
const EIGHT: &[GlyphStroke] = &[
    Arc {
        center: (0.5, 0.24),
        radius: 0.24,
        start: 0.0,
        sweep: 360.0,
    },
    Arc {
        center: (0.5, 0.72),
        radius: 0.28,
        start: 0.0,
        sweep: 360.0,
    },
];
const NINE: &[GlyphStroke] = &[
    Arc {
        center: (0.5, 0.32),
        radius: 0.32,
        start: 0.0,
        sweep: 360.0,
    },
    Polyline(&[(0.78, 0.5), (0.2, 0.98)]),
];

const LETTER_F: &[GlyphStroke] = &[Polyline(&[(0.95, 0.0), (0.0, 0.0), (0.0, 1.0)]), Polyline(&[(0.0, 0.48), (0.75, 0.48)])];
const LETTER_I: &[GlyphStroke] = &[
    Polyline(&[(0.5, 0.0), (0.5, 1.0)]),
    Polyline(&[(0.15, 0.0), (0.85, 0.0)]),
    Polyline(&[(0.15, 1.0), (0.85, 1.0)]),
];
/// O は箱の幅（[`ROUND_O_ASPECT`]）がほぼ高さと同じなので，同じ円でも 0 より丸く描かれる．
const LETTER_O: &[GlyphStroke] = &[Arc {
    center: (0.5, 0.5),
    radius: 0.5,
    start: 0.0,
    sweep: 360.0,
}];
const LETTER_T: &[GlyphStroke] = &[Polyline(&[(0.0, 0.0), (1.0, 0.0)]), Polyline(&[(0.5, 0.0), (0.5, 1.0)])];
const LETTER_C: &[GlyphStroke] = &[Arc {
    center: (0.5, 0.5),
    radius: 0.5,
    start: 45.0,
    sweep: 270.0,
}];
const LETTER_A: &[GlyphStroke] = &[Polyline(&[(0.0, 1.0), (0.5, 0.0), (1.0, 1.0)]), Polyline(&[(0.2, 0.62), (0.8, 0.62)])];
const LETTER_E: &[GlyphStroke] = &[
    Polyline(&[(0.95, 0.0), (0.0, 0.0), (0.0, 1.0), (0.95, 1.0)]),
    Polyline(&[(0.0, 0.5), (0.8, 0.5)]),
];

/// 字形を返す．持っていない字は `None`．
pub fn glyph(character: char) -> Option<&'static [GlyphStroke]> {
    Some(match character {
        '0' => ZERO,
        '1' => ONE,
        '2' => TWO,
        '3' => THREE,
        '4' => FOUR,
        '5' => FIVE,
        '6' => SIX,
        '7' => SEVEN,
        '8' => EIGHT,
        '9' => NINE,
        'F' => LETTER_F,
        'I' => LETTER_I,
        'O' => LETTER_O,
        'T' => LETTER_T,
        'C' => LETTER_C,
        'A' => LETTER_A,
        'E' => LETTER_E,
        _ => return None,
    })
}

/// 字形の幅（高さを 1 としたとき）．O だけ広く，それ以外（持っていない字を含む）は [`GLYPH_ASPECT`]．
pub fn glyph_aspect(character: char) -> f32 {
    match character {
        'O' => ROUND_O_ASPECT,
        _ => GLYPH_ASPECT,
    }
}

/// 文字列を描くときの大きさと色．
#[derive(Clone, Copy, Debug)]
pub struct TextStyle {
    /// 字の高さ（画素）．
    pub height: f32,
    /// 線の太さ（画素）．
    pub width: f32,
    pub color: (u8, u8, u8),
    pub alpha: u8,
}

/// 文字列の幅（画素）．持っていない字も 1 字分の幅をとる．字の間は [`GLYPH_GAP`]．
pub fn text_width(text: &str, height: f32) -> f32 {
    let count = text.chars().count();
    if count == 0 {
        return 0.0;
    }
    height * (text.chars().map(glyph_aspect).sum::<f32>() + GLYPH_GAP * (count - 1) as f32)
}

/// 文字列を左上 `(x, y)` から描く．持っていない字は飛ばす．
pub fn draw_text(pixmap: &mut Pixmap, text: &str, x: f32, y: f32, style: TextStyle) {
    let mut left = x;
    for character in text.chars() {
        let width = style.height * glyph_aspect(character);
        if let Some(strokes) = glyph(character) {
            draw_glyph(pixmap, strokes, left, y, width, style.height, style);
        }
        left += width + style.height * GLYPH_GAP;
    }
}

/// 文字列を中心 `(cx, cy)` に合わせて描く．
pub fn draw_text_centered(pixmap: &mut Pixmap, text: &str, cx: f32, cy: f32, style: TextStyle) {
    let width = text_width(text, style.height);
    draw_text(pixmap, text, cx - width / 2.0, cy - style.height / 2.0, style);
}

/// 1 字を左上 `(x, y)`，幅 `width`，高さ `height` の箱に描く．
pub fn draw_glyph(pixmap: &mut Pixmap, strokes: &[GlyphStroke], x: f32, y: f32, width: f32, height: f32, style: TextStyle) {
    let map = |(u, v): (f32, f32)| (x + u * width, y + v * height);
    let mut builder = PathBuilder::new();
    for stroke in strokes {
        match *stroke {
            Polyline(points) => {
                let mut iter = points.iter().copied().map(map);
                if let Some((px, py)) = iter.next() {
                    builder.move_to(px, py);
                    for (px, py) in iter {
                        builder.line_to(px, py);
                    }
                }
            }
            Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let segments = ((sweep.abs() / 360.0) * 48.0).ceil().max(2.0) as usize;
                for index in 0..=segments {
                    let angle = (start + sweep * index as f32 / segments as f32).to_radians();
                    let point = map((center.0 + radius * angle.cos(), center.1 + radius * angle.sin()));
                    if index == 0 {
                        builder.move_to(point.0, point.1);
                    } else {
                        builder.line_to(point.0, point.1);
                    }
                }
                if sweep.abs() >= 360.0 {
                    builder.close();
                }
            }
        }
    }
    let Some(path) = builder.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(style.color.0, style.color.1, style.color.2, style.alpha));
    paint.anti_alias = true;
    let stroke = Stroke {
        width: style.width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// タイトルロゴに要る英大文字．
    const LETTERS: [char; 7] = ['F', 'I', 'O', 'T', 'C', 'A', 'E'];

    fn draw_alone(character: char) -> Pixmap {
        let mut pixmap = Pixmap::new(48, 40).unwrap();
        draw_text_centered(
            &mut pixmap,
            &character.to_string(),
            24.0,
            20.0,
            TextStyle {
                height: 30.0,
                width: 4.0,
                color: (10, 200, 30),
                alpha: 255,
            },
        );
        pixmap
    }

    #[test]
    fn logo_letters_draw_pixels_and_o_differs_from_zero() {
        for letter in LETTERS {
            let inked = draw_alone(letter).pixels().iter().filter(|pixel| pixel.alpha() > 0).count();
            assert!(inked > 20, "letter {letter} drew {inked} pixels");
        }
        assert_ne!(draw_alone('O').data(), draw_alone('0').data(), "O and 0 look the same");
        assert!(glyph_aspect('O') > glyph_aspect('0') + 0.3, "O is not rounder than 0");
        assert!(glyph('B').is_none());
    }

    #[test]
    fn text_width_matches_the_drawn_advance() {
        assert_eq!(text_width("", 10.0), 0.0);
        assert!((text_width("12", 10.0) - 10.0 * (GLYPH_ADVANCE + GLYPH_ASPECT)).abs() < 1e-4);
        assert!((text_width("OO", 10.0) - 10.0 * (2.0 * ROUND_O_ASPECT + GLYPH_GAP)).abs() < 1e-4);
    }

    #[test]
    fn every_glyph_lies_inside_the_unit_square() {
        for digit in ('0'..='9').chain(LETTERS) {
            let strokes = glyph(digit).unwrap_or_else(|| panic!("missing glyph {digit}"));
            assert!(!strokes.is_empty());
            for stroke in strokes {
                match *stroke {
                    Polyline(points) => {
                        assert!(points.len() >= 2, "{digit}");
                        for &(u, v) in points {
                            assert!((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v), "{digit}: {u},{v}");
                        }
                    }
                    Arc { center, radius, .. } => {
                        assert!(center.0 - radius >= -1e-6 && center.0 + radius <= 1.0 + 1e-6, "{digit}");
                        assert!(center.1 - radius >= -1e-6 && center.1 + radius <= 1.0 + 1e-6, "{digit}");
                    }
                }
            }
        }
        assert!(glyph('?').is_none());
    }

    #[test]
    fn digits_draw_inked_pixels_in_the_requested_colour() {
        for digit in '0'..='9' {
            let mut pixmap = Pixmap::new(40, 40).unwrap();
            draw_text_centered(
                &mut pixmap,
                &digit.to_string(),
                20.0,
                20.0,
                TextStyle {
                    height: 30.0,
                    width: 4.0,
                    color: (10, 200, 30),
                    alpha: 255,
                },
            );
            let inked = pixmap
                .pixels()
                .iter()
                .filter(|pixel| pixel.alpha() == 255 && pixel.green() == 200 && pixel.red() == 10)
                .count();
            assert!(inked > 20, "digit {digit} drew {inked} solid pixels");
        }
    }
}
