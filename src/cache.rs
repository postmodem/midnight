//! The build cache: compiled runtime objects, the runtime sources they were
//! compiled from, and the executables `midnight run` builds, each named by a
//! hash of everything that can change its bytes.
//!
//! The folder is `MIDNIGHT_CACHE`, or `midnight` in the user's cache folder;
//! `MIDNIGHT_CACHE=off`, or a folder that can't be made, builds without it.
//! Every entry is written under a temporary name and renamed into place, so
//! a build never sees half an entry. Using an entry marks it used at most
//! once an hour; once a day, a build removes the entries no build has used
//! for five days.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::sha256;

/// How long an entry stays without being used.
const KEEP: Duration = Duration::from_secs(5 * 24 * 60 * 60);
/// How often a build looks for entries to remove.
const TRIM_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// How old an entry's mark of use may be before using it marks it again.
const MARK_EVERY: Duration = Duration::from_secs(60 * 60);
/// How old a temporary file left by a build that stopped may be.
const TEMPORARY: Duration = Duration::from_secs(24 * 60 * 60);

/// Variables, besides those named `NIX_` other than in `NIX_SKIPPED`, that
/// the C compiler or the linker read.
const COMPILER_VARIABLES: &[&str] = &[
    "CPATH",
    "C_INCLUDE_PATH",
    "OBJC_INCLUDE_PATH",
    "LIBRARY_PATH",
    "COMPILER_PATH",
    "GCC_EXEC_PREFIX",
    "CCC_OVERRIDE_OPTIONS",
    "LD_RUN_PATH",
    "SDKROOT",
    "DEVELOPER_DIR",
    "MACOSX_DEPLOYMENT_TARGET",
    "SOURCE_DATE_EPOCH",
];

/// `NIX_` variables the C compiler and the linker do not read.
const NIX_SKIPPED: &[&str] = &[
    "NIX_BUILD_CORES",
    "NIX_BUILD_TOP",
    "NIX_GCROOT",
    "NIX_LD",
    "NIX_LD_LIBRARY_PATH",
    "NIX_LOG_FD",
    "NIX_PATH",
    "NIX_PROFILES",
    "NIX_REMOTE",
    "NIX_SSL_CERT_FILE",
    "NIX_USER_PROFILE_DIR",
    "NIX_XDG_DESKTOP_PORTAL_DIR",
];

/// The cache folder of this build.
pub struct Cache {
    root: PathBuf,
}

/// Hashes `parts`, each preceded by its length, into 32 hex digits.
pub fn key(parts: &[&[u8]]) -> String {
    let mut bytes = Vec::with_capacity(parts.iter().map(|part| part.len() + 8).sum());
    for part in parts {
        bytes.extend((part.len() as u64).to_le_bytes());
        bytes.extend_from_slice(part);
    }
    let mut hex = sha256::hex(&bytes);
    hex.truncate(32);
    hex
}

impl Cache {
    /// The cache, made if it does not exist yet; `None` when it is off or
    /// can't be made. Removes entries no build has used for five days when
    /// no build has looked for them for a day.
    pub fn open() -> Option<Cache> {
        let root = match std::env::var_os("MIDNIGHT_CACHE") {
            Some(value) if value == "off" => return None,
            Some(value) if !value.is_empty() => PathBuf::from(value),
            _ => default_root()?,
        };
        for folder in ["obj", "run", "src"] {
            std::fs::create_dir_all(root.join(folder)).ok()?;
        }
        let cache = Cache { root };
        cache.trim();
        Some(cache)
    }

    /// The folder holding the runtime's sources under `runtime_key`, written
    /// by `write` into a temporary folder when it does not exist yet.
    pub fn sources(
        &self,
        runtime_key: &str,
        write: impl Fn(&Path) -> std::io::Result<()>,
    ) -> Option<PathBuf> {
        let folder = self.root.join("src").join(runtime_key);
        if folder.is_dir() {
            mark_used(&folder.join(MARK));
            return Some(folder);
        }
        let temporary = self.root.join("src").join(temporary_name(runtime_key));
        std::fs::create_dir(&temporary).ok()?;
        let written = write(&temporary).and_then(|()| File::create(temporary.join(MARK)).map(drop));
        if written.is_err() {
            let _ = std::fs::remove_dir_all(&temporary);
            return None;
        }
        if std::fs::rename(&temporary, &folder).is_err() {
            let _ = std::fs::remove_dir_all(&temporary);
        }
        folder.is_dir().then_some(folder)
    }

    /// The object under `key`, made by `compile` when it does not exist
    /// yet. `compile` is given the path to write; a build that needs the
    /// same object meanwhile waits for it. `Ok(None)` when the cache can't
    /// hold it, and the error of `compile` when it fails.
    pub fn object<E>(
        &self,
        key: &str,
        compile: impl FnOnce(&Path) -> Result<(), E>,
    ) -> Result<Option<PathBuf>, E> {
        let object = self.root.join("obj").join(format!("{key}.o"));
        if object.is_file() {
            mark_used(&object);
            return Ok(Some(object));
        }
        let Ok(lock) = File::create(self.root.join("obj").join(format!("{key}.lock"))) else {
            return Ok(None);
        };
        if lock.lock().is_err() {
            return Ok(None);
        }
        if object.is_file() {
            return Ok(Some(object));
        }
        let temporary = self.root.join("obj").join(temporary_name(key));
        let compiled = compile(&temporary);
        if compiled.is_ok() && std::fs::rename(&temporary, &object).is_ok() {
            return Ok(Some(object));
        }
        let _ = std::fs::remove_file(&temporary);
        compiled.map(|()| None)
    }

    /// The executable `midnight run` built under `key`, when there is one.
    pub fn executable(&self, key: &str) -> Option<PathBuf> {
        let executable = self.root.join("run").join(key).join("program");
        if executable.is_file() {
            mark_used(&executable);
            return Some(executable);
        }
        None
    }

    /// Keeps the executable `link` writes as the one under `key`, and
    /// returns its path. `Ok(None)` when the cache can't hold it, and the
    /// error of `link` when it fails.
    pub fn keep_executable<E>(
        &self,
        key: &str,
        link: impl FnOnce(&Path) -> Result<(), E>,
    ) -> Result<Option<PathBuf>, E> {
        let folder = self.root.join("run").join(key);
        let temporary = self.root.join("run").join(temporary_name(key));
        if std::fs::create_dir(&temporary).is_err() {
            return Ok(None);
        }
        if let Err(error) = link(&temporary.join("program")) {
            let _ = std::fs::remove_dir_all(&temporary);
            return Err(error);
        }
        if std::fs::rename(&temporary, &folder).is_err() {
            let _ = std::fs::remove_dir_all(&temporary);
        }
        Ok(self.executable(key))
    }

    /// Removes what no build has used for five days, when no build has
    /// looked for a day.
    fn trim(&self) {
        let stamp = self.root.join("trim.txt");
        let now = SystemTime::now();
        if age(&stamp, now).is_some_and(|age| age < TRIM_EVERY) {
            return;
        }
        let _ = std::fs::write(&stamp, "");
        for folder in ["obj", "run", "src"] {
            let Ok(entries) = std::fs::read_dir(self.root.join(folder)) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name();
                let name = name.to_string_lossy();
                let (used, keep) = if name.contains(".tmp-") {
                    (path.clone(), TEMPORARY)
                } else if folder == "run" {
                    (path.join("program"), KEEP)
                } else if folder == "src" {
                    (path.join(MARK), KEEP)
                } else {
                    (path.clone(), KEEP)
                };
                if age(&used, now).is_none_or(|age| age > keep) {
                    if path.is_dir() {
                        let _ = std::fs::remove_dir_all(&path);
                    } else {
                        let _ = std::fs::remove_file(&path);
                    }
                }
            }
        }
    }
}

/// The file whose time says when a folder of sources was last used.
const MARK: &str = "used";

/// `midnight` in the user's cache folder.
fn default_root() -> Option<PathBuf> {
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    if cfg!(target_os = "macos") {
        return Some(absolute("HOME")?.join("Library/Caches/midnight"));
    }
    match absolute("XDG_CACHE_HOME") {
        Some(folder) => Some(folder.join("midnight")),
        None => Some(absolute("HOME")?.join(".cache/midnight")),
    }
}

/// A name for a temporary entry beside `name`, unique to this process.
fn temporary_name(name: &str) -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!(
        "{name}.tmp-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

/// How long ago `path` was last changed or marked used.
fn age(path: &Path, now: SystemTime) -> Option<Duration> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(now.duration_since(modified).unwrap_or_default())
}

/// Marks `path` used now, when its mark is older than an hour.
fn mark_used(path: &Path) {
    let now = SystemTime::now();
    if age(path, now).is_some_and(|age| age > MARK_EVERY)
        && let Ok(file) = File::open(path)
    {
        let _ = file.set_modified(now);
    }
}

/// What names the C compiler `cc`: its resolved path, and for a compiler
/// outside the Nix store, its size, its time and what `--version` prints.
/// `None` when it can't be found.
pub fn compiler_identity(cc: &str) -> Option<Vec<u8>> {
    let found = if cc.contains('/') {
        PathBuf::from(cc)
    } else {
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|folder| folder.join(cc))
            .find(|path| path.is_file())?
    };
    let resolved = std::fs::canonicalize(found).ok()?;
    let mut identity = resolved.to_string_lossy().into_owned().into_bytes();
    if !resolved.starts_with("/nix/store/") {
        let metadata = std::fs::metadata(&resolved).ok()?;
        let modified = metadata
            .modified()
            .ok()?
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()?;
        identity.extend(format!("\n{} {}\n", metadata.len(), modified.as_nanos()).bytes());
        let version = std::process::Command::new(&resolved)
            .arg("--version")
            .env_remove("LD_LIBRARY_PATH")
            .env_remove("DYLD_LIBRARY_PATH")
            .output()
            .ok()?;
        identity.extend(version.stdout);
    }
    Some(identity)
}

/// The variables the C compiler and the linker read, as `NAME=value`
/// lines in name order.
pub fn compiler_variables() -> Vec<u8> {
    let mut found: Vec<(String, String)> = std::env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value)))
        .filter(|(name, _)| {
            (name.starts_with("NIX_") && !NIX_SKIPPED.contains(&name.as_str()))
                || COMPILER_VARIABLES.contains(&name.as_str())
        })
        .map(|(name, value)| (name, value.to_string_lossy().into_owned()))
        .collect();
    found.sort();
    let mut out = Vec::new();
    for (name, value) in found {
        out.extend(format!("{name}={value}\n").bytes());
    }
    out
}
