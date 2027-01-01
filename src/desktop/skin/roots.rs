use std::path::PathBuf;

/// Search paths only. Folder actions and cache writes use Rivive's own paths.
pub(in crate::desktop) fn read_roots() -> Vec<PathBuf> {
    let mut roots = vec![];
    roots.extend(rivive::storage::data_dir());
    roots.extend(rivive::storage::ddnet_candidates());
    if cfg!(target_os = "linux") {
        for prefix in ["/usr/local/share", "/usr/share"] {
            for dir in ["ddnet", "games/ddnet"] {
                roots.push(PathBuf::from(prefix).join(dir));
            }
        }
    }
    roots
}
