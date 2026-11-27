//! 画像方式の判定・セル寸法・デモ画像のテストは term-graphics（`graphics` モジュール）に移った．
//! ここにはゲームが埋め込む版情報の確認だけを残す．

#[test]
fn embedded_version_has_the_title_screen_format() {
    let version = rs_tic_tac_toe::build_info::short_version();
    assert!(version.starts_with(concat!("v", env!("CARGO_PKG_VERSION"))), "{version}");
    assert_eq!(version.contains('('), version.contains(')'), "{version}");
}
