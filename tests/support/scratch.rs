// SPDX-License-Identifier: MPL-2.0

//! Scratch directory ownership for Cargo test fixtures.

use std::fs::{self, DirBuilder};
use std::io::{self, ErrorKind};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) struct ScratchDir(PathBuf);

impl ScratchDir {
    pub(crate) fn new(label: &str) -> io::Result<Self> {
        if label.is_empty()
            || !label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "invalid fixture label",
            ));
        }

        let parent = scratch_parent()?;
        let builder = DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let pid = std::process::id();
        for _ in 0..128 {
            let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!("{label}-{pid}-{sequence}"));
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            ErrorKind::AlreadyExists,
            "could not allocate a fresh fixture directory",
        ))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for ScratchDir {
    fn as_ref(&self) -> &Path {
        self.path()
    }
}

impl Deref for ScratchDir {
    type Target = Path;

    fn deref(&self) -> &Self::Target {
        self.path()
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch_parent() -> io::Result<PathBuf> {
    // Cargo embeds its test build paths at compile time. Tests never discover
    // a directory to modify from the current process's temporary environment.
    let target = if let Some(dir) = option_env!("CARGO_TARGET_TMPDIR") {
        PathBuf::from(dir)
    } else {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = manifest
            .ancestors()
            .find(|dir| {
                dir.join("Cargo.lock").is_file() && dir.join("rust-toolchain.toml").is_file()
            })
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "Gift workspace root not found"))?;
        root.join("target")
    };
    ensure_directory(&target)?;
    let scratch = target.join("gift-test-scratch");
    ensure_directory(&scratch)?;
    Ok(scratch)
}

fn ensure_directory(path: &Path) -> io::Result<()> {
    match fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            if fs::symlink_metadata(path)?.file_type().is_dir() {
                Ok(())
            } else {
                Err(io::Error::new(
                    ErrorKind::AlreadyExists,
                    "fixture parent must be a directory",
                ))
            }
        }
        Err(error) => Err(error),
    }
}
