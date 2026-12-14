//! What this `forge` is: `forge --forge-version` and the toolchains its
//! backend can be built for.

#[derive(Debug, Clone, PartialEq)]
pub struct BuildInfo {
    /// `v<crate version>`.
    pub version: String,
    /// The rustc nightly this `forge` was built with.
    pub toolchain: Option<String>,
}

impl BuildInfo {
    pub fn current() -> BuildInfo {
        BuildInfo {
            version: format!("v{}", env!("CARGO_PKG_VERSION")),
            // rustup sets `RUSTUP_TOOLCHAIN` while it builds, and a release
            // build overrides the pin with it.
            toolchain: dated_nightly(option_env!("RUSTUP_TOOLCHAIN"))
                .or_else(|| toolchain_channel(include_str!("../../../rust-toolchain.toml"))),
        }
    }

    /// The first line of [`BuildInfo::describe`]: `forge v0.2.0`.
    pub fn headline(&self) -> String {
        format!("forge {}", self.version)
    }

    pub fn describe(&self) -> String {
        let mut s = self.headline();
        if let Some(tc) = &self.toolchain {
            s += &format!("\ntoolchain {tc}");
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

/// `nightly-YYYY-MM-DD`, without the host triple a rustup toolchain name has.
fn dated_nightly(toolchain: Option<&str>) -> Option<String> {
    let name = toolchain?.get(.."nightly-YYYY-MM-DD".len())?;
    let date = name.strip_prefix("nightly-")?;
    date.bytes().all(|b| b.is_ascii_digit() || b == b'-').then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolchain_and_build_info() {
        let toml = "# channel = \"old\"\n[toolchain]\nchannel = \"nightly-2026-11-13\"\ncomponents = []\n";
        assert_eq!(toolchain_channel(toml).as_deref(), Some("nightly-2026-11-13"));
        assert_eq!(toolchain_channel("[toolchain]\n"), None);
        let release = Some("nightly-2026-11-09-x86_64-unknown-linux-musl");
        assert_eq!(dated_nightly(release).as_deref(), Some("nightly-2026-11-09"));
        assert_eq!(dated_nightly(Some("nightly-x86_64-unknown-linux-gnu")), None);
        assert_eq!(dated_nightly(Some("stable")), None);
        let info = BuildInfo::current();
        assert!(info.version.starts_with('v'));
        assert!(info.toolchain.is_some());
        let desc = info.describe();
        assert_eq!(desc.lines().next(), Some(info.headline().as_str()));
        assert_eq!(desc.lines().nth(1), Some(format!("toolchain {}", info.toolchain.unwrap()).as_str()));
    }
}
