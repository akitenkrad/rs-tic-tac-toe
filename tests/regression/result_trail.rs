//! 結果画面の評価の推移の帯（`analysis::evaluation_trail`）の値と悪手の判定．

use std::path::PathBuf;

use rs_tic_tac_toe::analysis::{TrailPoint, blunder_counts, evaluation_trail, flip, is_blunder};
use rs_tic_tac_toe::game::{Evaluation, Game, Mark, Outcome, Side, position_value};
use rs_tic_tac_toe::record::{Record, parse};

const RECORDS: [&str; 3] = ["perfect-draw.tttrec", "x-wins.tttrec", "unfinished.tttrec"];

fn record(name: &str) -> Record {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/records").join(name);
    parse(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

fn final_game(record: &Record) -> Game {
    record.game_at(record.moves.len()).unwrap()
}

/// `position_value`（手番の側から見た値）を `viewer` の側から見た値に直す．終局なら実際の結果．
fn expected_value(game: &Game, viewer: Mark) -> Evaluation {
    match position_value(game) {
        Some(value) if game.mark_for(game.to_move) == viewer => value,
        Some(value) => flip(value),
        None => match game.outcome().expect("position_value is None only when the game is over") {
            Outcome::Win { side, .. } if game.mark_for(side) == viewer => Evaluation::Win(0),
            Outcome::Win { .. } => Evaluation::Loss(0),
            Outcome::Draw => Evaluation::Draw,
        },
    }
}

fn trail_of(name: &str, perspective: Mark) -> Vec<TrailPoint> {
    evaluation_trail(&final_game(&record(name)).history, perspective)
}

#[test]
fn trail_values_match_position_value_ply_by_ply_from_both_sides() {
    for name in RECORDS {
        let record = record(name);
        let game = final_game(&record);
        for perspective in [Mark::X, Mark::O] {
            let points = evaluation_trail(&game.history, perspective);
            assert_eq!(points.len(), record.moves.len(), "{name} {perspective:?}");
            for (index, point) in points.iter().enumerate() {
                let before = record.game_at(index).unwrap();
                let after = record.game_at(index + 1).unwrap();
                let mover = before.mark_for(before.to_move);
                assert_eq!(point.mover, mover, "{name} ply {}", index + 1);
                assert_eq!(
                    point.value,
                    expected_value(&after, perspective),
                    "{name} {perspective:?} ply {}",
                    index + 1
                );
                let blunder = is_blunder(expected_value(&before, mover), expected_value(&after, mover));
                assert_eq!(point.blunder, blunder, "{name} ply {}", index + 1);
            }
        }
    }
}

#[test]
fn finished_records_end_with_the_actual_result() {
    let draw = trail_of("perfect-draw.tttrec", Mark::X);
    assert_eq!(draw.last().unwrap().value, Evaluation::Draw);
    let draw_o = trail_of("perfect-draw.tttrec", Mark::O);
    assert_eq!(draw_o.last().unwrap().value, Evaluation::Draw);

    let x_wins = record("x-wins.tttrec");
    assert!(matches!(final_game(&x_wins).outcome(), Some(Outcome::Win { side: Side::Human, .. })));
    assert_eq!(trail_of("x-wins.tttrec", Mark::X).last().unwrap().value, Evaluation::Win(0));
    assert_eq!(trail_of("x-wins.tttrec", Mark::O).last().unwrap().value, Evaluation::Loss(0));

    // 終わっていない棋譜の最後の点は理論値（実際の結果ではない）．
    let unfinished = record("unfinished.tttrec");
    let game = final_game(&unfinished);
    assert!(game.outcome().is_none());
    assert_eq!(
        trail_of("unfinished.tttrec", Mark::X).last().unwrap().value,
        expected_value(&game, Mark::X)
    );
}

#[test]
fn perfect_draw_has_no_blunders_and_x_wins_has_one_by_o() {
    for perspective in [Mark::X, Mark::O] {
        assert_eq!(blunder_counts(&trail_of("perfect-draw.tttrec", perspective)), (0, 0));
        // x-wins: a1 b2 c3 c1 a3 a2 b3．O の c1（4 手目）は引き分けから負けにする手．
        let points = trail_of("x-wins.tttrec", perspective);
        assert_eq!(blunder_counts(&points), (0, 1));
        let blunders = points
            .iter()
            .enumerate()
            .filter(|(_, point)| point.blunder)
            .map(|(index, _)| index + 1)
            .collect::<Vec<_>>();
        assert_eq!(blunders, vec![4]);
    }
    let x_wins = record("x-wins.tttrec");
    let before = x_wins.game_at(3).unwrap();
    let after = x_wins.game_at(4).unwrap();
    assert_eq!(position_value(&before), Some(Evaluation::Draw), "O to move before c1");
    assert!(matches!(position_value(&after), Some(Evaluation::Win(_))), "X to move after c1 wins");
}

fn played(moves: &[usize]) -> Game {
    let mut game = Game::new(Side::Human);
    for &cell in moves {
        game.apply(cell).unwrap();
    }
    game
}

#[test]
fn win_to_draw_is_a_blunder_but_a_slower_win_is_not() {
    // X が 0・1，O が 4・7．X は 2 で即勝ち（Win(1)），3 でも勝ち（Win(3)），5 では引き分け．
    let start = [0, 4, 1, 7];
    let game = played(&start);
    assert_eq!(position_value(&game), Some(Evaluation::Win(1)));
    let solved = rs_tic_tac_toe::game::solve(&game);
    assert_eq!(solved[3], Some(Evaluation::Win(3)));
    assert_eq!(solved[5], Some(Evaluation::Draw));

    let slower = evaluation_trail(&played(&[0, 4, 1, 7, 3]).history, Mark::X);
    let last = slower.last().unwrap();
    assert_eq!(last.mover, Mark::X);
    assert!(matches!(last.value, Evaluation::Win(_)));
    assert!(!last.blunder, "a slower win is not a blunder");

    let drawn = evaluation_trail(&played(&[0, 4, 1, 7, 5]).history, Mark::X);
    let last = drawn.last().unwrap();
    assert_eq!(last.value, Evaluation::Draw);
    assert!(last.blunder, "throwing a win away is a blunder");
    // O の 7（4 手目）も 2 を塞がない悪手なので，O にも 1 つ数える．
    assert_eq!(blunder_counts(&drawn), (1, 1));
}
