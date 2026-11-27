//! 対局の評価の推移（結果画面の帯）と悪手の判定．UI に依存しない．
//!
//! [`position_value`] は «その局面で手番の側» から見た理論値を返す（`game.rs` の
//! `solve_reports_immediate_win_from_movers_viewpoint` と，このモジュールのテスト
//! `position_value_is_from_the_side_to_move` で確かめている）．
//! ここでは手番の側の値を，表示する側（`perspective`）の値に変換して並べる．
//! 3×3 の完全読みは一瞬で終わるので，手ごとにその場で同期に求める．

use crate::game::{Evaluation, Game, Mark, Outcome, Side, position_value};

/// 帯の 1 区画（1 手）．
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TrailPoint {
    /// この手を指した側のマーク．
    pub mover: Mark,
    /// この手を指した後の局面の理論値（`perspective` の側から見た値）．
    /// 終局した局面は実際の結果（勝ち `Win(0)`・負け `Loss(0)`・引き分け `Draw`）．
    pub value: Evaluation,
    /// 悪手か（指した側から見て，指す前より理論値が悪くなった手）．
    pub blunder: bool,
}

/// 勝ち・引き分け・負けの順位（勝ちの手数は見ない）．
fn rank(evaluation: Evaluation) -> u8 {
    match evaluation {
        Evaluation::Win(_) => 2,
        Evaluation::Draw => 1,
        Evaluation::Loss(_) => 0,
    }
}

/// 相手の側から見た値．
pub fn flip(evaluation: Evaluation) -> Evaluation {
    match evaluation {
        Evaluation::Win(plies) => Evaluation::Loss(plies),
        Evaluation::Draw => Evaluation::Draw,
        Evaluation::Loss(plies) => Evaluation::Win(plies),
    }
}

/// 局面の値を `viewer` の側から見た値にする．終局していれば実際の結果，そうでなければ完全読みの理論値．
pub fn value_from(game: &Game, viewer: Mark) -> Evaluation {
    match game.outcome() {
        Some(Outcome::Win { side, .. }) => {
            if game.mark_for(side) == viewer {
                Evaluation::Win(0)
            } else {
                Evaluation::Loss(0)
            }
        }
        Some(Outcome::Draw) => Evaluation::Draw,
        None => {
            // `position_value` は手番の側から見た値．
            let value = position_value(game).expect("the game is not over");
            if game.mark_for(game.to_move) == viewer { value } else { flip(value) }
        }
    }
}

/// 手を指す前と後の値（指した側から見た値）から，悪手かを決める．
/// 勝ち→引き分け/負け，引き分け→負けが悪手．勝ちの手数が延びただけは悪手にしない．
pub fn is_blunder(before: Evaluation, after: Evaluation) -> bool {
    rank(after) < rank(before)
}

/// `history`（`Game::history`）の各手を指した後の局面の理論値を，`perspective` の側から見て並べる．
///
/// 先手（X）は `history` の最初の手の側．`history` が空なら空を返す．
/// 合法でない手に出会ったら，そこまでの点を返す．
pub fn evaluation_trail(history: &[(Side, usize)], perspective: Mark) -> Vec<TrailPoint> {
    let Some(&(first, _)) = history.first() else {
        return Vec::new();
    };
    let mut game = Game::new(first);
    let mut points = Vec::with_capacity(history.len());
    for &(side, cell) in history {
        if side != game.to_move {
            break;
        }
        let mover = game.mark_for(side);
        let before = value_from(&game, mover);
        if game.apply(cell).is_err() {
            break;
        }
        let after = value_from(&game, mover);
        points.push(TrailPoint {
            mover,
            value: if mover == perspective { after } else { flip(after) },
            blunder: is_blunder(before, after),
        });
    }
    points
}

/// 悪手の数（X・O の順）．
pub fn blunder_counts(points: &[TrailPoint]) -> (usize, usize) {
    points
        .iter()
        .filter(|point| point.blunder)
        .fold((0, 0), |(x, o), point| match point.mover {
            Mark::X => (x + 1, o),
            Mark::O => (x, o + 1),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn played(first: Side, moves: &[usize]) -> Game {
        let mut game = Game::new(first);
        for &cell in moves {
            game.apply(cell).unwrap();
        }
        game
    }

    #[test]
    fn position_value_is_from_the_side_to_move() {
        // X が 0・1，O が 3・4．手番の X は 2 で勝てる．
        let x_to_move = played(Side::Human, &[0, 3, 1, 4]);
        assert_eq!(x_to_move.mark_for(x_to_move.to_move), Mark::X);
        assert_eq!(position_value(&x_to_move), Some(Evaluation::Win(1)));
        assert_eq!(value_from(&x_to_move, Mark::X), Evaluation::Win(1));
        assert_eq!(value_from(&x_to_move, Mark::O), Evaluation::Loss(1));

        // O の手番で，X が 2 で勝つ形が残る（O は 2 を塞いでも 5 も塞げない）．
        let o_to_move = played(Side::Cpu, &[0, 4, 1, 8, 6]);
        assert_eq!(o_to_move.mark_for(o_to_move.to_move), Mark::O);
        assert!(matches!(position_value(&o_to_move), Some(Evaluation::Loss(_))));
        assert!(matches!(value_from(&o_to_move, Mark::X), Evaluation::Win(_)));
    }

    #[test]
    fn terminal_positions_use_the_actual_result() {
        let won = played(Side::Human, &[0, 3, 1, 4, 2]);
        assert_eq!(value_from(&won, Mark::X), Evaluation::Win(0));
        assert_eq!(value_from(&won, Mark::O), Evaluation::Loss(0));
        let drawn = played(Side::Human, &[0, 1, 2, 4, 3, 5, 7, 6, 8]);
        assert_eq!(drawn.outcome(), Some(Outcome::Draw));
        assert_eq!(value_from(&drawn, Mark::X), Evaluation::Draw);
    }

    #[test]
    fn blunder_compares_results_not_lengths() {
        assert!(is_blunder(Evaluation::Win(1), Evaluation::Draw));
        assert!(is_blunder(Evaluation::Win(3), Evaluation::Loss(2)));
        assert!(is_blunder(Evaluation::Draw, Evaluation::Loss(4)));
        assert!(!is_blunder(Evaluation::Win(1), Evaluation::Win(5)));
        assert!(!is_blunder(Evaluation::Draw, Evaluation::Draw));
        assert!(!is_blunder(Evaluation::Loss(2), Evaluation::Loss(0)));
        assert!(!is_blunder(Evaluation::Loss(2), Evaluation::Win(0)));
    }

    #[test]
    fn empty_history_gives_an_empty_trail() {
        assert!(evaluation_trail(&[], Mark::X).is_empty());
        assert_eq!(blunder_counts(&[]), (0, 0));
    }
}
