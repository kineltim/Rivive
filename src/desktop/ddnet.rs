//! Automatic and user-confirmed imports. DDNet's installation directories and the
//! live demo library are deliberately outside the copy operation.
mod settings;
#[cfg(test)]
mod tests;
use super::prefs;
use anyhow::{Context, Result, ensure};
pub(super) use rivive::storage::{ddnet_dir as directory, is_directory, ordinary};
pub(super) use settings::{import_settings, login, missing_bindings, replacement};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const MARKER: &str = ".ddnet-import-v1";
const BACKUP: &str = "ddnet-original";
const HISTORY: &str = "profile-backups";

pub(super) fn demos() -> Option<PathBuf> {
    directory()
        .map(|p| p.join("demos"))
        .filter(|p| is_directory(p))
}

pub(super) fn copy_profile() -> Result<()> {
    let Some(source) = directory() else {
        return Ok(());
    };
    let data = rivive::storage::data_dir().context("missing user data directory")?;
    let config = prefs::path().context("missing config directory")?;
    copy_tree(&source, &data, config.parent().unwrap())
}

fn make_dir(path: &Path) -> io::Result<bool> {
    match fs::create_dir(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(is_directory(path)),
        Err(e) => Err(e),
    }
}

fn make_dirs(base: &Path, relative: &Path) -> io::Result<bool> {
    let mut path = base.to_owned();
    for part in relative {
        path.push(part);
        if !make_dir(&path)? {
            return Ok(false);
        }
    }
    Ok(true)
}

// A retry after interruption should not make a second copy of every map.
fn identical(source: &Path, destination: &Path, meta: &fs::Metadata) -> io::Result<bool> {
    use io::Read;
    if !ordinary(meta) || !meta.is_file() || meta.len() != source.metadata()?.len() {
        return Ok(false);
    }
    let (mut a, mut b) = (fs::File::open(source)?, fs::File::open(destination)?);
    let (mut left, mut right) = ([0; 16384], [0; 16384]);
    loop {
        let n = a.read(&mut left)?;
        if n == 0 {
            return Ok(b.read(&mut right)? == 0);
        }
        b.read_exact(&mut right[..n])?;
        if left[..n] != right[..n] {
            return Ok(false);
        }
    }
}

fn publish(temp: &Path, destination: &Path, options: &fs::OpenOptions) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        match renameat_with(CWD, temp, CWD, destination, RenameFlags::NOREPLACE) {
            Ok(()) => return Ok(()),
            Err(e @ rustix::io::Errno::EXIST) => return Err(e.into()),
            Err(_) => {} // Older kernels and filesystems may not support NOREPLACE.
        }
    }
    match fs::hard_link(temp, destination) {
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::Unsupported | io::ErrorKind::PermissionDenied
            ) || cfg!(windows) && matches!(e.raw_os_error(), Some(1 | 50)) =>
        {
            // Some removable drives cannot create hard links.
            let mut reader = fs::File::open(temp)?;
            let mut writer = options.open(destination)?;
            if let Err(e) = io::copy(&mut reader, &mut writer) {
                drop(writer);
                let _ = fs::remove_file(destination);
                return Err(e);
            }
            if let Ok(time) = reader.metadata().and_then(|m| m.modified()) {
                let _ = writer.set_modified(time);
            }
            Ok(())
        }
        other => other,
    }
}

// Return false only for an occupied path, so the caller can keep both files.
fn copy_file(source: &Path, destination: &Path) -> io::Result<bool> {
    copy_or_replace(source, destination, None)
}

fn copy_or_replace(
    source: &Path,
    destination: &Path,
    backup: Option<(&Path, PathBuf)>,
) -> io::Result<bool> {
    let replace = match destination.symlink_metadata() {
        Ok(meta) => {
            if identical(source, destination, &meta).unwrap_or(false) {
                return Ok(true);
            }
            let Some((base, relative)) = backup else {
                return Ok(false);
            };
            if !ordinary(&meta) || !meta.is_file() {
                return Ok(false);
            }
            if !make_dirs(base, relative.parent().unwrap())?
                || !copy_file(destination, &base.join(relative))?
            {
                return Err(io::Error::other("Cannot back up Rivive file"));
            }
            true
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(e),
    };
    let mut input = fs::File::open(source)?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // Publish only a complete file. Only a confirmed import with a backup
    // may replace an existing file.
    let temp = destination.with_file_name(format!(".ddnet-copy-{}", uuid::Uuid::new_v4()));
    let mut output = options.open(&temp)?;
    let copied = io::copy(&mut input, &mut output);
    if let Ok(time) = input.metadata().and_then(|m| m.modified()) {
        let _ = output.set_modified(time);
    }
    drop(output);
    let result = copied.and_then(|_| {
        if replace {
            fs::rename(&temp, destination)
        } else {
            publish(&temp, destination, &options)
        }
    });
    let _ = fs::remove_file(temp);
    match result {
        Ok(()) => Ok(true),
        // A second launch may have finished the same copy. A user-created
        // file with different contents still needs a DDNet backup.
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            Ok(identical(source, destination, &destination.symlink_metadata()?).unwrap_or(false))
        }
        Err(e) => Err(e),
    }
}

fn reserved(name: &std::ffi::OsStr) -> bool {
    [MARKER, BACKUP, "settings.json"]
        .iter()
        .any(|s| name.eq_ignore_ascii_case(s))
}

fn copy_entry(
    entry: fs::DirEntry,
    dir: &Path,
    isolated: bool,
    data: &Path,
    config: &Path,
    history: Option<&Path>,
) -> io::Result<Option<(PathBuf, bool)>> {
    let meta = entry.metadata()?;
    let name = entry.file_name();
    let relative = dir.join(&name);
    if !ordinary(&meta)
        || name.eq_ignore_ascii_case("demos")
        || name.eq_ignore_ascii_case(".demo")
        || relative
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("demo"))
    {
        return Ok(None);
    }
    // Keep foreign application state inert even when config and data
    // share a single directory (the default on Windows).
    let mut backup = isolated
        || (dir.as_os_str().is_empty() && (reserved(&name) || name.eq_ignore_ascii_case(HISTORY)));
    let target = if !backup
        && meta.is_file()
        && (name.eq_ignore_ascii_case("touch_controls.json")
            || relative
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("cfg")))
    {
        config
    } else {
        data
    };
    if !backup {
        // The data directory was checked before adding this folder to pending.
        let dest = target.join(&relative);
        backup = if meta.is_dir() {
            !make_dir(&dest)?
        } else {
            let previous = history.map(|base| {
                (
                    base,
                    Path::new(if target == data { "data" } else { "config" }).join(&relative),
                )
            });
            !(target == data || make_dirs(config, dir)?)
                || !copy_or_replace(&entry.path(), &dest, previous)?
        };
    }
    if backup {
        let base = history.unwrap_or(data).join(BACKUP);
        if !isolated && (!make_dir(&base)? || !make_dirs(&base, dir)?) {
            return Err(io::Error::other("blocked DDNet backup directory"));
        }
        let dest = base.join(&relative);
        if meta.is_dir() {
            if !make_dir(&dest)? {
                return Err(io::Error::other("blocked DDNet backup subdirectory"));
            }
        } else if !copy_file(&entry.path(), &dest)? {
            return Err(io::Error::other("DDNet backup already occupied"));
        }
    }
    Ok(meta.is_dir().then_some((relative, backup)))
}

fn copy_tree(source: &Path, data: &Path, config: &Path) -> Result<()> {
    if data.join(MARKER).try_exists()? {
        return Ok(());
    }
    prepare(source, data, config)?;
    copy_files(source, data, config, None)
}

fn prepare(source: &Path, data: &Path, config: &Path) -> Result<()> {
    let root = source.canonicalize()?;
    for dest in [data, config] {
        let ancestor = dest
            .ancestors()
            .find(|p| p.exists())
            .context("missing destination")?;
        let existing = ancestor.canonicalize()?;
        ensure!(
            !existing.starts_with(&root) && !(ancestor == dest && root.starts_with(&existing)),
            "overlapping DDNet directories"
        );
        fs::create_dir_all(dest)?;
        ensure!(is_directory(dest), "invalid profile directory");
    }
    Ok(())
}

pub(super) fn replace_files(source: &Path, data: &Path, config: &Path) -> Result<PathBuf> {
    prepare(source, data, config)?;
    let history = data.join(HISTORY);
    ensure!(make_dir(&history)?, "Invalid profile-backups directory");
    let backup = history.join(format!(
        "{}-{}",
        chrono::Local::now().format("%Y%m%d-%H%M%S"),
        uuid::Uuid::new_v4().simple()
    ));
    fs::create_dir(&backup)?;
    let settings = config.join("settings.json");
    if settings.try_exists()? {
        let meta = settings.symlink_metadata()?;
        ensure!(ordinary(&meta) && meta.is_file(), "Invalid settings.json");
        ensure!(
            copy_file(&settings, &backup.join("settings.json"))?,
            "Cannot back up settings.json"
        );
    }
    copy_files(source, data, config, Some(&backup))?;
    Ok(backup)
}

fn copy_files(source: &Path, data: &Path, config: &Path, history: Option<&Path>) -> Result<()> {
    let marker = data.join(MARKER);
    let mut pending = vec![(PathBuf::new(), false)];
    let mut failure = None;
    while let Some((dir, isolated)) = pending.pop() {
        let path = source.join(&dir);
        if !is_directory(&path) {
            continue;
        }
        let entries = match fs::read_dir(&path) {
            Ok(entries) => entries,
            Err(e) => {
                failure = Some(e);
                continue;
            }
        };
        for item in entries {
            match item.and_then(|entry| copy_entry(entry, &dir, isolated, data, config, history)) {
                Ok(Some(subdir)) => pending.push(subdir),
                Ok(None) => {}
                Err(e) => failure = Some(e),
            }
        }
    }
    if let Some(e) = failure {
        return Err(e.into());
    }
    if let Err(e) = fs::File::create_new(marker)
        && e.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(e.into());
    }
    Ok(())
}
