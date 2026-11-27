use std::time::Duration;

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use rs_tic_tac_toe::app::{App, Screen};
use rs_tic_tac_toe::game::Side;
use rs_tic_tac_toe::i18n::Lang;
use rs_tic_tac_toe::record::Record;

#[test]
fn title_l_toggles_language_and_updates_default_player_name() {
    let mut app = App::new();
    assert_eq!(app.lang, Lang::En);
    assert_eq!(app.side_name(Side::Human), "You");

    app.on_key(KeyEvent::from(KeyCode::Char('l')));
    assert_eq!(app.lang, Lang::Ja);
    assert_eq!(app.side_name(Side::Human), "あなた");

    app.on_key(KeyEvent::from(KeyCode::Char('l')));
    assert_eq!(app.lang, Lang::En);
}

#[test]
fn replay_l_advances_without_toggling_language() {
    let record = Record {
        first: Side::Human,
        names: [None, None],
        moves: vec![0],
    };
    let mut app = App::new_replay(record, Duration::from_millis(1_500), true, false, Lang::Ja);
    app.on_key(KeyEvent::from(KeyCode::Char('l')));
    assert_eq!(app.lang, Lang::Ja);
    assert_eq!(app.replay().unwrap().position, 1);
}

#[test]
fn title_opens_about_and_about_keys_return_without_quitting() {
    for key in [KeyCode::Esc, KeyCode::Char('a'), KeyCode::Char('q')] {
        let mut app = App::new();
        app.on_key(KeyEvent::from(KeyCode::Char('a')));
        assert_eq!(app.screen, Screen::About);
        app.on_key(KeyEvent::from(key));
        assert_eq!(app.screen, Screen::Title);
        assert!(!app.should_quit, "{key:?} quit from About");
    }
}

#[test]
fn control_c_still_quits_from_about() {
    let mut app = App::new();
    app.on_key(KeyEvent::from(KeyCode::Char('a')));
    app.on_key(KeyEvent::new(KeyCode::Char('c'), ratatui::crossterm::event::KeyModifiers::CONTROL));
    assert!(app.should_quit);
}

#[test]
fn graphics_default_to_off_without_a_terminal_query() {
    let app = App::new();
    assert_eq!(app.graphics.mode, rs_tic_tac_toe::graphics::GraphicsMode::Off);
    assert_eq!(app.graphics.cell_pixels, None);
}
