//! What a library's rlib records of its whole-program module (the
//! `.forge-lto` file next to it), and whether the file still agrees.
//!
//! An rlib with native code defines a symbol with the length and digest of
//! the module file ([`ModuleRecord`]). An rlib whose native code is deferred
//! names the module's identity in its stub symbol; the module's header
//! repeats it, and it covers the module's contents ([`check_deferred_module`]).
//! The plugin checks this when it links a program, and `forge` before it
//! starts cargo.

use std::fmt;
use std::io::ErrorKind;
use std::path::Path;

/// Prefix of the symbol that records the whole-program module (`.forge-lto`
/// sidecar) a library was compiled with: `<prefix><length in hex>_<digest>`.
/// A deferred library records its module in its stub's symbol instead.
pub const LTO_MODULE_PREFIX: &str = "__forge_lto_module_";

/// What an rlib records of its module: the length and the digest of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModuleRecord {
    len: u64,
    digest: [u8; 16],
}

/// How a module differs from what its library recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleDamage {
    /// The file is gone.
    Missing,
    /// The file cannot be read.
    Unreadable(ErrorKind),
    /// The record is not one this version writes.
    Unrecognized,
    /// The file has another length (cut short, or longer).
    Length { found: u64 },
    /// The file has other bytes than the recorded ones.
    Digest,
}

/// What is wrong with the module, to follow "the module is".
impl fmt::Display for ModuleDamage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModuleDamage::Missing => f.write_str("missing"),
            ModuleDamage::Unreadable(kind) => write!(f, "unreadable ({kind})"),
            ModuleDamage::Unrecognized => f.write_str("recorded by its library in a form this plugin does not understand"),
            ModuleDamage::Length { found } => {
                write!(f, "{found} bytes, not the length its library recorded (cut short or changed)")
            }
            ModuleDamage::Digest => f.write_str("not the one its library recorded (changed)"),
        }
    }
}

impl ModuleRecord {
    pub fn of(bytes: &[u8]) -> ModuleRecord {
        let mut digest = [0; 16];
        digest.copy_from_slice(&blake3::hash(bytes).as_bytes()[..16]);
        ModuleRecord { len: bytes.len() as u64, digest }
    }

    pub fn symbol(&self) -> String {
        format!("{LTO_MODULE_PREFIX}{:x}_{}", self.len, hex(&self.digest))
    }

    pub fn parse(symbol: &str) -> Option<ModuleRecord> {
        let (len, digest) = symbol.strip_prefix(LTO_MODULE_PREFIX)?.split_once('_')?;
        if digest.len() != 32 || len.is_empty() || !len.bytes().chain(digest.bytes()).all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return None;
        }
        let mut out = [0; 16];
        for (byte, pair) in out.iter_mut().zip(digest.as_bytes().chunks(2)) {
            *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
        }
        Some(ModuleRecord { len: u64::from_str_radix(len, 16).ok()?, digest: out })
    }

    /// Does `bytes`, the module file's, match the record?
    pub fn check(&self, bytes: &[u8]) -> Result<(), ModuleDamage> {
        match ModuleRecord::of(bytes) {
            found if found == *self => Ok(()),
            found if found.len != self.len => Err(ModuleDamage::Length { found: found.len }),
            _ => Err(ModuleDamage::Digest),
        }
    }
}

/// Checks the module at `path` against `symbol`, the record in its rlib.
pub fn check_module(path: &Path, symbol: &str) -> Result<(), ModuleDamage> {
    let record = ModuleRecord::parse(symbol).ok_or(ModuleDamage::Unrecognized)?;
    record.check(&read(path)?)
}

/// Checks the module at `path` against `symbol`, the stub symbol of an rlib
/// without native code: `<prefix><crate>_<stable id>_<module identity>`. A
/// stub that predates the identity only tells that there must be a module. So
/// does one of a module in the text format, beyond its header: the plugin
/// reads that one's identity.
pub fn check_deferred_module(path: &Path, symbol: &str) -> Result<(), ModuleDamage> {
    let bytes = read(path)?;
    let Some(id) = symbol.rsplit('_').next().filter(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())) else {
        return Ok(());
    };
    let header = bytes.split(|&b| b == b'\n').next().and_then(|line| std::str::from_utf8(line).ok()).unwrap_or_default();
    let written = header.split_once(" 1 id=").and_then(|(_, rest)| rest.split(' ').next());
    if written != Some(id) || (!header.starts_with(TEXT_FORMAT) && wire_identity(&bytes).as_deref() != Some(id)) {
        return Err(ModuleDamage::Digest);
    }
    Ok(())
}

fn read(path: &Path) -> Result<Vec<u8>, ModuleDamage> {
    std::fs::read(path).map_err(|e| match e.kind() {
        ErrorKind::NotFound => ModuleDamage::Missing,
        kind => ModuleDamage::Unreadable(kind),
    })
}

/// The header of a module in the text format, whose identity is of the text
/// before it was compressed.
const TEXT_FORMAT: &str = "forge-lto 2 ";

/// The identity the contents of the deferred module `bytes` have, to compare
/// with the one in its header: `<format> <private names> <assembly names>
/// <level> 1 id=<identity> target=<target>`, a line per name, and the body.
/// `None` when it is no such module.
pub fn wire_identity(bytes: &[u8]) -> Option<String> {
    let end = bytes.iter().position(|&b| b == b'\n')?;
    let header = std::str::from_utf8(&bytes[..end]).ok()?;
    let (prefix, rest) = header.split_once(" 1 id=")?;
    let target = rest.split_once(" target=")?.1;
    let mut fields = prefix.split_ascii_whitespace().skip(2);
    let private: usize = fields.next()?.parse().ok()?;
    let asm: usize = fields.next()?.parse().ok()?;
    let mut body = &bytes[end + 1..];
    // Each name needs at least its newline.
    let count = private.checked_add(asm).filter(|&count| count <= body.len())?;
    let mut names = Vec::with_capacity(count);
    for _ in 0..count {
        let end = body.iter().position(|&b| b == b'\n')?;
        names.push(&body[..end]);
        body = &body[end + 1..];
    }
    Some(module_identity_bin(prefix, target, names.into_iter(), body))
}

/// The identity of a module with a binary body.
pub fn module_identity_bin<'a>(header: &str, target: &str, names: impl Iterator<Item = &'a [u8]>, payload: &[u8]) -> String {
    let mut h = blake3::Hasher::new();
    let mut feed = |data: &[u8]| {
        h.update(&(data.len() as u64).to_le_bytes());
        h.update(data);
    };
    feed(header.as_bytes());
    feed(target.as_bytes());
    for name in names {
        feed(name);
    }
    feed(payload);
    hex(&h.finalize().as_bytes()[..16])
}

fn hex(bytes: &[u8]) -> String {
    use fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(out, "{b:02x}").unwrap();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deferred_module_is_checked_against_the_identity_in_its_stub() {
        let (prefix, target, names) = ("forge-lto 7 1 1 2", "x86_64-unknown-linux-gnu", ["private", "asm"]);
        let body = b"\x00body\nwith a newline".as_slice();
        let id = module_identity_bin(prefix, target, names.iter().map(|n| n.as_bytes()), body);
        let mut module = format!("{prefix} 1 id={id} target={target}\nprivate\nasm\n").into_bytes();
        module.extend_from_slice(body);
        assert_eq!(wire_identity(&module), Some(id.clone()));

        let dir = std::env::temp_dir().join(format!("forge-deferred-record-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("liba.forge-lto");
        let symbol = format!("__forge_deferred_native_code_a_47f274c58d73ab5_{id}");
        assert_eq!(check_deferred_module(&path, &symbol), Err(ModuleDamage::Missing));
        std::fs::write(&path, &module).unwrap();
        assert_eq!(check_deferred_module(&path, &symbol), Ok(()));
        // Another generation of the library, whole in itself.
        assert_eq!(check_deferred_module(&path, &format!("__forge_deferred_native_code_a_1_{}", "0".repeat(32))), Err(ModuleDamage::Digest));
        for damaged in [&module[..module.len() / 2], &module[..10], b"", &[module.as_slice(), b"\n"].concat()] {
            std::fs::write(&path, damaged).unwrap();
            assert_eq!(check_deferred_module(&path, &symbol), Err(ModuleDamage::Digest), "{} bytes", damaged.len());
        }
        for at in 0..module.len() {
            let mut changed = module.clone();
            changed[at] ^= 0x01;
            std::fs::write(&path, &changed).unwrap();
            assert_eq!(check_deferred_module(&path, &symbol), Err(ModuleDamage::Digest), "byte {at}");
        }
        // A stub without an identity: any module will do, none will not.
        assert_eq!(check_deferred_module(&path, "__forge_deferred_native_code_a_47f274c58d73ab5"), Ok(()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
