//! User directories shared by the desktop client and offline demo playback.
use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn absolute(key: &str) -> Option<PathBuf> {
    env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

pub fn data_dir() -> Option<PathBuf> {
    absolute("XDG_DATA_HOME")
        .or_else(|| {
            if cfg!(windows) {
                absolute("APPDATA")
            } else {
                None
            }
        })
        .or_else(|| absolute("HOME").map(|home| home.join(".local/share")))
        .map(|base| base.join("rivive"))
}

pub fn ddnet_candidates() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if cfg!(windows) {
        if env::var("RIVIVE_WINE").as_deref() == Ok("1")
            && let Some(path) = absolute("RIVIVE_WINE_DDNET")
        {
            roots.push(path);
        }
        if let Some(base) = absolute("APPDATA") {
            roots.push(base.join("DDNet"));
            roots.push(base.join("Teeworlds"));
        }
    }
    if cfg!(target_os = "macos")
        && let Some(home) = absolute("HOME")
    {
        let base = home.join("Library/Application Support");
        roots.push(base.join("DDNet"));
        roots.push(base.join("Teeworlds"));
    }
    if let Some(data) = data_dir() {
        roots.push(data.with_file_name("ddnet"));
        roots.push(data.with_file_name("DDNet"));
    }
    if let Some(home) = absolute("HOME") {
        roots.push(home.join(".ddnet"));
        if cfg!(target_os = "linux") {
            let flatpak = home.join(".var/app/tw.ddnet.ddnet");
            roots.push(flatpak.join("data/ddnet"));
            roots.push(flatpak.join(".teeworlds"));
        }
        roots.push(home.join(".teeworlds"));
    }
    roots
}

// Junctions on Windows, like symbolic links, can lead out of either tree.
pub fn ordinary(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return false;
        }
    }
    meta.is_file() || meta.is_dir()
}

pub fn is_directory(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.is_dir() && ordinary(&m))
}

pub fn ddnet_dir() -> Option<PathBuf> {
    ddnet_candidates().into_iter().find(|p| is_directory(p))
}

// Called only for user data. Explicit --maps paths keep their original rules.
pub(crate) fn profile_maps(
    root: &Path,
    name: &str,
    seven: bool,
    crc: u32,
    sha: Option<[u8; 32]>,
) -> impl Iterator<Item = PathBuf> + use<> {
    let file = format!("{name}.map");
    let cache = root.join("downloadedmaps");
    [
        seven.then(|| root.join("maps7").join(&file)),
        Some(root.join("maps").join(file)),
        sha.map(|hash| cache.join(format!("{name}_{}.map", crate::download::digest_hex(&hash)))),
        Some(cache.join(format!("{name}_{crc:08x}.map"))),
    ]
    .into_iter()
    .flatten()
    .filter(|path| {
        path.parent().is_some_and(is_directory)
            && path
                .symlink_metadata()
                .is_ok_and(|m| ordinary(&m) && m.is_file())
    })
}
