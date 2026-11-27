use std::fmt::Write as _;
use std::io::{self, IsTerminal as _, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::{Hide, Show};
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use ratatui::layout::{Alignment, Constraint, Layout, Rect, Size};
use ratatui::widgets::Paragraph;
use ratatui_image::{Image as TerminalImage, Resize};
use rs_tic_tac_toe::app::App;
use rs_tic_tac_toe::game::{Game, Mark, Outcome};
use rs_tic_tac_toe::graphics::{self, GraphicsMode, GraphicsPreference, TerminalPixelSize};
use rs_tic_tac_toe::i18n::{Lang, Msg};
use rs_tic_tac_toe::record::Record;
use rs_tic_tac_toe::{record, ui};

const TICK: Duration = Duration::from_millis(33);
const DEFAULT_REPLAY_INTERVAL_MS: u64 = 1_500;

#[derive(Debug, Parser)]
#[command(name = "rs-tic-tac-toe")]
struct Cli {
    /// Directory used when saving records from a normal game.
    #[arg(long, default_value = ".")]
    record_dir: PathBuf,

    /// Display language.
    #[arg(long, default_value = "en", global = true, value_parser = parse_lang)]
    lang: Lang,

    /// Terminal image protocol.
    #[arg(long, default_value = "auto", global = true)]
    graphics: GraphicsPreference,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Report terminal graphics support and show a test image when available.
    Graphics,

    /// Replay a .tttrec game record.
    Replay {
        /// Record file, or - to read from standard input.
        file: PathBuf,

        /// Automatic playback interval in milliseconds.
        #[arg(long, default_value_t = DEFAULT_REPLAY_INTERVAL_MS)]
        interval: u64,

        /// Start playback paused.
        #[arg(long)]
        paused: bool,

        /// Exit three seconds after reaching a finished record's end.
        #[arg(long)]
        exit_on_end: bool,

        /// Print the replay as text instead of starting the TUI.
        #[arg(long)]
        print: bool,
    },
}

fn main() -> ExitCode {
    match execute(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rs-tic-tac-toe: {error}");
            ExitCode::from(1)
        }
    }
}

fn execute(cli: Cli) -> Result<(), String> {
    let lang = cli.lang;
    match cli.command {
        None => {
            let mut app = App::with_lang(lang);
            app.set_record_dir(cli.record_dir);
            run_tui(app, cli.graphics).map_err(|error| error.to_string())
        }
        Some(Command::Graphics) => run_graphics_command(cli.graphics, lang).map_err(|error| error.to_string()),
        Some(Command::Replay {
            file,
            interval,
            paused,
            exit_on_end,
            print,
        }) => {
            let text = read_record_text(&file)?;
            let record = record::parse(&text).map_err(|error| format!("{}: {error}", file.display()))?;
            if print {
                io::stdout()
                    .write_all(format_replay(&record, lang).as_bytes())
                    .map_err(|error| format!("failed to write replay: {error}"))?;
                return Ok(());
            }
            let app = App::new_replay(record, Duration::from_millis(interval), paused, exit_on_end, lang);
            run_tui(app, cli.graphics).map_err(|error| error.to_string())
        }
    }
}

fn read_record_text(path: &Path) -> Result<String, String> {
    if path.as_os_str() == "-" {
        let mut text = String::new();
        io::stdin()
            .read_to_string(&mut text)
            .map_err(|error| format!("failed to read stdin: {error}"))?;
        Ok(text)
    } else {
        std::fs::read_to_string(path).map_err(|error| format!("failed to read {}: {error}", path.display()))
    }
}

fn parse_lang(value: &str) -> Result<Lang, String> {
    Lang::from_str(value).ok_or_else(|| "language must be 'en' or 'ja'".into())
}

fn format_replay(record: &Record, lang: Lang) -> String {
    let mut output = String::new();
    let mut game = Game::new(record.first);
    for (index, &cell) in record.moves.iter().enumerate() {
        let side = game.to_move;
        let mark = game.mark_for(side);
        game.apply(cell).expect("parsed record moves are legal");
        let _ = writeln!(
            output,
            "{}",
            lang.move_line(
                index + 1,
                record.name(side, lang),
                mark_label(mark),
                &rs_tic_tac_toe::game::cell_name(cell)
            )
        );
        output.push_str(&format_board(&game));
    }
    match game.outcome() {
        Some(Outcome::Win { side, .. }) => {
            let _ = writeln!(output, "{}", lang.winner_line(record.name(side, lang)));
        }
        Some(Outcome::Draw) => {
            output.push_str(Msg::ResultDraw.text(lang));
            output.push('\n');
        }
        None => {
            output.push_str(Msg::ResultUnfinished.text(lang));
            output.push('\n');
        }
    }
    output
}

fn format_board(game: &Game) -> String {
    let mut output = String::new();
    for row in 0..3 {
        for col in 0..3 {
            if col > 0 {
                output.push(' ');
            }
            output.push(match game.board[row * 3 + col] {
                Some(Mark::X) => 'X',
                Some(Mark::O) => 'O',
                None => '.',
            });
        }
        output.push('\n');
    }
    output
}

fn mark_label(mark: Mark) -> &'static str {
    match mark {
        Mark::X => "X",
        Mark::O => "O",
    }
}

trait CleanupActions {
    fn delete_kitty_images(&mut self) -> io::Result<()>;
    fn leave_screen_and_show_cursor(&mut self) -> io::Result<()>;
    fn disable_raw_mode(&mut self) -> io::Result<()>;

    /// True when someone else (the panic hook) has already restored the terminal.
    fn restored_elsewhere(&self) -> bool {
        false
    }

    /// Called once the guard has restored the terminal itself.
    fn mark_restored(&mut self) {}

    /// Tells the panic hook whether kitty images must be deleted.
    fn set_kitty_active(&mut self, _active: bool) {}
}

/// Set while the alternate screen is active and the panic hook still has to restore it.
static TERMINAL_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Set while kitty images may be on the alternate screen.
static KITTY_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Restores the terminal before the panic message is printed, in the same order as
/// `TerminalGuard::restore` (delete kitty images on the alternate screen, leave it, leave raw mode).
/// Without this, the default hook prints the message on the alternate screen and it is lost.
fn install_panic_hook() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            // A panic in a worker thread does not end the TUI.
            let on_main_thread = std::thread::current().name() == Some("main");
            if on_main_thread && TERMINAL_ACTIVE.swap(false, Ordering::SeqCst) {
                let mut cleanup = CrosstermCleanup;
                if KITTY_ACTIVE.load(Ordering::SeqCst) {
                    let _ = cleanup.delete_kitty_images();
                }
                let _ = cleanup.leave_screen_and_show_cursor();
                let _ = CleanupActions::disable_raw_mode(&mut cleanup);
            }
            previous(info);
        }));
    });
}

struct CrosstermCleanup;

impl CleanupActions for CrosstermCleanup {
    fn restored_elsewhere(&self) -> bool {
        !TERMINAL_ACTIVE.load(Ordering::SeqCst)
    }

    fn mark_restored(&mut self) {
        TERMINAL_ACTIVE.store(false, Ordering::SeqCst);
    }

    fn set_kitty_active(&mut self, active: bool) {
        KITTY_ACTIVE.store(active, Ordering::SeqCst);
    }

    fn delete_kitty_images(&mut self) -> io::Result<()> {
        let mut stdout = io::stdout();
        stdout.write_all(b"\x1b_Ga=d,d=A\x1b\\")?;
        stdout.flush()
    }

    fn leave_screen_and_show_cursor(&mut self) -> io::Result<()> {
        execute!(io::stdout(), LeaveAlternateScreen, Show)
    }

    fn disable_raw_mode(&mut self) -> io::Result<()> {
        disable_raw_mode()
    }
}

struct TerminalGuard<C: CleanupActions> {
    cleanup: C,
    raw_active: bool,
    screen_active: bool,
    graphics_mode: GraphicsMode,
    restored: bool,
}

impl<C: CleanupActions> TerminalGuard<C> {
    fn new(cleanup: C, raw_active: bool) -> Self {
        Self {
            cleanup,
            raw_active,
            screen_active: false,
            graphics_mode: GraphicsMode::Off,
            restored: false,
        }
    }

    #[cfg(test)]
    fn for_test(cleanup: C, graphics_mode: GraphicsMode) -> Self {
        Self {
            cleanup,
            raw_active: true,
            screen_active: true,
            graphics_mode,
            restored: false,
        }
    }

    fn set_graphics_mode(&mut self, graphics_mode: GraphicsMode) {
        self.graphics_mode = graphics_mode;
        self.cleanup.set_kitty_active(graphics_mode == GraphicsMode::Kitty);
    }

    fn restore(&mut self) -> io::Result<()> {
        if self.restored {
            return Ok(());
        }
        self.restored = true;
        if self.screen_active && self.cleanup.restored_elsewhere() {
            // The panic hook already ran the same steps; only raw mode may remain.
            return if self.raw_active { self.cleanup.disable_raw_mode() } else { Ok(()) };
        }
        let mut first_error = None;
        if self.screen_active
            && self.graphics_mode == GraphicsMode::Kitty
            && let Err(error) = self.cleanup.delete_kitty_images()
        {
            first_error = Some(error);
        }
        if self.screen_active {
            remember_cleanup_error(&mut first_error, self.cleanup.leave_screen_and_show_cursor());
        }
        if self.raw_active {
            remember_cleanup_error(&mut first_error, self.cleanup.disable_raw_mode());
        }
        self.cleanup.mark_restored();
        first_error.map_or(Ok(()), Err)
    }
}

impl<C: CleanupActions> Drop for TerminalGuard<C> {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

fn remember_cleanup_error(first_error: &mut Option<io::Error>, result: io::Result<()>) {
    if first_error.is_none()
        && let Err(error) = result
    {
        *first_error = Some(error);
    }
}

fn init_terminal() -> io::Result<(ratatui::DefaultTerminal, TerminalGuard<CrosstermCleanup>)> {
    install_panic_hook();
    enable_raw_mode()?;
    let mut terminal_guard = TerminalGuard::new(CrosstermCleanup, true);
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, Hide)?;
    terminal_guard.screen_active = true;
    TERMINAL_ACTIVE.store(true, Ordering::SeqCst);
    let terminal = Terminal::new(CrosstermBackend::new(stdout))?;
    Ok((terminal, terminal_guard))
}

fn run_tui(mut app: App, preference: GraphicsPreference) -> io::Result<()> {
    let (mut terminal, mut terminal_guard) = init_terminal()?;
    // The query runs after raw mode starts and before the event loop reads input.
    let detected = graphics::detect_stdio(preference, None);
    terminal_guard.set_graphics_mode(detected.result.mode);
    app.set_graphics_detection(detected.result);
    let result = run(&mut terminal, app);
    terminal_guard.restore()?;
    result
}

fn run(terminal: &mut ratatui::DefaultTerminal, mut app: App) -> io::Result<()> {
    let mut last_tick = Instant::now();
    while !app.should_quit {
        terminal.draw(|frame| ui::draw(frame, &app))?;
        let timeout = TICK.saturating_sub(last_tick.elapsed());
        if event::poll(timeout)? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => app.on_key(key),
                Event::Resize(_, _) => {
                    if let Ok(size) = ratatui::crossterm::terminal::window_size() {
                        app.update_graphics_cell_pixels(TerminalPixelSize {
                            columns: size.columns,
                            rows: size.rows,
                            width: size.width,
                            height: size.height,
                        });
                    }
                }
                _ => {}
            }
        }
        if last_tick.elapsed() >= TICK {
            app.on_tick();
            last_tick = Instant::now();
        }
    }
    Ok(())
}

fn run_graphics_command(preference: GraphicsPreference, lang: Lang) -> io::Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        let detected = graphics::detect_stdio(preference, None);
        print_graphics_report(&detected, lang);
        return Ok(());
    }

    let (mut terminal, mut terminal_guard) = init_terminal()?;
    // The query runs in raw mode before this command starts reading events.
    let detected = graphics::detect_stdio(preference, None);
    terminal_guard.set_graphics_mode(detected.result.mode);
    let result = show_graphics_demo(&mut terminal, &detected, lang);
    terminal_guard.restore()?;
    print_graphics_report(&detected, lang);
    result
}

fn show_graphics_demo(terminal: &mut ratatui::DefaultTerminal, detected: &graphics::RuntimeDetection, lang: Lang) -> io::Result<()> {
    let size = terminal.size()?;
    let columns = size.width.saturating_sub(4).clamp(1, 40);
    let rows = size.height.saturating_sub(8).clamp(1, 12);
    let protocol = if let (Some(cell), Some(picker)) = (detected.result.cell_pixels, detected.picker.as_ref()) {
        let image = graphics::make_demo_image(cell, columns, rows);
        Some(
            picker
                .new_protocol(image, Size::new(columns, rows), Resize::Fit(None))
                .map_err(io::Error::other)?,
        )
    } else {
        None
    };

    loop {
        terminal.draw(|frame| {
            let [report, demo, hint] = Layout::vertical([Constraint::Length(4), Constraint::Fill(1), Constraint::Length(1)]).areas(frame.area());
            frame.render_widget(Paragraph::new(graphics_report_lines(detected, lang).join("\n")), report);
            if let Some(protocol) = protocol.as_ref() {
                let area = Rect::new(
                    demo.x + demo.width.saturating_sub(columns) / 2,
                    demo.y + demo.height.saturating_sub(rows) / 2,
                    columns,
                    rows,
                );
                frame.render_widget(TerminalImage::new(protocol), area);
            } else {
                let message = format!("{} ({})", Msg::GraphicsUnavailable.text(lang), detected.result.reason.text(lang));
                frame.render_widget(Paragraph::new(message).alignment(Alignment::Center), demo);
            }
            frame.render_widget(Paragraph::new(Msg::GraphicsDemoHint.text(lang)).alignment(Alignment::Center), hint);
        })?;
        if let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            return Ok(());
        }
    }
}

fn graphics_report_lines(detected: &graphics::RuntimeDetection, lang: Lang) -> Vec<String> {
    let cell = detected
        .result
        .cell_pixels
        .map_or_else(|| "-".to_owned(), |value| format!("{}x{} px", value.width, value.height));
    vec![
        format!("{}: {}", Msg::GraphicsModeLabel.text(lang), detected.result.mode),
        format!("{}: {cell}", Msg::GraphicsCellPixelsLabel.text(lang)),
        format!("{}: {}", Msg::GraphicsReasonLabel.text(lang), detected.result.reason.text(lang)),
    ]
}

fn print_graphics_report(detected: &graphics::RuntimeDetection, lang: Lang) {
    for line in graphics_report_lines(detected, lang) {
        println!("{line}");
    }
    let present = Msg::Yes.text(lang);
    let absent = Msg::No.text(lang);
    println!("TERM: {}", detected.environment.term.as_deref().unwrap_or("-"));
    println!("TERM_PROGRAM: {}", detected.environment.term_program.as_deref().unwrap_or("-"));
    println!("tmux: {}", if detected.environment.in_tmux { present } else { absent });
    println!("screen: {}", if detected.environment.in_screen { present } else { absent });
    println!("SSH: {}", if detected.environment.ssh { present } else { absent });
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use rs_tic_tac_toe::game::Side;
    use rs_tic_tac_toe::i18n::Lang;
    use rs_tic_tac_toe::record::{Record, parse};
    use std::path::PathBuf;

    #[test]
    fn cli_defaults_to_normal_play_in_current_directory() {
        let cli = Cli::try_parse_from(["rs-tic-tac-toe"]).unwrap();
        assert_eq!(cli.record_dir, PathBuf::from("."));
        assert_eq!(cli.lang, Lang::En);
        assert_eq!(cli.graphics, GraphicsPreference::Auto);
        assert!(cli.command.is_none());
    }

    #[test]
    fn graphics_is_global_for_normal_replay_and_diagnostics() {
        let normal = Cli::try_parse_from(["rs-tic-tac-toe", "--graphics", "kitty"]).unwrap();
        assert_eq!(normal.graphics, GraphicsPreference::Kitty);

        let replay = Cli::try_parse_from(["rs-tic-tac-toe", "replay", "game.tttrec", "--graphics", "off"]).unwrap();
        assert_eq!(replay.graphics, GraphicsPreference::Off);

        let diagnostics = Cli::try_parse_from(["rs-tic-tac-toe", "graphics", "--graphics", "sixel"]).unwrap();
        assert_eq!(diagnostics.graphics, GraphicsPreference::Sixel);
        assert!(matches!(diagnostics.command, Some(Command::Graphics)));

        assert!(Cli::try_parse_from(["rs-tic-tac-toe", "--graphics", "halfblocks"]).is_err());
    }

    #[test]
    fn replay_cli_defaults_and_all_options() {
        let cli = Cli::try_parse_from(["rs-tic-tac-toe", "replay", "game.tttrec"]).unwrap();
        let Some(Command::Replay {
            interval,
            paused,
            exit_on_end,
            print,
            ..
        }) = cli.command
        else {
            panic!("expected replay command");
        };
        assert_eq!(interval, 1_500);
        assert!(!paused);
        assert!(!exit_on_end);
        assert!(!print);

        let cli = Cli::try_parse_from([
            "rs-tic-tac-toe",
            "--record-dir",
            "records",
            "replay",
            "-",
            "--interval",
            "250",
            "--paused",
            "--exit-on-end",
            "--print",
            "--lang",
            "ja",
        ])
        .unwrap();
        assert_eq!(cli.record_dir, PathBuf::from("records"));
        assert_eq!(cli.lang, Lang::Ja);
        let Some(Command::Replay {
            file,
            interval,
            paused,
            exit_on_end,
            print,
        }) = cli.command
        else {
            panic!("expected replay command");
        };
        assert_eq!(file, PathBuf::from("-"));
        assert_eq!(interval, 250);
        assert!(paused && exit_on_end && print);
    }

    #[test]
    fn print_replay_contains_each_move_board_and_final_result() {
        let record = Record {
            first: Side::Human,
            names: [Some("Alice".into()), Some("Bob".into())],
            moves: vec![0, 3, 1, 4, 2],
        };
        let english = format_replay(&record, Lang::En);
        assert!(english.contains("Move 1: Alice X a1"), "{english}");
        assert!(english.contains("X . .\n. . .\n. . ."), "{english}");
        assert!(english.contains("Move 2: Bob O a2"), "{english}");
        assert!(english.contains("Winner: Alice"), "{english}");

        let japanese = format_replay(&record, Lang::Ja);
        assert!(japanese.contains("手数 1: Alice X a1"), "{japanese}");
        assert!(japanese.contains("勝者: Alice"), "{japanese}");
    }

    #[test]
    fn print_replay_distinguishes_draw_and_unfinished() {
        let draw = Record {
            first: Side::Human,
            names: [Some("Alice".into()), Some("Bob".into())],
            moves: vec![0, 1, 2, 4, 3, 5, 7, 6, 8],
        };
        assert!(format_replay(&draw, Lang::En).ends_with("Result: draw\n"));
        assert!(format_replay(&draw, Lang::Ja).ends_with("結果: 引き分け\n"));

        let unfinished = Record {
            first: Side::Cpu,
            names: [Some("Alice".into()), Some("Bob".into())],
            moves: vec![4, 0],
        };
        assert!(format_replay(&unfinished, Lang::En).ends_with("Result: unfinished\n"));
        assert!(format_replay(&unfinished, Lang::Ja).ends_with("結果: 未終局\n"));

        let defaults = parse("a1\n").unwrap();
        assert!(format_replay(&defaults, Lang::En).starts_with("Move 1: You X a1\n"));
        assert!(format_replay(&defaults, Lang::Ja).starts_with("手数 1: あなた X a1\n"));
    }

    #[test]
    fn record_dir_is_not_a_replay_option() {
        assert!(Cli::try_parse_from(["rs-tic-tac-toe", "replay", "game.tttrec", "--record-dir", "x"]).is_err());
    }

    #[derive(Clone)]
    struct RecordingCleanup(std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>);

    struct RestoredByHook(RecordingCleanup);

    impl CleanupActions for RestoredByHook {
        fn delete_kitty_images(&mut self) -> io::Result<()> {
            self.0.delete_kitty_images()
        }

        fn leave_screen_and_show_cursor(&mut self) -> io::Result<()> {
            self.0.leave_screen_and_show_cursor()
        }

        fn disable_raw_mode(&mut self) -> io::Result<()> {
            self.0.disable_raw_mode()
        }

        fn restored_elsewhere(&self) -> bool {
            true
        }
    }

    #[test]
    fn terminal_guard_does_not_delete_kitty_images_again_after_panic_hook() {
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let mut guard = TerminalGuard::for_test(RestoredByHook(RecordingCleanup(events.clone())), GraphicsMode::Kitty);
        guard.restore().unwrap();
        guard.restore().unwrap();
        assert_eq!(*events.borrow(), ["raw-off"]);
    }

    impl CleanupActions for RecordingCleanup {
        fn delete_kitty_images(&mut self) -> io::Result<()> {
            self.0.borrow_mut().push("delete");
            Ok(())
        }

        fn leave_screen_and_show_cursor(&mut self) -> io::Result<()> {
            self.0.borrow_mut().push("leave");
            Ok(())
        }

        fn disable_raw_mode(&mut self) -> io::Result<()> {
            self.0.borrow_mut().push("raw-off");
            Ok(())
        }
    }

    #[test]
    fn terminal_guard_deletes_kitty_images_before_restoring_and_only_once() {
        for (mode, expected) in [
            (GraphicsMode::Kitty, vec!["delete", "leave", "raw-off"]),
            (GraphicsMode::Sixel, vec!["leave", "raw-off"]),
            (GraphicsMode::Iterm2, vec!["leave", "raw-off"]),
            (GraphicsMode::Off, vec!["leave", "raw-off"]),
        ] {
            let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let mut guard = TerminalGuard::for_test(RecordingCleanup(events.clone()), mode);
            guard.restore().unwrap();
            guard.restore().unwrap();
            assert_eq!(*events.borrow(), expected, "{mode:?}");
        }
    }

    #[test]
    fn terminal_guard_restores_during_panic_unwind() {
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let cleanup = RecordingCleanup(events.clone());
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = TerminalGuard::for_test(cleanup, GraphicsMode::Kitty);
            panic!("test panic");
        }));
        assert!(result.is_err());
        assert_eq!(*events.borrow(), ["delete", "leave", "raw-off"]);
    }
}
