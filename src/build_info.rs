//! `build.rs` が埋め込む版情報．整形は [`term_graphics::version::short_version_for`] に任せる．

use std::sync::LazyLock;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GIT_HASH: &str = env!("RS_TTT_GIT_HASH");

static SHORT_VERSION: LazyLock<String> = LazyLock::new(|| term_graphics::version::short_version_for(VERSION, GIT_HASH));

pub fn short_version() -> &'static str {
    SHORT_VERSION.as_str()
}
