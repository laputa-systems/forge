//! What this `forge` is: `forge --forge-version` and the toolchains its
//! backend can be built for.

/// The primary stable rustc toolchain Forge builds a backend for.
pub const STABLE_TOOLCHAIN: &str = STABLE_TOOLCHAINS[0];
/// All stable rustc toolchains Forge builds a backend for (primary first).
pub const STABLE_TOOLCHAINS: &[&str] = &["1.100.1", "1.99.1"];

#[derive(Debug, Clone, PartialEq)]
pub struct BuildInfo {
    /// `v<crate version>`.
    pub version: String,
    /// The rustc nightly the backend is built with (`rust-toolchain.toml`).
    pub toolchain: Option<String>,
}

impl BuildInfo {
    pub fn current() -> BuildInfo {
        BuildInfo {
            version: format!("v{}", env!("CARGO_PKG_VERSION")),
            toolchain: toolchain_channel(include_str!("../../../rust-toolchain.toml")),
        }
    }

    /// The first line of [`BuildInfo::describe`]: `forge v0.2.0`.
    pub fn headline(&self) -> String {
        format!("forge {}", self.version)
    }

    pub fn describe(&self) -> String {
        let mut s = self.headline();
        if let Some(tc) = &self.toolchain {
            s += &format!("\ntoolchain {} (stable), {tc}", STABLE_TOOLCHAINS.join(", "));
        }
        s += &format!("\nhost {}", crate::wrapper::HOST_TARGET);
        s
    }
}

/// The `channel = "..."` of a `rust-toolchain.toml`.
pub fn toolchain_channel(toml: &str) -> Option<String> {
    toml.lines().map(str::trim).filter(|l| !l.starts_with('#')).find_map(|l| {
        let rest = l.strip_prefix("channel")?.trim_start().strip_prefix('=')?.trim();
        let v = rest.strip_prefix('"')?.split('"').next()?;
        (!v.is_empty()).then(|| v.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolchain_and_build_info() {
        let toml = "# channel = \"old\"\n[toolchain]\nchannel = \"nightly-2026-11-13\"\ncomponents = []\n";
        assert_eq!(toolchain_channel(toml).as_deref(), Some("nightly-2026-11-13"));
        assert_eq!(toolchain_channel("[toolchain]\n"), None);
        let info = BuildInfo::current();
        assert!(info.version.starts_with('v'));
        assert!(info.toolchain.is_some());
        let desc = info.describe();
        assert_eq!(desc.lines().next(), Some(info.headline().as_str()));
        assert!(desc.contains("1.100.1") && desc.contains("1.99.1"), "{desc}");
    }
}
