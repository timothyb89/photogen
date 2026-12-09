//! Keeping the model files on this machine: where they live, fetching one
//! the first time it is needed, and refusing any file that is not exactly
//! the one pinned in [`crate::ModelFile`].
//!
//! A fetch asks Hugging Face for one file at a fixed revision and sends
//! nothing about the user or the project: a generic user agent, no token,
//! no cookies. The photo never leaves the machine.

use std::ffi::OsString;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::{Error, ModelFile, Step, Watch};

/// Names an environment variable that puts the model files somewhere other
/// than the per-user cache: a shared folder, a portable install, a test.
pub const DIR_VARIABLE: &str = "PHOTOGEN_MODELS";

/// What every request says it is: the kind of program, nothing about who
/// runs it or what for.
const USER_AGENT: &str = "model-fetch/1";

/// How much is read between reports of progress and checks for a stop.
const CHUNK: usize = 1 << 20;

/// The folder the model files are kept in for this user: the one
/// [`DIR_VARIABLE`] names if it is set, otherwise the platform's cache
/// folder, under `photogen/models`.
pub fn models_dir() -> Result<PathBuf, Error> {
    models_dir_from(&|name| std::env::var_os(name), std::env::consts::OS).ok_or_else(|| {
        Error::NoCache(format!(
            "no folder for model files could be found: set {DIR_VARIABLE} to one, or the user's home or cache folder"
        ))
    })
}

/// [`models_dir`] with the environment and operating system given, so the
/// choice can be checked on any machine.
pub fn models_dir_from(env: &dyn Fn(&str) -> Option<OsString>, os: &str) -> Option<PathBuf> {
    let set = |name: &str| env(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = set(DIR_VARIABLE) {
        return Some(dir);
    }
    let cache = match os {
        "windows" => set("LOCALAPPDATA"),
        "macos" => set("HOME").map(|home| home.join("Library/Caches")),
        _ => set("XDG_CACHE_HOME").or_else(|| set("HOME").map(|home| home.join(".cache"))),
    };
    cache.map(|dir| dir.join("photogen").join("models"))
}

/// Where `model` is kept within `dir`, whether or not it is there yet.
pub fn model_path(model: &ModelFile, dir: &Path) -> PathBuf {
    dir.join(model.file_name)
}

/// Checks that the file at `path` is exactly `model`'s: its size, then its
/// SHA-256.
pub fn verify(model: &ModelFile, path: &Path) -> Result<(), Error> {
    let size = std::fs::metadata(path).map_err(|e| Error::io(path, e))?.len();
    if size != model.size {
        return Err(Error::Mismatch(format!(
            "{} is {size} bytes, but {} is {} bytes",
            path.display(),
            model.name,
            model.size
        )));
    }
    let mut file = File::open(path).map_err(|e| Error::io(path, e))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; CHUNK];
    loop {
        let read = file.read(&mut buffer).map_err(|e| Error::io(path, e))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    check_digest(model, &hex(&hasher.finalize()), path)
}

fn check_digest(model: &ModelFile, digest: &str, path: &Path) -> Result<(), Error> {
    if digest == model.sha256 {
        Ok(())
    } else {
        Err(Error::Mismatch(format!(
            "{} has SHA-256 {digest}, but {} has {}",
            path.display(),
            model.name,
            model.sha256
        )))
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The path of `model` in `dir`, fetched first if it is not there. A file
/// already there is checked before it is trusted; one that fails the check
/// is fetched again. Reports [`Step::Checking`] and [`Step::Fetching`].
pub fn ensure(model: &ModelFile, dir: &Path, watch: Watch) -> Result<PathBuf, Error> {
    let path = model_path(model, dir);
    if path.exists() {
        crate::reached(watch, Step::Checking)?;
        if verify(model, &path).is_ok() {
            return Ok(path);
        }
    }
    fetch(model, &path, watch)?;
    Ok(path)
}

/// Downloads `model` to `path`: into a temporary file beside it, checked as
/// it arrives, and renamed into place only once size and SHA-256 agree.
pub fn fetch(model: &ModelFile, path: &Path, watch: Watch) -> Result<(), Error> {
    fetch_from(model, path, &model.url(), watch)
}

fn fetch_from(model: &ModelFile, path: &Path, url: &str, watch: Watch) -> Result<(), Error> {
    let offline = |reason: String| Error::Offline {
        name: model.name.to_string(),
        url: model.url(),
        path: path.to_path_buf(),
        reason,
    };
    crate::reached(watch, Step::Fetching { done: 0, total: model.size })?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .user_agent(USER_AGENT)
            .https_only(true)
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .build(),
            )
            .timeout_connect(Some(Duration::from_secs(30)))
            .build(),
    );
    let response = agent.get(url).call().map_err(|e| offline(e.to_string()))?;
    let mut body = response.into_body().into_with_config().limit(model.size + 1).reader();
    let partial = path.with_extension("part");
    let result = receive(model, &mut body, &partial, watch).map_err(|e| match e {
        Error::Io { reason, .. } if reason.starts_with("reading") => offline(reason),
        other => other,
    });
    if let Err(e) = result {
        let _ = std::fs::remove_file(&partial);
        return Err(e);
    }
    std::fs::rename(&partial, path).map_err(|e| Error::io(path, e))
}

/// Copies a download from `body` into `partial`, reporting progress and
/// answering a stop, and checks what arrived against `model`.
fn receive(model: &ModelFile, body: &mut dyn Read, partial: &Path, watch: Watch) -> Result<(), Error> {
    let mut file = File::create(partial).map_err(|e| Error::io(partial, e))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; CHUNK];
    let mut done = 0u64;
    loop {
        let read = body.read(&mut buffer).map_err(|e| Error::Io {
            path: partial.to_path_buf(),
            reason: format!("reading the download: {e}"),
        })?;
        if read == 0 {
            break;
        }
        done += read as u64;
        if done > model.size {
            break;
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read]).map_err(|e| Error::io(partial, e))?;
        crate::reached(watch, Step::Fetching { done, total: model.size })?;
    }
    file.flush().map_err(|e| Error::io(partial, e))?;
    if done != model.size {
        return Err(Error::Mismatch(format!(
            "the download of {} was {done} bytes, but the file is {} bytes",
            model.name, model.size
        )));
    }
    check_digest(model, &hex(&hasher.finalize()), partial)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DEPTH, SUBJECT};

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| pairs.iter().find(|(n, _)| *n == name).map(|(_, v)| OsString::from(v))
    }

    #[test]
    fn models_live_in_each_platforms_cache() {
        let windows = env(&[("LOCALAPPDATA", r"C:\Users\a\AppData\Local"), ("HOME", "/ignored")]);
        assert_eq!(
            models_dir_from(&windows, "windows"),
            Some(PathBuf::from(r"C:\Users\a\AppData\Local").join("photogen").join("models"))
        );
        let mac = env(&[("HOME", "/Users/a")]);
        assert_eq!(models_dir_from(&mac, "macos"), Some(PathBuf::from("/Users/a/Library/Caches/photogen/models")));
        let linux = env(&[("HOME", "/home/a")]);
        assert_eq!(models_dir_from(&linux, "linux"), Some(PathBuf::from("/home/a/.cache/photogen/models")));
        let xdg = env(&[("HOME", "/home/a"), ("XDG_CACHE_HOME", "/var/cache/a")]);
        assert_eq!(models_dir_from(&xdg, "linux"), Some(PathBuf::from("/var/cache/a/photogen/models")));
    }

    #[test]
    fn the_variable_overrides_the_cache_and_empty_values_count_as_unset() {
        let set = env(&[(DIR_VARIABLE, "/models"), ("LOCALAPPDATA", "C:/x")]);
        assert_eq!(models_dir_from(&set, "windows"), Some(PathBuf::from("/models")));
        let empty = env(&[(DIR_VARIABLE, ""), ("HOME", "")]);
        assert_eq!(models_dir_from(&empty, "linux"), None);
    }

    #[test]
    fn each_model_has_its_own_file_name() {
        let dir = Path::new("cache");
        assert_ne!(model_path(&DEPTH, dir), model_path(&SUBJECT, dir));
        assert!(model_path(&DEPTH, dir).starts_with(dir));
    }

    /// A model description for a small file made in the test.
    fn tiny(bytes: &[u8]) -> ModelFile {
        ModelFile {
            name: "test model",
            repository: "example/test",
            revision: "0000000000000000000000000000000000000000",
            path: "model.onnx",
            file_name: "test-model.onnx",
            size: bytes.len() as u64,
            sha256: "",
            licence: "MIT",
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("photogen-models-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_file_is_accepted_only_with_the_pinned_size_and_digest() {
        // SHA-256 of "abc", from FIPS 180-2's worked example.
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let dir = scratch("verify");
        let path = dir.join("model.onnx");
        std::fs::write(&path, b"abc").unwrap();
        let model = ModelFile { sha256: abc, ..tiny(b"abc") };
        assert!(verify(&model, &path).is_ok());

        // One byte changed: same size, different digest.
        std::fs::write(&path, b"abd").unwrap();
        assert!(matches!(verify(&model, &path), Err(Error::Mismatch(_))));
        // Cut short.
        std::fs::write(&path, b"ab").unwrap();
        assert!(matches!(verify(&model, &path), Err(Error::Mismatch(_))));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_corrupted_download_is_refused_and_leaves_nothing_behind() {
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let model = ModelFile { sha256: abc, ..tiny(b"abc") };
        let dir = scratch("receive");
        let partial = dir.join("model.part");

        assert!(receive(&model, &mut &b"abc"[..], &partial, &|_| true).is_ok());
        assert!(matches!(receive(&model, &mut &b"abd"[..], &partial, &|_| true), Err(Error::Mismatch(_))));
        assert!(matches!(receive(&model, &mut &b"abcd"[..], &partial, &|_| true), Err(Error::Mismatch(_))));
        // A stop between chunks ends the download.
        assert!(matches!(receive(&model, &mut &b"abc"[..], &partial, &|_| false), Err(Error::Stopped)));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn progress_counts_up_to_the_files_size() {
        let bytes = vec![7u8; CHUNK + 10];
        let digest = hex(&Sha256::digest(&bytes));
        let model = ModelFile { sha256: Box::leak(digest.into_boxed_str()), ..tiny(&bytes) };
        let dir = scratch("progress");
        let seen = std::sync::Mutex::new(Vec::new());
        let watch = |step: Step| {
            seen.lock().unwrap().push(step);
            true
        };
        receive(&model, &mut &bytes[..], &dir.join("m.part"), &watch).unwrap();
        let seen = seen.into_inner().unwrap();
        assert_eq!(seen.last(), Some(&Step::Fetching { done: bytes.len() as u64, total: bytes.len() as u64 }));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn offline_the_user_is_told_what_to_fetch_and_where_to_put_it() {
        // An address no request can reach, so the test needs no network.
        let model = tiny(b"abc");
        let dir = scratch("offline");
        let path = model_path(&model, &dir);
        let error = fetch_from(&model, &path, "https://127.0.0.1:9/model.onnx", &|_| true).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("test model"), "{message}");
        assert!(message.contains(&model.url()), "{message}");
        assert!(message.contains(&path.display().to_string()), "{message}");
        assert!(!path.exists() && !path.with_extension("part").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
