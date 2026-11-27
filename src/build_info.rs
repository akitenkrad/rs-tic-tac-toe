//! `build.rs` が埋め込む版情報．

use std::sync::LazyLock;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GIT_HASH: &str = env!("RS_TTT_GIT_HASH");

static SHORT_VERSION: LazyLock<String> = LazyLock::new(|| short_version_for(GIT_HASH));

pub fn short_version() -> &'static str {
    SHORT_VERSION.as_str()
}

fn short_version_for(git_hash: &str) -> String {
    if git_hash == "unknown" {
        format!("v{VERSION}")
    } else {
        format!("v{VERSION} ({git_hash})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_omits_unknown_git_hash() {
        assert_eq!(short_version_for("unknown"), format!("v{VERSION}"));
    }

    #[test]
    fn version_wraps_available_git_hash_in_parentheses() {
        assert_eq!(short_version_for("abc1234"), format!("v{VERSION} (abc1234)"));
    }
}
