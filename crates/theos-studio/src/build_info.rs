//! What `--version` of the binaries prints: version, commit, data model and generator protocol.

use std::fmt;

/// The generator protocol version the editor speaks (`docs/generators.md`, protocol 1).
pub use theos_gen_protocol::PROTOCOL as GENERATOR_PROTOCOL;

/// The facts a binary reports about its build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildInfo {
    /// The binary's name, `theos` or `theos-mcp`.
    pub binary: &'static str,
    /// The crate version (`CARGO_PKG_VERSION`).
    pub version: &'static str,
    /// The commit the binary was built from, or `unknown`.
    pub commit: &'static str,
    /// The data model's `schema_version`.
    pub schema_version: i64,
    /// The generator protocol version.
    pub generator_protocol: u32,
}

/// The [`BuildInfo`] of the binary `binary` at `version`, built from `commit`.
#[must_use]
pub fn build_info(binary: &'static str, version: &'static str, commit: &'static str) -> BuildInfo {
    BuildInfo {
        binary,
        version,
        commit,
        schema_version: theos_content::SCHEMA_VERSION,
        generator_protocol: GENERATOR_PROTOCOL,
    }
}

impl BuildInfo {
    /// [`Display`](fmt::Display) without the binary's name in front of the version: clap's
    /// `long_version`, to which clap adds the name itself.
    #[must_use]
    pub fn long_version(&self) -> String {
        format!(
            "{}
commit {}
schema_version {}
generator protocol {}",
            self.version, self.commit, self.schema_version, self.generator_protocol
        )
    }
}

impl fmt::Display for BuildInfo {
    /// Four lines, without a trailing newline.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.binary, self.long_version())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_has_four_lines_in_order() {
        let info = build_info("theos", "0.1.0-rc.1", "abc");
        assert_eq!(
            info.to_string(),
            "theos 0.1.0-rc.1\ncommit abc\nschema_version 1\ngenerator protocol 1"
        );
    }

    #[test]
    fn long_version_is_display_without_the_binary_name() {
        let info = build_info("theos", "0.1.0-rc.1", "abc");
        assert_eq!(format!("theos {}", info.long_version()), info.to_string());
    }
}
