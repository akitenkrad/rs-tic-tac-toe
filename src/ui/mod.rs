//! ターミナル画面の描画．

pub mod board_image;
pub mod strokes;
pub mod title_image;

use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Clear, Paragraph, Wrap},
};

use ratatui_image::Image;

use crate::app::{App, Hint, Placement, Screen};
use crate::build_info;
use crate::game::{Evaluation, Mark, Outcome, Side, cell_name, solve};
use crate::i18n::{Lang, Msg};

type Rgb = (u8, u8, u8);

const BG: Rgb = (16, 16, 26);
const CELL_BG: Rgb = (35, 35, 57);
const CELL_EDGE: Rgb = (65, 65, 92);
const DIM: Rgb = (110, 110, 140);
const TEXT: Rgb = (222, 222, 236);
const ACCENT: Rgb = (120, 200, 255);
const X_COLOR: Rgb = (110, 220, 160);
const O_COLOR: Rgb = (245, 176, 65);
const DANGER: Rgb = (255, 88, 110);
const PURPLE: Rgb = (165, 150, 255);

pub const MIN_WIDTH: u16 = 80;
pub const MIN_HEIGHT: u16 = 24;

fn c(rgb: Rgb) -> Color {
    Color::Rgb(rgb.0, rgb.1, rgb.2)
}

fn fg(rgb: Rgb) -> Style {
    Style::new().fg(c(rgb))
}

fn shade(rgb: Rgb, delta: i16) -> Rgb {
    let shift = |value: u8| (i16::from(value) + delta).clamp(0, 255) as u8;
    (shift(rgb.0), shift(rgb.1), shift(rgb.2))
}

fn mark_color(mark: Mark) -> Rgb {
    match mark {
        Mark::X => X_COLOR,
        Mark::O => O_COLOR,
    }
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    )
}

fn panel(title: &str) -> Block<'_> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(fg(DIM))
        .title(Span::styled(title, fg(TEXT).add_modifier(Modifier::BOLD)))
}

fn key(label: &str) -> Span<'static> {
    Span::styled(format!(" {label} "), Style::new().fg(c(BG)).bg(c(ACCENT)).add_modifier(Modifier::BOLD))
}

pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    frame.render_widget(Block::new().style(Style::new().bg(c(BG)).fg(c(TEXT))), area);
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        let message = app.lang.resize(MIN_WIDTH, MIN_HEIGHT, area.width, area.height);
        frame.render_widget(Paragraph::new(message).alignment(Alignment::Center), centered(area, area.width, 1));
        return;
    }
    let image_area = match app.screen {
        Screen::Title => draw_title(frame, app, area),
        Screen::About => {
            draw_about(frame, app, area);
            None
        }
        Screen::Playing | Screen::GameOver => draw_game(frame, app, area),
    };
    draw_particles(frame.buffer_mut(), app, area, image_area);
    if app.screen == Screen::GameOver {
        // 結果の枠は右の列に置き，盤面（画像）とは重ならない（`result_area` のテストを参照）．
        draw_result(frame, app, result_area(area));
    }
}

/// 対局画面の 4 つの領域: 上の状況行，盤面の列，右の列，下のヘルプ．
fn game_areas(area: Rect) -> [Rect; 4] {
    let [status, middle, help] = Layout::vertical([Constraint::Length(3), Constraint::Fill(1), Constraint::Length(4)]).areas(area);
    let [board, side] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(32)]).areas(middle);
    [status, board, side, help]
}

/// 終局の結果の枠の領域（右の列の上）．
fn result_area(area: Rect) -> Rect {
    let [_, _, side, _] = game_areas(area);
    let [result, _] = Layout::vertical([Constraint::Length(9), Constraint::Fill(1)]).areas(side);
    result
}

/// 盤面の列の中で，盤面（35×15 セル）を置く領域．
fn board_cells_area(column: Rect) -> Rect {
    centered(
        Rect::new(column.x, column.y + 1, column.width, column.height.saturating_sub(1)),
        board_image::BOARD_COLUMNS,
        board_image::BOARD_ROWS,
    )
}

/// タイトル画面を描く．ロゴを画像で描いたときはその領域を返す．
fn draw_title(frame: &mut Frame, app: &App, area: Rect) -> Option<Rect> {
    let [top, logo, subtitle, menu, footer, bottom] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(5),
        Constraint::Length(2),
        Constraint::Length(10),
        Constraint::Length(2),
        Constraint::Fill(1),
    ])
    .areas(area);
    let _ = (top, bottom);
    let logo_image = draw_title_image(frame, app, logo);
    let logo_lines = [
        "",
        "╔╦╗ ╦ ╔═╗   ╔╦╗ ╔═╗ ╔═╗   ╔╦╗ ╔═╗ ╔═╗",
        " ║  ║ ║      ║  ╠═╣ ║      ║  ║ ║ ║╣ ",
        " ╩  ╩ ╚═╝    ╩  ╩ ╩ ╚═╝    ╩  ╚═╝ ╚═╝",
        "",
    ];
    if logo_image.is_none() {
        frame.render_widget(
            Paragraph::new(
                logo_lines
                    .map(|line| Line::styled(line, fg(ACCENT).add_modifier(Modifier::BOLD)))
                    .to_vec(),
            )
            .alignment(Alignment::Center),
            logo,
        );
    }
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled("rs-tic-tac-toe", fg(TEXT).add_modifier(Modifier::BOLD)),
            Line::styled(Msg::TitleSubtitle.text(app.lang), fg(DIM)),
        ])
        .alignment(Alignment::Center),
        subtitle,
    );
    let row = |button: &str, label: &str, value: &str| {
        Line::from(vec![
            Span::raw("  "),
            key(button),
            Span::styled(format!("  {label:<12}  "), fg(DIM)),
            Span::styled(value.to_string(), fg(TEXT).add_modifier(Modifier::BOLD)),
        ])
    };
    let lines = vec![
        row("Enter", Msg::StartGame.text(app.lang), ""),
        row("d", Msg::Difficulty.text(app.lang), app.difficulty.label(app.lang)),
        row("f", Msg::First.text(app.lang), app.first.label(app.lang)),
        row("l", Msg::Language.text(app.lang), app.lang.label()),
        Line::from(vec![
            Span::raw("  "),
            key("q"),
            Span::styled(format!("  {:<12}  ", Msg::Quit.text(app.lang)), fg(DIM)),
            key("a"),
            Span::styled(format!("  {}", Msg::About.text(app.lang)), fg(DIM)),
        ]),
    ];
    frame.render_widget(
        Paragraph::new(lines).block(panel(Msg::Settings.text(app.lang)).padding(ratatui::widgets::Padding::vertical(1))),
        centered(menu, 54, 9),
    );
    if (app.frame / 18).is_multiple_of(2) {
        frame.render_widget(
            Paragraph::new(Span::styled(Msg::StartPrompt.text(app.lang), fg(ACCENT).add_modifier(Modifier::BOLD))).alignment(Alignment::Center),
            footer,
        );
    }
    frame.render_widget(
        Paragraph::new(Span::styled(build_info::short_version(), fg(DIM))).alignment(Alignment::Right),
        Rect::new(area.x, area.bottom().saturating_sub(1), area.width.saturating_sub(1), 1),
    );
    logo_image
}

/// タイトルロゴの領域（文字のロゴの領域 `logo` の 5 行）．入りきらないときは `None`．
fn title_logo_area(logo: Rect) -> Option<Rect> {
    if logo.width < title_image::LOGO_COLUMNS || logo.height < title_image::LOGO_ROWS {
        return None;
    }
    Some(Rect::new(
        logo.x + (logo.width - title_image::LOGO_COLUMNS) / 2,
        logo.y,
        title_image::LOGO_COLUMNS,
        title_image::LOGO_ROWS,
    ))
}

/// タイトルロゴを画像で置く．画像を使えないときやロゴの領域が無いときは何もせず `None` を返す（文字のロゴで描く）．
fn draw_title_image(frame: &mut Frame, app: &App, logo: Rect) -> Option<Rect> {
    if app.graphics.mode == crate::graphics::GraphicsMode::Off || app.graphics.cell_pixels.is_none() {
        return None;
    }
    let rect = title_logo_area(logo)?;
    let mut cache = app.title_images.borrow_mut();
    let protocol = cache.protocol(&app.graphics, rect.width, rect.height)?;
    frame.render_widget(Image::new(protocol), rect);
    Some(rect)
}

fn draw_about(frame: &mut Frame, app: &App, area: Rect) {
    let heading = |message: Msg| Line::styled(message.text(app.lang), fg(ACCENT).add_modifier(Modifier::BOLD));
    let text = |message: Msg| Line::styled(format!("  {}", message.text(app.lang)), fg(TEXT));
    let lines = vec![
        text(Msg::AboutDescription),
        Line::raw(""),
        heading(Msg::AboutRules),
        text(Msg::AboutRuleSteps),
        text(Msg::AboutRuleDraw),
        heading(Msg::AboutDifficulty),
        text(Msg::AboutEasy),
        text(Msg::AboutNormal),
        text(Msg::AboutPerfect),
        heading(Msg::AboutEvaluation),
        text(Msg::AboutEvalWin),
        text(Msg::AboutEvalLoss),
        heading(Msg::AboutControls),
        text(Msg::AboutControlMove),
        text(Msg::AboutControlAssist),
        text(Msg::AboutControlSession),
        Line::raw(""),
        Line::from(vec![
            Span::styled(format!("{}: ", Msg::AboutVersion.text(app.lang)), fg(DIM)),
            Span::styled(build_info::short_version(), fg(TEXT)),
        ]),
        Line::from(vec![
            Span::styled(format!("{}: ", Msg::AboutRepository.text(app.lang)), fg(DIM)),
            Span::styled(env!("CARGO_PKG_REPOSITORY"), fg(TEXT)),
        ]),
    ];
    let block = panel(Msg::About.text(app.lang));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [content, footer] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(inner);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), content);
    frame.render_widget(
        Paragraph::new(Span::styled(Msg::AboutBack.text(app.lang), fg(ACCENT))).alignment(Alignment::Center),
        footer,
    );
}

/// 対局画面を描く．盤面を画像で描いたときはその領域を返す．
fn draw_game(frame: &mut Frame, app: &App, area: Rect) -> Option<Rect> {
    let [status, board, side, help] = game_areas(area);
    draw_status(frame, app, status);
    let image_area = draw_board(frame, app, board);
    if app.screen == Screen::GameOver {
        let [_, log] = Layout::vertical([Constraint::Length(9), Constraint::Fill(1)]).areas(side);
        draw_move_log(frame, app, log);
    } else {
        draw_side(frame, app, side);
    }
    draw_help(frame, app, help);
    image_area
}

fn draw_status(frame: &mut Frame, app: &App, area: Rect) {
    let mut spans = vec![Span::styled(
        " TIC-TAC-TOE ",
        Style::new().fg(c(BG)).bg(c(ACCENT)).add_modifier(Modifier::BOLD),
    )];
    if let Some(replay) = app.replay() {
        let state = if replay.position == replay.record.moves.len() {
            Msg::Finished
        } else if replay.paused {
            Msg::Paused
        } else {
            Msg::Playing
        };
        spans.extend([
            Span::styled(format!("  {}", state.text(app.lang)), fg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::styled(
                format!("  {} ", app.lang.replay_progress(replay.position, replay.record.moves.len())),
                fg(TEXT),
            ),
            Span::styled(format!(" {} ", Msg::Speed.text(app.lang)), fg(DIM)),
            Span::styled(format!("{}ms", replay.interval.as_millis()), fg(TEXT)),
        ]);
    } else {
        let mark = app.game.mark_for(app.game.to_move);
        spans.extend([
            Span::styled(
                format!("  {}", app.lang.turn(app.side_name(app.game.to_move), mark_label(mark))),
                fg(mark_color(mark)).add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!("  {} ", Msg::Difficulty.text(app.lang)), fg(DIM)),
            Span::styled(app.difficulty.label(app.lang), fg(TEXT)),
            Span::styled(format!("  {}", app.lang.moves_count(app.game.history.len())), fg(TEXT)),
        ]);
    }
    frame.render_widget(Paragraph::new(Line::from(spans)).block(panel("")), area);
}

/// 盤面を描く．画像で描いたときはその領域を返す．
fn draw_board(frame: &mut Frame, app: &App, area: Rect) -> Option<Rect> {
    let title = if app.show_evaluation {
        Msg::BoardEvaluation.text(app.lang)
    } else {
        Msg::Board.text(app.lang)
    };
    frame.render_widget(
        Paragraph::new(Span::styled(title, fg(TEXT).add_modifier(Modifier::BOLD))).alignment(Alignment::Center),
        Rect::new(area.x, area.y, area.width, 1),
    );
    let board = board_cells_area(area);
    if draw_board_image(frame, app, board) {
        if app.show_evaluation && board.bottom() < area.bottom() {
            frame.render_widget(
                Paragraph::new(evaluation_legend(app.lang)).alignment(Alignment::Center),
                Rect::new(area.x, board.bottom(), area.width, 1),
            );
        }
        return Some(board);
    }
    let evaluations = app.show_evaluation.then(|| solve(&app.game));
    let winning = match app.game.outcome() {
        Some(Outcome::Win { line, .. }) => Some(line),
        _ => None,
    };
    for cell in 0..9 {
        let col = cell % 3;
        let row = cell / 3;
        let rect = Rect::new(
            board.x + col as u16 * board_image::CELL_STRIDE_X,
            board.y + row as u16 * board_image::CELL_ROWS,
            board_image::CELL_COLUMNS,
            board_image::CELL_ROWS,
        );
        draw_cell(frame.buffer_mut(), app, cell, rect, evaluations.as_ref(), winning);
    }
    None
}

/// 盤面を画像で置く．画像を使えないときは何もせず `false` を返す（文字の受け皿で描く）．
fn draw_board_image(frame: &mut Frame, app: &App, board: Rect) -> bool {
    if app.graphics.mode == crate::graphics::GraphicsMode::Off
        || app.graphics.cell_pixels.is_none()
        || board.width < board_image::BOARD_COLUMNS
        || board.height < board_image::BOARD_ROWS
    {
        return false;
    }
    let scene = board_image::BoardScene::from_app(app);
    let mut cache = app.board_images.borrow_mut();
    let Some(protocol) = cache.protocol(&app.graphics, &scene) else {
        return false;
    };
    frame.render_widget(Image::new(protocol), board);
    true
}

/// 画像の盤面の下に出す評価の凡例（輪の色と数字の読み方）．
fn evaluation_legend(lang: Lang) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{} n", Msg::EvalWin.text(lang)), fg(X_COLOR).add_modifier(Modifier::BOLD)),
        Span::styled(" / ", fg(DIM)),
        Span::styled(Msg::EvalDraw.text(lang), fg(PURPLE).add_modifier(Modifier::BOLD)),
        Span::styled(" / ", fg(DIM)),
        Span::styled(format!("{} n", Msg::EvalLoss.text(lang)), fg(DANGER).add_modifier(Modifier::BOLD)),
        Span::styled(format!("  {}", Msg::EvalLegendMoves.text(lang)), fg(DIM)),
    ])
}

/// マスの枠を決める条件．
struct CellFlags {
    selected: bool,
    hinted: bool,
    /// 勝ちの列のマスで，点滅の明るい側にあるとき．
    winning: bool,
}

/// `blink` makes the winning frame pulse. The text board blinks; the image
/// board keeps it steady so the image is not re-sent every few frames.
fn cell_flags(app: &App, cell: usize, winning: Option<[usize; 3]>, blink: bool) -> CellFlags {
    CellFlags {
        selected: app.cursor == cell && (app.human_can_act() || app.cpu.as_ref().is_some_and(|turn| turn.showing)),
        hinted: matches!(&app.hint, Hint::Moves { cells, .. } if cells.contains(&cell)),
        winning: winning.is_some_and(|line| line.contains(&cell)) && (!blink || (app.frame / 8).is_multiple_of(2)),
    }
}

fn draw_cell(buffer: &mut Buffer, app: &App, cell: usize, area: Rect, evaluations: Option<&[Option<Evaluation>; 9]>, winning: Option<[usize; 3]>) {
    let flags = cell_flags(app, cell, winning, true);
    let edge = if flags.winning {
        DANGER
    } else if flags.hinted {
        X_COLOR
    } else if flags.selected {
        ACCENT
    } else {
        CELL_EDGE
    };
    for dy in 0..area.height {
        for dx in 0..area.width {
            let border = dy == 0 || dy + 1 == area.height || dx == 0 || dx + 1 == area.width;
            let color = if border {
                if dx == 0 || dy == 0 { shade(edge, 24) } else { shade(edge, -32) }
            } else {
                CELL_BG
            };
            buffer[(area.x + dx, area.y + dy)].set_char(' ').set_bg(c(color));
        }
    }

    if let Some(mark) = app.game.board[cell] {
        let progress = app
            .placement
            .as_ref()
            .filter(|placement| placement.cell == cell)
            .map_or(1.0, Placement::progress);
        draw_mark(buffer, area, mark, progress);
    } else if let Some(evaluation) = evaluations.and_then(|items| items[cell]) {
        let (label, color) = evaluation_label(evaluation, app.lang);
        let x = area.x + area.width.saturating_sub(label.chars().count() as u16) / 2;
        buffer.set_string(x, area.y + 2, label, fg(color).add_modifier(Modifier::BOLD));
    } else {
        let label = format!("{}", cell + 1);
        buffer.set_string(area.x + 5, area.y + 2, label, fg(DIM));
        buffer.set_string(area.x + 1, area.y + 4, cell_name(cell), fg(DIM));
    }
}

fn draw_mark(buffer: &mut Buffer, area: Rect, mark: Mark, progress: f32) {
    let color = mark_color(mark);
    for dy in 0..3u16 {
        if f32::from(dy + 1) / 3.0 > progress {
            continue;
        }
        for dx in 0..9u16 {
            let group = dx / 3;
            let filled = match mark {
                Mark::X => group == dy || group + dy == 2,
                Mark::O => dy == 0 || dy == 2 || group == 0 || group == 2,
            };
            if filled {
                let tint = if dx % 3 == 0 {
                    shade(color, 38)
                } else if dx % 3 == 2 {
                    shade(color, -38)
                } else {
                    color
                };
                buffer[(area.x + 1 + dx, area.y + 1 + dy)].set_char(' ').set_bg(c(tint));
            }
        }
    }
}

fn evaluation_label(evaluation: Evaluation, lang: Lang) -> (String, Rgb) {
    match evaluation {
        Evaluation::Win(turns) => (lang.evaluation(Msg::EvalWin, turns), X_COLOR),
        Evaluation::Draw => (Msg::EvalDraw.text(lang).into(), PURPLE),
        Evaluation::Loss(turns) => (lang.evaluation(Msg::EvalLoss, turns), DANGER),
    }
}

fn draw_side(frame: &mut Frame, app: &App, area: Rect) {
    if app.replay().is_some() {
        draw_move_log(frame, app, area);
        return;
    }

    let [info, stats, log] = Layout::vertical([Constraint::Length(6), Constraint::Length(5), Constraint::Fill(1)]).areas(area);
    let human_mark = app.human_mark();
    let hint = match &app.hint {
        Hint::None => format!("h: {}", Msg::Hint.text(app.lang)),
        Hint::Moves { evaluation, .. } => match evaluation {
            Evaluation::Win(_) => Msg::HighlightWinning.text(app.lang).into(),
            Evaluation::Draw => Msg::OnlyDraw.text(app.lang).into(),
            Evaluation::Loss(_) => Msg::CannotAvoidLoss.text(app.lang).into(),
        },
    };
    let info_lines = vec![
        Line::from(vec![
            Span::styled(format!(" {} ", app.side_name(Side::Human)), fg(DIM)),
            Span::styled(mark_label(human_mark), fg(mark_color(human_mark))),
        ]),
        Line::from(vec![
            Span::styled(format!(" {} ", app.side_name(Side::Cpu)), fg(DIM)),
            Span::styled(mark_label(app.game.mark_for(Side::Cpu)), fg(mark_color(app.game.mark_for(Side::Cpu)))),
        ]),
        Line::from(vec![
            Span::styled(format!(" {} ", Msg::Difficulty.text(app.lang)), fg(DIM)),
            Span::styled(app.difficulty.label(app.lang), fg(TEXT)),
        ]),
        Line::styled(format!(" {hint}"), fg(ACCENT)),
    ];
    frame.render_widget(Paragraph::new(info_lines).block(panel(Msg::Status.text(app.lang))), info);

    let stats_line = app.lang.stats(app.stats.wins, app.stats.losses, app.stats.draws);
    frame.render_widget(
        Paragraph::new(vec![Line::raw(""), Line::styled(stats_line, fg(TEXT).add_modifier(Modifier::BOLD))])
            .block(panel(Msg::SessionScore.text(app.lang))),
        stats,
    );

    draw_move_log(frame, app, log);
}

fn draw_move_log(frame: &mut Frame, app: &App, area: Rect) {
    let rows = area.height.saturating_sub(2) as usize;
    let start = app.log.len().saturating_sub(rows);
    let lines = app.log[start..]
        .iter()
        .enumerate()
        .map(|(offset, &(side, mark, cell))| {
            Line::from(vec![
                Span::styled(format!(" {:>2}. ", start + offset + 1), fg(DIM)),
                Span::styled(format!("{} ", app.side_name(side)), fg(mark_color(mark))),
                Span::styled(format!("{} {}", mark_label(mark), cell_name(cell)), fg(TEXT)),
            ])
        })
        .collect::<Vec<_>>();
    frame.render_widget(Paragraph::new(lines).block(panel(Msg::MoveLog.text(app.lang))), area);
}

fn draw_help(frame: &mut Frame, app: &App, area: Rect) {
    let (items, split): (&[(&str, &str)], usize) = if app.replay().is_some() {
        (
            &[
                ("Space", Msg::PlayPause.text(app.lang)),
                ("←→", Msg::PreviousNext.text(app.lang)),
                ("Home/End", Msg::BeginningEnd.text(app.lang)),
                ("+/-", Msg::Speed.text(app.lang)),
                ("e", Msg::Evaluation.text(app.lang)),
                ("q", Msg::Quit.text(app.lang)),
            ],
            3,
        )
    } else if app.screen == Screen::GameOver {
        (
            &[
                ("Enter", Msg::NewGame.text(app.lang)),
                ("s", Msg::Save.text(app.lang)),
                ("t", Msg::Title.text(app.lang)),
                ("q", Msg::Quit.text(app.lang)),
            ],
            4,
        )
    } else {
        (
            &[
                (Msg::ArrowKeys.text(app.lang), Msg::Select.text(app.lang)),
                ("Enter", Msg::Place.text(app.lang)),
                ("h", Msg::Hint.text(app.lang)),
                ("e", Msg::Evaluation.text(app.lang)),
                ("s", Msg::Save.text(app.lang)),
                ("n", Msg::New.text(app.lang)),
                ("t", Msg::Title.text(app.lang)),
                ("q", Msg::Quit.text(app.lang)),
            ],
            4,
        )
    };
    let help_line = |row: &[(&str, &str)]| {
        let mut spans = Vec::new();
        for (button, description) in row {
            spans.push(key(button));
            spans.push(Span::styled(format!(" {description} "), fg(DIM)));
        }
        Line::from(spans)
    };
    let mut lines = vec![help_line(&items[..split])];
    if split < items.len() {
        lines.push(help_line(&items[split..]));
    }
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center).block(panel("")), area);
}

/// 終局のパーティクルを描く．盤面の画像を置いた領域（`image_area`）には書かない．
fn draw_particles(buffer: &mut Buffer, app: &App, area: Rect, image_area: Option<Rect>) {
    for particle in &app.particles {
        if !(0.0..1.0).contains(&particle.x) || !(0.0..1.0).contains(&particle.y) {
            continue;
        }
        let x = area.x + (particle.x * f32::from(area.width)) as u16;
        let y = area.y + (particle.y * f32::from(area.height)) as u16;
        let on_image = image_area.is_some_and(|image| image.contains(ratatui::layout::Position::new(x, y)));
        if x < area.right() && y < area.bottom() && !on_image && buffer[(x, y)].symbol() == " " {
            buffer[(x, y)].set_char(particle.glyph).set_fg(c(particle.color));
        }
    }
}

fn draw_result(frame: &mut Frame, app: &App, rect: Rect) {
    let (headline, color) = match app.game.outcome() {
        Some(Outcome::Win { side, .. }) => (app.message.clone(), mark_color(app.game.mark_for(side))),
        Some(Outcome::Draw) => (app.message.clone(), PURPLE),
        None => (app.message.clone(), ACCENT),
    };
    let pulse = if (app.frame / 8).is_multiple_of(2) { color } else { shade(color, -70) };
    let mut lines = vec![
        Line::raw(""),
        Line::styled(headline, fg(color).add_modifier(Modifier::BOLD)),
        Line::raw(""),
        Line::styled(app.lang.moves_count(app.game.history.len()), fg(TEXT)),
        Line::raw(""),
    ];
    if app.replay().is_some() {
        lines.push(Line::from(vec![
            key("←"),
            Span::styled(format!(" {}   ", Msg::Back.text(app.lang)), fg(DIM)),
            key("q"),
            Span::styled(format!(" {}", Msg::Quit.text(app.lang)), fg(DIM)),
        ]));
    } else {
        lines.push(Line::from(vec![
            key("Enter"),
            Span::styled(format!(" {}   ", Msg::NewGame.text(app.lang)), fg(DIM)),
            key("t"),
            Span::styled(format!(" {}", Msg::Title.text(app.lang)), fg(DIM)),
        ]));
    }
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(lines).alignment(Alignment::Center).block(
            Block::bordered()
                .border_type(BorderType::Double)
                .border_style(fg(pulse))
                .style(Style::new().bg(c(BG))),
        ),
        rect,
    );
}

fn mark_label(mark: Mark) -> &'static str {
    match mark {
        Mark::X => "X",
        Mark::O => "O",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, Screen};
    use crate::game::{Game, Side};
    use crate::i18n::{Lang, Msg};
    use crate::record::Record;
    use ratatui::crossterm::event::{KeyCode, KeyEvent};
    use ratatui::{Terminal, backend::TestBackend};
    use std::time::Duration;

    fn render(app: &App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        let buffer = terminal.backend().buffer();
        let mut output = String::new();
        for y in 0..height {
            let mut skip = 0;
            for x in 0..width {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                let symbol = buffer[(x, y)].symbol();
                output.push_str(symbol);
                skip = symbol
                    .chars()
                    .map(|character| {
                        if !character.is_ascii() && character as u32 >= 0x1100 && character as u32 > 0x2fff {
                            2
                        } else {
                            1
                        }
                    })
                    .sum::<usize>()
                    .saturating_sub(1);
            }
            output.push('\n');
        }
        output
    }

    fn render_buffer(app: &App, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn assert_within_width(screen: &str, width: u16) {
        for line in screen.lines() {
            assert!(Line::raw(line).width() <= usize::from(width), "line exceeds {width} columns: {line:?}");
        }
    }

    fn completed_app(first: Side, moves: &[usize], message: &str, lang: Lang) -> App {
        let mut app = App::with_lang(lang);
        app.first = first;
        app.game = Game::new(first);
        for &cell in moves {
            app.game.apply(cell).unwrap();
        }
        app.screen = Screen::GameOver;
        app.message = message.into();
        app
    }

    #[test]
    fn minimum_size_renders_title_playing_and_evaluation_panel() {
        for (lang, start, turn, score, title_label, quit, evaluation_label, draw_label) in [
            (Lang::En, "Start game", "Your turn", "Session score", "Title", "Quit", "Position", "Draw"),
            (
                Lang::Ja,
                "ゲーム開始",
                "あなたの番",
                "セッション戦績",
                "タイトル",
                "終了",
                "局面評価",
                "引分",
            ),
        ] {
            let mut app = App::with_lang(lang);
            let screen = render(&app, MIN_WIDTH, MIN_HEIGHT);
            assert!(screen.contains("rs-tic-tac-toe"), "{screen}");
            assert!(screen.contains(start), "{screen}");
            assert!(screen.contains(Msg::Language.text(lang)), "{screen}");
            if lang == Lang::En {
                assert!(screen.contains("First player  You"), "{screen}");
            }
            assert_within_width(&screen, MIN_WIDTH);

            app.start();
            let screen = render(&app, MIN_WIDTH, MIN_HEIGHT);
            for expected in [turn, score, title_label, quit] {
                assert!(screen.contains(expected), "missing {expected:?}: {screen}");
            }
            if lang == Lang::En {
                assert!(!screen.contains("Turn Your turn"), "{screen}");
            }
            assert_within_width(&screen, MIN_WIDTH);

            app.show_evaluation = true;
            let screen = render(&app, MIN_WIDTH, MIN_HEIGHT);
            assert!(screen.contains(evaluation_label), "{screen}");
            assert!(screen.contains(draw_label), "{screen}");
            assert_within_width(&screen, MIN_WIDTH);
        }
    }

    #[test]
    fn hint_explains_draw_only_and_forced_loss_positions() {
        let record = Record {
            first: Side::Cpu,
            names: [None, None],
            moves: vec![0, 4, 8, 2, 6],
        };
        for (lang, draw_text, loss_text) in [
            (Lang::En, "Only a draw is possible", "A loss cannot be avoided"),
            (Lang::Ja, "引き分けしかありません", "負けを避けられません"),
        ] {
            let mut draw = App::with_lang(lang);
            draw.start();
            draw.on_key(KeyEvent::from(KeyCode::Char('h')));
            let screen = render(&draw, MIN_WIDTH, MIN_HEIGHT);
            assert!(screen.contains(draw_text), "{screen}");

            let mut loss = App::with_lang(lang);
            loss.first = Side::Cpu;
            loss.start();
            loss.game = record.game_at(record.moves.len()).unwrap();
            loss.on_key(KeyEvent::from(KeyCode::Char('h')));
            let screen = render(&loss, MIN_WIDTH, MIN_HEIGHT);
            assert!(screen.contains(loss_text), "{screen}");
        }
    }

    #[test]
    fn undersized_terminal_shows_resize_message() {
        for (lang, expected) in [(Lang::En, "Resize the terminal"), (Lang::Ja, "以上に広げてください")] {
            let screen = render(&App::with_lang(lang), MIN_WIDTH - 1, MIN_HEIGHT - 1);
            assert!(screen.contains(expected), "{screen}");
            assert_within_width(&screen, MIN_WIDTH - 1);
        }
    }

    #[test]
    fn minimum_size_renders_win_loss_and_draw_results() {
        for lang in [Lang::En, Lang::Ja] {
            let win = completed_app(Side::Human, &[0, 3, 1, 4, 2], Msg::HumanWins.text(lang), lang);
            let screen = render(&win, MIN_WIDTH, MIN_HEIGHT);
            assert!(screen.contains(Msg::HumanWins.text(lang)), "{screen}");
            assert_within_width(&screen, MIN_WIDTH);

            let loss = completed_app(Side::Cpu, &[0, 3, 1, 4, 2], Msg::CpuWins.text(lang), lang);
            let screen = render(&loss, MIN_WIDTH, MIN_HEIGHT);
            assert!(screen.contains(Msg::CpuWins.text(lang)), "{screen}");
            assert_within_width(&screen, MIN_WIDTH);

            let draw = completed_app(Side::Human, &[0, 1, 2, 4, 3, 5, 7, 6, 8], Msg::Draw.text(lang), lang);
            let screen = render(&draw, MIN_WIDTH, MIN_HEIGHT);
            assert!(screen.contains(Msg::Draw.text(lang)), "{screen}");
            assert_within_width(&screen, MIN_WIDTH);
        }
    }

    fn replay_record(complete: bool) -> Record {
        Record {
            first: Side::Human,
            names: [Some("Alice".into()), Some("Bob".into())],
            moves: if complete { vec![0, 3, 1, 4, 2] } else { vec![0, 4, 8] },
        }
    }

    #[test]
    fn minimum_size_renders_replay_midway_complete_and_unfinished() {
        for (lang, paused, winner, end) in [
            (Lang::En, "Paused", "Alice wins", "End of record"),
            (Lang::Ja, "一時停止", "Alice の勝ち", "棋譜の終わり"),
        ] {
            let mut midway = App::new_replay(replay_record(true), Duration::from_millis(1_500), true, false, lang);
            midway.on_key(KeyEvent::from(KeyCode::Right));
            let screen = render(&midway, MIN_WIDTH, MIN_HEIGHT);
            assert!(screen.contains("Alice"), "{screen}");
            assert!(screen.contains(paused), "{screen}");
            assert!(screen.contains(if lang == Lang::En { "Move 1/5" } else { "手数 1/5" }), "{screen}");
            assert_within_width(&screen, MIN_WIDTH);

            let mut complete = App::new_replay(replay_record(true), Duration::from_millis(1_500), true, false, lang);
            complete.on_key(KeyEvent::from(KeyCode::End));
            assert!(render(&complete, MIN_WIDTH, MIN_HEIGHT).contains(winner));

            let mut unfinished = App::new_replay(replay_record(false), Duration::from_millis(1_500), true, false, lang);
            unfinished.on_key(KeyEvent::from(KeyCode::End));
            assert!(render(&unfinished, MIN_WIDTH, MIN_HEIGHT).contains(end));
        }
    }

    #[test]
    fn game_over_result_stays_in_side_column_and_leaves_winning_cells_visible() {
        for lang in [Lang::En, Lang::Ja] {
            let normal = completed_app(Side::Human, &[0, 3, 1, 4, 2], Msg::HumanWins.text(lang), lang);
            let mut replay = App::new_replay(replay_record(true), Duration::from_millis(1_500), true, false, lang);
            replay.on_key(KeyEvent::from(KeyCode::End));

            for app in [&normal, &replay] {
                let buffer = render_buffer(app, MIN_WIDTH, MIN_HEIGHT);
                let result_left = buffer
                    .content
                    .iter()
                    .enumerate()
                    .filter(|(_, cell)| cell.symbol() == "╔")
                    .map(|(index, _)| index as u16 % MIN_WIDTH)
                    .min()
                    .expect("result panel has a double border");
                let side_left = MIN_WIDTH - 32;
                assert!(result_left >= side_left, "result starts at {result_left}, before side column {side_left}");

                // The winning X marks fill five centre-tint cells in each top-row board cell.
                // A popup over the board clears some of those cells.
                let board_origin = (6, 4);
                for cell in 0..3 {
                    let cell_x = board_origin.0 + cell * 12;
                    let mark_pixels = (board_origin.1..board_origin.1 + 5)
                        .flat_map(|y| (cell_x..cell_x + 11).map(move |x| (x, y)))
                        .filter(|&(x, y)| buffer[(x, y)].bg == c(X_COLOR))
                        .count();
                    assert_eq!(mark_pixels, 5, "winning cell {cell} was obscured");
                }
            }
        }
    }

    #[test]
    fn minimum_size_game_over_result_keeps_all_text_in_both_modes_and_languages() {
        for lang in [Lang::En, Lang::Ja] {
            let normal = completed_app(Side::Human, &[0, 3, 1, 4, 2], Msg::HumanWins.text(lang), lang);
            let normal_screen = render(&normal, MIN_WIDTH, MIN_HEIGHT);
            for expected in [
                Msg::HumanWins.text(lang),
                Msg::NewGame.text(lang),
                Msg::Title.text(lang),
                if lang == Lang::En { "Moves 5" } else { "手数 5" },
            ] {
                assert!(normal_screen.contains(expected), "missing {expected:?}: {normal_screen}");
            }

            let mut replay = App::new_replay(replay_record(true), Duration::from_millis(1_500), true, false, lang);
            replay.on_key(KeyEvent::from(KeyCode::End));
            let replay_screen = render(&replay, MIN_WIDTH, MIN_HEIGHT);
            for expected in [
                if lang == Lang::En { "Alice wins" } else { "Alice の勝ち" },
                Msg::Back.text(lang),
                Msg::Quit.text(lang),
                if lang == Lang::En { "Moves 5" } else { "手数 5" },
            ] {
                assert!(replay_screen.contains(expected), "missing {expected:?}: {replay_screen}");
            }
        }
    }

    #[test]
    fn replay_omits_play_only_side_information_while_normal_play_keeps_it() {
        for lang in [Lang::En, Lang::Ja] {
            let mut normal = App::with_lang(lang);
            normal.start();
            let normal_screen = render(&normal, MIN_WIDTH, MIN_HEIGHT);
            for expected in [
                Msg::Difficulty.text(lang),
                Msg::SessionScore.text(lang),
                if lang == Lang::En { "h: Hint" } else { "h: ヒント" },
            ] {
                assert!(normal_screen.contains(expected), "missing {expected:?}: {normal_screen}");
            }

            let replay = App::new_replay(replay_record(true), Duration::from_millis(1_500), true, false, lang);
            let replay_screen = render(&replay, MIN_WIDTH, MIN_HEIGHT);
            for absent in [
                Msg::Difficulty.text(lang),
                Msg::SessionScore.text(lang),
                if lang == Lang::En { "h: Hint" } else { "h: ヒント" },
            ] {
                assert!(!replay_screen.contains(absent), "unexpected {absent:?}: {replay_screen}");
            }
        }
    }

    #[test]
    fn replay_header_is_finished_at_end_and_playing_after_step_back() {
        for (lang, finished, playing) in [(Lang::En, "Finished", "Playing"), (Lang::Ja, "再生終了", "再生中")] {
            for paused in [false, true] {
                let mut app = App::new_replay(replay_record(true), Duration::from_millis(1_500), paused, false, lang);
                app.on_key(KeyEvent::from(KeyCode::End));
                let screen = render(&app, MIN_WIDTH, MIN_HEIGHT);
                assert!(screen.contains(finished), "missing {finished:?}: {screen}");

                app.on_key(KeyEvent::from(KeyCode::Left));
                let expected = if paused { Msg::Paused.text(lang) } else { playing };
                let screen = render(&app, MIN_WIDTH, MIN_HEIGHT);
                assert!(screen.contains(expected), "missing {expected:?}: {screen}");
                assert!(!screen.contains(finished), "unexpected {finished:?}: {screen}");
            }
        }
    }

    #[test]
    fn result_frame_never_overlaps_the_board_image_area() {
        for width in [MIN_WIDTH, 81, 100, 120, 160, 240] {
            for height in [MIN_HEIGHT, 25, 30, 40, 60] {
                let area = Rect::new(0, 0, width, height);
                let [_, column, _, _] = game_areas(area);
                let board = board_cells_area(column);
                let result = result_area(area);
                assert_eq!((board.width, board.height), (35, 15), "{width}x{height}");
                assert!(!board.intersects(result), "{width}x{height}: board {board:?} result {result:?}");
            }
        }
    }

    #[test]
    fn text_board_uses_the_same_cells_area_as_the_image() {
        // 文字の盤面の左上の角（最小の大きさで (6, 4)）と画像を置く領域の左上が一致する．
        let area = Rect::new(0, 0, MIN_WIDTH, MIN_HEIGHT);
        let [_, column, _, _] = game_areas(area);
        assert_eq!(board_cells_area(column), Rect::new(6, 4, 35, 15));
    }

    #[test]
    fn particles_are_not_written_over_the_board_image() {
        let mut app = completed_app(Side::Human, &[0, 3, 1, 4, 2], Msg::HumanWins.text(Lang::En), Lang::En);
        let area = Rect::new(0, 0, MIN_WIDTH, MIN_HEIGHT);
        let [_, column, _, _] = game_areas(area);
        let board = board_cells_area(column);
        app.particles = (0..MIN_WIDTH)
            .flat_map(|x| (0..MIN_HEIGHT).map(move |y| (x, y)))
            .map(|(x, y)| crate::app::Particle {
                x: (f32::from(x) + 0.5) / f32::from(MIN_WIDTH),
                y: (f32::from(y) + 0.5) / f32::from(MIN_HEIGHT),
                vx: 0.0,
                vy: 0.0,
                glyph: '*',
                color: (255, 255, 255),
            })
            .collect();
        let mut buffer = Buffer::empty(area);
        draw_particles(&mut buffer, &app, area, Some(board));
        for y in 0..MIN_HEIGHT {
            for x in 0..MIN_WIDTH {
                let inside = board.contains(ratatui::layout::Position::new(x, y));
                assert_eq!(buffer[(x, y)].symbol() == "*", !inside, "particle at {x},{y}");
            }
        }
    }

    fn graphics_on(app: &mut App) {
        app.set_graphics_detection(crate::graphics::GraphicsDetection {
            mode: crate::graphics::GraphicsMode::Kitty,
            cell_pixels: Some(crate::graphics::CellPixels::new(9, 20)),
            reason: crate::graphics::GraphicsReason::QueryUnavailable,
        });
    }

    #[test]
    fn board_is_an_image_with_a_legend_when_graphics_are_on() {
        for lang in [Lang::En, Lang::Ja] {
            let mut app = App::with_lang(lang);
            app.start();
            app.game.apply(0).unwrap();
            app.show_evaluation = true;
            let text_screen = render(&app, MIN_WIDTH, MIN_HEIGHT);
            assert!(
                !text_screen.contains(Msg::EvalLegendMoves.text(lang)),
                "legend without graphics: {text_screen}"
            );

            graphics_on(&mut app);
            let screen = render(&app, MIN_WIDTH, MIN_HEIGHT);
            assert!(screen.contains(Msg::EvalLegendMoves.text(lang)), "legend missing: {screen}");
            assert_eq!(app.board_images.borrow().build_count(), 1);
            render(&app, MIN_WIDTH, MIN_HEIGHT);
            assert_eq!(app.board_images.borrow().build_count(), 1, "the same board was rebuilt");
            // 文字の盤面（マスの背景色）は画像の下に描かない．
            let buffer = render_buffer(&app, MIN_WIDTH, MIN_HEIGHT);
            let board = Rect::new(6, 4, 35, 15);
            let text_cells = (board.y..board.bottom())
                .flat_map(|y| (board.x..board.right()).map(move |x| (x, y)))
                .filter(|&(x, y)| buffer[(x, y)].bg == c(CELL_BG))
                .count();
            assert_eq!(text_cells, 0, "text board drawn under the board image");

            app.update_graphics_cell_pixels(crate::graphics::TerminalPixelSize {
                columns: 80,
                rows: 24,
                width: 80 * 10,
                height: 24 * 22,
            });
            render(&app, MIN_WIDTH, MIN_HEIGHT);
            assert_eq!(
                app.board_images.borrow().build_count(),
                2,
                "the board was not rebuilt for a new cell size"
            );
            assert_eq!(app.board_images.borrow().len(), 1);
        }
    }

    #[test]
    fn title_logo_area_matches_the_text_logo_and_falls_back_when_narrow() {
        let logo = Rect::new(3, 7, 80, 5);
        assert_eq!(title_logo_area(logo), Some(Rect::new(3 + (80 - 37) / 2, 7, 37, 5)));
        assert_eq!(title_logo_area(Rect::new(0, 0, 36, 5)), None);
        assert_eq!(title_logo_area(Rect::new(0, 0, 80, 4)), None);
    }

    #[test]
    fn title_logo_is_an_image_when_graphics_are_on_and_is_not_rebuilt_on_return() {
        let mut app = App::with_lang(Lang::En);
        let text_screen = render(&app, MIN_WIDTH, MIN_HEIGHT);
        assert!(text_screen.contains("╔╦╗"), "text logo missing without graphics");
        assert!(app.title_images.borrow().is_empty());

        graphics_on(&mut app);
        let screen = render(&app, MIN_WIDTH, MIN_HEIGHT);
        assert!(!screen.contains("╔╦╗"), "text logo drawn under the image: {screen}");
        assert_eq!(app.title_images.borrow().build_count(), 1);

        app.on_key(KeyEvent::from(KeyCode::Char('a')));
        render(&app, MIN_WIDTH, MIN_HEIGHT);
        app.on_key(KeyEvent::from(KeyCode::Esc));
        assert_eq!(app.screen, Screen::Title);
        render(&app, MIN_WIDTH, MIN_HEIGHT);
        render(&app, MIN_WIDTH, MIN_HEIGHT);
        assert_eq!(
            app.title_images.borrow().build_count(),
            1,
            "the logo was rebuilt on returning to the title"
        );
    }

    fn baseline_screens(lang: Lang) -> [(&'static str, App); 4] {
        let title = App::with_lang(lang);

        let mut playing = App::with_lang(lang);
        playing.start();
        for cell in [0, 4, 1, 5] {
            let side = playing.game.to_move;
            let mark = playing.game.mark_for(side);
            playing.game.apply(cell).unwrap();
            playing.log.push((side, mark, cell));
        }
        playing.show_evaluation = true;

        let game_over = completed_app(Side::Human, &[0, 3, 1, 4, 2], Msg::HumanWins.text(lang), lang);

        let mut replay = App::new_replay(replay_record(true), Duration::from_millis(1_500), true, false, lang);
        replay.on_key(KeyEvent::from(KeyCode::Right));
        replay.on_key(KeyEvent::from(KeyCode::Right));

        [("title", title), ("playing", playing), ("game_over", game_over), ("replay", replay)]
    }

    #[test]
    fn about_fits_at_minimum_size_in_both_languages() {
        for lang in [Lang::En, Lang::Ja] {
            let mut app = App::with_lang(lang);
            app.on_key(KeyEvent::from(KeyCode::Char('a')));
            let screen = render(&app, MIN_WIDTH, MIN_HEIGHT);
            for message in [
                Msg::About,
                Msg::AboutDescription,
                Msg::AboutRules,
                Msg::AboutRuleSteps,
                Msg::AboutRuleDraw,
                Msg::AboutDifficulty,
                Msg::AboutEasy,
                Msg::AboutNormal,
                Msg::AboutPerfect,
                Msg::AboutEvaluation,
                Msg::AboutEvalWin,
                Msg::AboutEvalLoss,
                Msg::AboutControls,
                Msg::AboutControlMove,
                Msg::AboutControlAssist,
                Msg::AboutControlSession,
                Msg::AboutBack,
            ] {
                let expected = message.text(lang);
                assert!(screen.contains(expected), "missing {expected:?}: {screen}");
            }
            assert!(screen.contains("https://github.com/akitenkrad/rs-tic-tac-toe"), "{screen}");
            assert!(screen.contains(crate::build_info::short_version()), "{screen}");
            assert_within_width(&screen, MIN_WIDTH);
        }
    }

    #[test]
    fn ui_text_dumps_match_pre_graphics_baseline() {
        let expected = [
            (
                Lang::En,
                [
                    include_str!("../../tests/regression/ui_baseline/en/title.txt"),
                    include_str!("../../tests/regression/ui_baseline/en/playing.txt"),
                    include_str!("../../tests/regression/ui_baseline/en/game_over.txt"),
                    include_str!("../../tests/regression/ui_baseline/en/replay.txt"),
                ],
            ),
            (
                Lang::Ja,
                [
                    include_str!("../../tests/regression/ui_baseline/ja/title.txt"),
                    include_str!("../../tests/regression/ui_baseline/ja/playing.txt"),
                    include_str!("../../tests/regression/ui_baseline/ja/game_over.txt"),
                    include_str!("../../tests/regression/ui_baseline/ja/replay.txt"),
                ],
            ),
        ];

        for (lang, expected) in expected {
            for ((name, app), expected) in baseline_screens(lang).into_iter().zip(expected) {
                let actual = render(&app, MIN_WIDTH, MIN_HEIGHT);
                if name != "title" {
                    assert_eq!(actual, expected, "{lang:?} {name}");
                    continue;
                }

                let actual_lines = actual.lines().collect::<Vec<_>>();
                let expected_lines = expected.lines().collect::<Vec<_>>();
                assert_eq!(actual_lines.len(), expected_lines.len(), "{lang:?} {name}");
                for (line, (actual, expected)) in actual_lines.iter().zip(expected_lines).enumerate() {
                    match line {
                        16 => {
                            let quit_end = expected.find(Msg::Quit.text(lang)).unwrap() + Msg::Quit.text(lang).len();
                            assert_eq!(&actual[..quit_end], &expected[..quit_end], "{lang:?} title action prefix");
                            assert!(actual.contains(Msg::About.text(lang)), "{lang:?} title lacks About: {actual}");
                            let actual_border = Line::raw(&actual[..actual.rfind('│').unwrap()]).width();
                            let expected_border = Line::raw(&expected[..expected.rfind('│').unwrap()]).width();
                            assert_eq!(actual_border, expected_border, "{lang:?} title action border");
                        }
                        23 => {
                            assert_eq!(expected.trim(), "", "{lang:?} baseline title bottom line");
                            assert_eq!(actual.trim(), build_info::short_version(), "{lang:?} title version");
                        }
                        _ => assert_eq!(*actual, expected, "{lang:?} title line {line}"),
                    }
                }
            }
        }
    }

    #[test]
    #[ignore]
    fn dump_screens() {
        for lang in [Lang::En, Lang::Ja] {
            for (name, app) in baseline_screens(lang) {
                println!("=== {lang:?}/{name} ===");
                println!("{}", render(&app, MIN_WIDTH, MIN_HEIGHT));
            }
            let mut about = App::with_lang(lang);
            about.on_key(KeyEvent::from(KeyCode::Char('a')));
            println!("=== {lang:?}/about ===");
            println!("{}", render(&about, MIN_WIDTH, MIN_HEIGHT));
        }
    }

    #[test]
    #[ignore]
    fn plays_one_game_against_cpu() {
        for lang in [Lang::En, Lang::Ja] {
            let mut app = App::with_lang(lang);
            app.first = Side::Cpu;
            app.start();
            let started = std::time::Instant::now();
            while app.screen == Screen::Playing && started.elapsed() < Duration::from_secs(30) {
                if app.human_can_act()
                    && let Some(cell) = app.game.legal_moves().first().copied()
                {
                    app.cursor = cell;
                    app.on_key(KeyEvent::from(KeyCode::Enter));
                }
                app.on_tick();
                let screen = render(&app, MIN_WIDTH, MIN_HEIGHT);
                assert_within_width(&screen, MIN_WIDTH);
                std::thread::sleep(Duration::from_millis(33));
            }
            assert_eq!(app.screen, Screen::GameOver);
            println!("result = {}, moves = {:?}", app.message, app.log);
        }
    }
}
