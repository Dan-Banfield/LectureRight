//! Private, durable replacements within the application data directory.
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

use anyhow::{Context, Result, ensure};

pub(super) fn directory(path: &Path) -> Result<File> {
    Ok(OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(path)?)
}

pub(super) fn private_dir(path: &Path) -> Result<()> {
    match fs::DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => directory(path.parent().unwrap())?.sync_all()?,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e.into()),
    }
    let dir = directory(path)?;
    if dir.metadata()?.mode() & 0o7777 != 0o700 {
        dir.set_permissions(Permissions::from_mode(0o700))?;
    }
    Ok(())
}

pub(super) fn present(path: &Path) -> Result<bool> {
    directory(path.parent().unwrap())?;
    match path.symlink_metadata() {
        Ok(meta) => {
            ensure!(
                meta.is_file() && meta.nlink() == 1,
                "Unsafe file at {}",
                path.display()
            );
            Ok(true)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

pub(super) fn protect(path: &Path) -> Result<()> {
    if present(path)? && path.symlink_metadata()?.mode() & 0o7777 != 0o600 {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)?;
        file.set_permissions(Permissions::from_mode(0o600))?;
    }
    Ok(())
}

pub(super) fn read(path: &Path) -> Result<Option<String>> {
    Ok(read_bytes(path)?.map(String::from_utf8).transpose()?)
}

pub(super) fn read_bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    if !present(path)? {
        return Ok(None);
    }
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}

pub(super) fn remove(path: &Path) -> Result<()> {
    if present(path)? {
        fs::remove_file(path)?;
    }
    directory(path.parent().unwrap())?.sync_all()?;
    Ok(())
}

const STAGE_PREFIX: &str = ".lr-";
const STAGE_SUFFIX_LEN: usize = 6;

// A killed writer skips NamedTempFile's destructor. Ignore only regular files
// matching our exact staging format, without deleting possibly unrelated data.
pub(super) fn contains_only_staging(dir: &Path) -> Result<bool> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file()
            || !entry
                .file_name()
                .to_str()
                .and_then(|name| name.strip_prefix(STAGE_PREFIX))
                .is_some_and(|s| {
                    s.len() == STAGE_SUFFIX_LEN && s.bytes().all(|b| b.is_ascii_alphanumeric())
                })
        {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(super) fn stage(path: &Path, bytes: &[u8]) -> Result<tempfile::NamedTempFile> {
    present(path)?;
    let mut temp = tempfile::Builder::new()
        .prefix(STAGE_PREFIX)
        .rand_bytes(STAGE_SUFFIX_LEN)
        .permissions(Permissions::from_mode(0o600))
        .tempfile_in(path.parent().unwrap())?;
    #[cfg(test)]
    {
        assert_eq!(temp.as_file().metadata()?.mode() & 0o777, 0o600);
        if path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with(".lrnote.json")
        {
            super::transaction::checkpoint("destination write")?;
        }
    }
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    Ok(temp)
}

pub(super) fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    stage(path, bytes)?
        .persist(path)
        .context("Could not publish file")?;
    directory(path.parent().unwrap())?.sync_all()?;
    Ok(())
}

#[test]
fn replacement_is_private_before_publication() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("session.json");
    let staged = stage(&path, b"private").unwrap();
    assert_eq!(staged.as_file().metadata().unwrap().mode() & 0o777, 0o600);
    assert!(!path.exists());
}
