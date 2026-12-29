//! An external artifact provider (Kache) instead of the
//! local unit store.
//!
//! With `FORGE_ARTIFACT_PROVIDER=<path to kache>` the wrapper keeps no unit
//! in `FORGE_STORE`. A unit is looked up with `<provider> artifact get`
//! and stored with `<provider> artifact put`, both for a closed unit
//! directory: `receipt.json` plus exactly the files it lists (the unit's
//! outputs, Forge's own manifest text as role `manifest`, and any replay
//! blob the manifest names). The store the rest of the wrapper works with
//! is a per-process private directory that is removed on exit; it only
//! stages one fetched unit so the unchanged lookup (K2 inputs re-check) and
//! restore code runs on it. Kache evicts corrupt entries and returns the
//! same status as a miss. Other failures warn and compile normally.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use serde_json::{Value, json};

use crate::child;
use crate::hash;
use crate::private_tmp::PrivateDir;
use crate::store::{IngestPolicy, Manifest, Store, valid_blob_id};

const SCHEMA: &str = "forge-receipt/1";
const MANIFEST_FILE: &str = "forge-manifest.txt";
/// Backend id of units compiled by LLVM (build scripts, `--llvm`).
pub const LLVM_BACKEND: &str = "forge:llvm";

/// What `artifact get` came to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fetch {
    /// A verified unit is in the scratch store.
    Staged,
    /// The provider holds nothing for the key.
    Miss,
    /// Anything else; a warning has been printed.
    Failed,
}

pub struct Provider {
    exe: PathBuf,
}

static PROVIDER: OnceLock<Option<Provider>> = OnceLock::new();

/// The provider named by `FORGE_ARTIFACT_PROVIDER`, if any. The variable is
/// removed from the environment on first use: it is the front-end's own
/// setting, and rustc and the plugin must not see it.
pub fn active() -> Option<&'static Provider> {
    PROVIDER
        .get_or_init(|| {
            let exe = std::env::var_os("FORGE_ARTIFACT_PROVIDER").filter(|v| !v.is_empty())?;
            // SAFETY: the wrapper has one thread when it first asks.
            unsafe { std::env::remove_var("FORGE_ARTIFACT_PROVIDER") };
            Some(Provider { exe: PathBuf::from(exe) })
        })
        .as_ref()
}

fn warn(what: &str) {
    eprintln!("forge: warning: artifact provider: {what}; compiling normally");
}

fn one_line(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    line.chars().take(200).collect()
}

fn role(name: &str, exec: bool) -> &'static str {
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("");
    match ext {
        "forge-lto" => "forge-lto",
        "rlib" => "rlib",
        "rmeta" => "rmeta",
        "so" | "dylib" | "dll" => "dylib",
        _ if exec => "exe",
        _ => "other",
    }
}

fn run_provider(cmd: &mut Command, tmp: &PrivateDir) -> std::io::Result<std::process::Output> {
    use std::time::Duration;
    if child::interrupted() {
        return Err(std::io::ErrorKind::Interrupted.into());
    }
    let log = tmp.create_file("diagnostic")?;
    let mut group = child::Group::spawn(cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(log))?;
    while !child::interrupted() && !group.leader_exited() {
        std::thread::sleep(Duration::from_millis(1));
    }
    let status = group.stop(Duration::from_millis(200))?;
    let stderr = fs::read(tmp.path().join("diagnostic"))?;
    Ok(std::process::Output { status, stdout: Vec::new(), stderr })
}

impl Provider {
    /// Stages the unit the provider holds for (`backend`, `key`) into
    /// `store` (a private scratch store). True when a complete, verified unit
    /// is there to look up; `Miss` for a clean miss, `Failed` for any other
    /// outcome (warned).
    pub fn fetch(&self, store: &Store, backend: &str, key: &str, crate_name: &str, target: &str) -> Fetch {
        let _wait = child::ProviderWait::start();
        let tmp = match PrivateDir::new("fkc-get") {
            Ok(t) => t,
            Err(e) => {
                warn(&format!("no scratch directory for {crate_name} ({e})"));
                return Fetch::Failed;
            }
        };
        let dest = tmp.path().join("u");
        let out = match run_provider(Command::new(&self.exe).args(["artifact", "get", backend, key]).arg(&dest), &tmp) {
            _ if child::interrupted() => return Fetch::Failed,
            Ok(o) => o,
            Err(e) => {
                warn(&format!("cannot run {} for {crate_name} ({e})", self.exe.display()));
                return Fetch::Failed;
            }
        };
        match out.status.code() {
            Some(0) => {}
            Some(4) => {
                if std::env::var_os("FORGE_VERBOSE").is_some() {
                    eprintln!("forge: provider lookup for {crate_name}: {}", one_line(&out.stderr));
                }
                return Fetch::Miss;
            }
            code => {
                warn(&format!("get for {crate_name} failed (exit {}): {}", code.map_or("signal".into(), |c| c.to_string()), one_line(&out.stderr)));
                return Fetch::Failed;
            }
        }
        match stage(store, &dest, backend, key, crate_name, target) {
            Ok(()) => Fetch::Staged,
            Err(why) => {
                warn(&format!("unusable entry for {crate_name}: {why}"));
                Fetch::Failed
            }
        }
    }

    /// Hands the unit just stored in `store` under `key` to the provider.
    pub fn put(&self, store: &Store, backend: &str, target: &str, key: &str, m: &Manifest) -> Result<(), &'static str> {
        self.try_put(store, backend, target, key, m).map_err(|why| {
            if !child::interrupted() {
                warn(&format!("put for {} not stored: {why}", m.crate_name));
            }
            "artifact provider did not store the unit"
        })
    }

    fn try_put(&self, store: &Store, backend: &str, target: &str, key: &str, m: &Manifest) -> Result<(), String> {
        let tmp = PrivateDir::new("fkc-put").map_err(|e| format!("no scratch directory ({e})"))?;
        let dir = tmp.path().join("u");
        fs::create_dir(&dir).map_err(|e| e.to_string())?;
        let mut listed: Vec<Value> = Vec::new();
        let mut write = |name: &str, bytes: &[u8], exec: bool, role: &str| -> Result<(), String> {
            if name.is_empty() || name.contains(['/', '\\']) || name == "receipt.json" || name.starts_with('.') {
                return Err(format!("output name {name:?} is not a flat safe name"));
            }
            let path = dir.join(name);
            let mut f = fs::File::options().write(true).create_new(true).open(&path).map_err(|e| e.to_string())?;
            f.write_all(bytes).map_err(|e| e.to_string())?;
            drop(f);
            #[cfg(unix)]
            fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(if exec { 0o755 } else { 0o644 })).map_err(|e| e.to_string())?;
            listed.push(json!({ "name": name, "blake3": hash::hex_of(bytes), "size": bytes.len(), "exec": exec, "role": role }));
            Ok(())
        };
        for o in &m.outputs {
            let bytes = store.read_blob(&o.sha).map_err(|e| format!("output {} unreadable ({e})", o.rel))?;
            if bytes.len() as u64 != o.size {
                return Err(format!("output {} has the wrong size", o.rel));
            }
            write(&o.rel, &bytes, o.exec, role(&o.rel, o.exec))?;
        }
        let replays = replay_blobs(m);
        for (id, role) in &replays {
            let bytes = store.read_blob(id).map_err(|e| format!("replay blob unreadable ({e})"))?;
            write(&format!("replay-{id}"), &bytes, false, role)?;
        }
        write(MANIFEST_FILE, m.to_text().as_bytes(), false, "manifest")?;
        let receipt = json!({ "schema": SCHEMA, "key": key, "backend": backend, "crate": m.crate_name, "target": target, "outputs": listed });
        fs::write(dir.join("receipt.json"), serde_json::to_vec(&receipt).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let out = run_provider(Command::new(&self.exe).args(["artifact", "put"]).arg(&dir), &tmp).map_err(|e| format!("cannot run {} ({e})", self.exe.display()))?;
        match out.status.code() {
            Some(0) => Ok(()),
            Some(3) => Err(format!("refused ({})", one_line(&out.stderr))),
            code => Err(format!("exit {}: {}", code.map_or("signal".into(), |c| c.to_string()), one_line(&out.stderr))),
        }
    }
}

/// The blobs (not inline text) a manifest's dep-info, stderr and stdout name.
fn replay_blobs(m: &Manifest) -> Vec<(String, &'static str)> {
    let mut v = Vec::new();
    if let Some((_, r)) = &m.depinfo {
        if valid_blob_id(r) {
            v.push((r.clone(), "dep-info"));
        }
    }
    for r in [&m.stderr, &m.stdout] {
        if valid_blob_id(r) && !v.iter().any(|(id, _)| id == r) {
            v.push((r.clone(), "other"));
        }
    }
    v
}

/// Checks the unit directory `dir` against its receipt and the manifest in
/// it, then puts its blobs and manifest into `store`. The manifest goes in
/// last, so nothing can be looked up from a half-staged unit.
fn stage(store: &Store, dir: &Path, backend: &str, key: &str, crate_name: &str, target: &str) -> Result<(), String> {
    let receipt: Value = serde_json::from_slice(&fs::read(dir.join("receipt.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let field = |name: &str| receipt.get(name).and_then(Value::as_str);
    if field("schema") != Some(SCHEMA) || field("key") != Some(key) || field("backend") != Some(backend)
        || field("crate") != Some(crate_name) || field("target") != Some(target) {
        return Err("receipt does not match the request".into());
    }
    struct File {
        blake3: String,
        size: u64,
        exec: bool,
        role: String,
    }
    let mut files: BTreeMap<String, File> = BTreeMap::new();
    for o in receipt.get("outputs").and_then(Value::as_array).ok_or("no outputs")? {
        let name = o.get("name").and_then(Value::as_str).ok_or("bad output name")?;
        let file = File {
            blake3: o.get("blake3").and_then(Value::as_str).ok_or("bad digest")?.to_owned(),
            size: o.get("size").and_then(Value::as_u64).ok_or("bad size")?,
            exec: o.get("exec").and_then(Value::as_bool).ok_or("bad exec flag")?,
            role: o.get("role").and_then(Value::as_str).ok_or("bad role")?.to_owned(),
        };
        if name.contains(['/', '\\']) || files.insert(name.to_owned(), file).is_some() {
            return Err("unsafe or repeated output name".into());
        }
    }
    let mut on_disk = BTreeSet::new();
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().into_string().map_err(|_| "non-UTF-8 name")?;
        if !entry.file_type().map_err(|e| e.to_string())?.is_file() {
            return Err(format!("{name} is not a regular file"));
        }
        if name != "receipt.json" {
            on_disk.insert(name);
        }
    }
    if on_disk != files.keys().cloned().collect() {
        return Err("files and receipt differ".into());
    }
    let mut manifests = files.iter().filter(|(_, f)| f.role == "manifest");
    let (mname, metadata) = manifests.next().ok_or("no manifest")?;
    if manifests.next().is_some() {
        return Err("two manifests".into());
    }
    let text = fs::read_to_string(dir.join(mname)).map_err(|e| e.to_string())?;
    if metadata.exec || metadata.size != text.len() as u64 || metadata.blake3 != hash::hex_of(text.as_bytes()) {
        return Err("manifest differs from receipt".into());
    }
    let m = Manifest::parse(&text).ok_or("manifest does not parse")?;
    if m.crate_name != crate_name {
        return Err("manifest names a different crate".into());
    }
    let replays = replay_blobs(&m);
    if files.len() != 1 + m.outputs.len() + replays.len() {
        return Err("receipt lists files the manifest does not".into());
    }
    for o in &m.outputs {
        let f = files.get(&o.rel).ok_or_else(|| format!("{} is not in the receipt", o.rel))?;
        if f.blake3 != o.sha || f.size != o.size || f.exec != o.exec || f.role != role(&o.rel, o.exec) {
            return Err(format!("{} differs from the manifest", o.rel));
        }
        // The ingest hashes the file again and refuses a different digest.
        store.ingest_file_with_policy(&dir.join(&o.rel), &o.sha, IngestPolicy::NoHardlink, None).map_err(|e| format!("{}: {e}", o.rel))?;
    }
    for (id, expected_role) in &replays {
        let f = files.get(&format!("replay-{id}")).ok_or("replay blob is not in the receipt")?;
        let bytes = fs::read(dir.join(format!("replay-{id}"))).map_err(|e| e.to_string())?;
        if f.exec || f.role != *expected_role || f.size != bytes.len() as u64 || f.blake3 != *id || store.ingest_bytes(&bytes).map_err(|e| e.to_string())? != *id {
            return Err("replay blob differs from the manifest".into());
        }
    }
    store.write_manifest(key, &hash::hex_of(text.as_bytes()), &m).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupt_stops_the_provider_and_removes_staging() {
        use std::os::unix::process::ExitStatusExt;
        const CHILD: &str = "FORGE_TEST_INTERRUPT_PROVIDER";
        if let Some(parent) = std::env::var_os(CHILD) {
            {
                let _wait = child::ProviderWait::start();
                let tmp = PrivateDir::new_in(Path::new(&parent), "interrupt").unwrap();
                let mut cmd = Command::new("/bin/sh");
                cmd.args(["-c", "kill -INT \"$PPID\"; exec sleep 10"]);
                run_provider(&mut cmd, &tmp).unwrap();
                assert!(child::interrupted());
                let mut never = Command::new("/must-not-start");
                assert_eq!(run_provider(&mut never, &tmp).unwrap_err().kind(), std::io::ErrorKind::Interrupted);
            }
            child::finish_provider_interrupt();
            panic!("expected signal death");
        }
        let parent = PrivateDir::new("test-provider").unwrap();
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "artifact_provider::tests::interrupt_stops_the_provider_and_removes_staging", "--nocapture"])
            .env(CHILD, parent.path()).output().unwrap();
        assert_eq!(out.status.signal(), Some(libc::SIGINT), "{}", String::from_utf8_lossy(&out.stderr));
        assert!(String::from_utf8_lossy(&out.stderr).contains("completed cache entries kept"));
        assert!(fs::read_dir(parent.path()).unwrap().next().is_none());
    }

    #[test]
    fn stage_binds_the_target_crate_and_manifest_before_publication() {
        let tmp = PrivateDir::new("receipt").unwrap();
        let dir = tmp.path().join("unit");
        fs::create_dir(&dir).unwrap();
        let store = Store::new(&tmp.path().join("store"));
        let key = "1".repeat(64);
        let body = b"object";
        let digest = hash::hex_of(body);
        let manifest = Manifest {
            crate_name: "client".into(), created: 1, compile_ms: 1, final_link: false,
            inputs: vec![], env: vec![], depinfo: None, stderr: store.ingest_replay(b"").unwrap(), stdout: String::new(),
            outputs: vec![crate::store::Output { rel: "client.rlib".into(), sha: digest.clone(), size: body.len() as u64, exec: false }],
        }.to_text();
        let receipt = json!({
            "schema": SCHEMA, "key": key, "backend": "forge:test", "crate": "client", "target": "arm",
            "outputs": [
                {"name": MANIFEST_FILE, "size": manifest.len(), "exec": false, "role": "manifest", "blake3": hash::hex_of(manifest.as_bytes())},
                {"name": "client.rlib", "size": body.len(), "exec": false, "role": "rlib", "blake3": digest}
            ]
        });
        fs::write(dir.join("receipt.json"), receipt.to_string()).unwrap();
        fs::write(dir.join("client.rlib"), body).unwrap();
        let path = dir.join(MANIFEST_FILE);
        fs::write(&path, &manifest).unwrap();
        let check = |name, target| stage(&store, &dir, "forge:test", &key, name, target);
        assert!(check("client", "x86").is_err());
        assert!(check("other", "arm").is_err());
        fs::write(&path, manifest.replace("ms\t1", "ms\t2")).unwrap();
        assert!(check("client", "arm").is_err());
        fs::write(&path, &manifest).unwrap();
        check("client", "arm").unwrap();
        let unit = Manifest::parse(&manifest).unwrap();
        let publish = |exe: &str| Provider { exe: exe.into() }.put(&store, "forge:test", "arm", &key, &unit);
        assert!(publish("true").is_ok());
        assert!(publish("false").is_err());
    }
}
