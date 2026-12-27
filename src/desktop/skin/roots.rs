use std::{env, path::PathBuf};

/// Search paths only. Folder actions and cache writes use Rivive's own paths.
pub(in crate::desktop) fn read_roots() -> Vec<PathBuf> {
    let mut roots = vec![];
    if let Ok(demos) = super::demos::directory()
        && let Some(rivive) = demos.parent()
    {
        roots.push(rivive.to_owned());
        roots.push(rivive.with_file_name("ddnet"));
        roots.push(rivive.with_file_name("DDNet"));
    }
    if let Some(home) = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        if cfg!(target_os = "macos") {
            roots.push(home.join("Library/Application Support/DDNet"));
        }
        roots.push(home.join(".teeworlds"));
        roots.push(home.join(".ddnet"));
    }
    if cfg!(target_os = "linux") {
        for prefix in ["/usr/local/share", "/usr/share"] {
            for dir in ["ddnet", "games/ddnet"] {
                roots.push(PathBuf::from(prefix).join(dir));
            }
        }
    }
    roots
}
