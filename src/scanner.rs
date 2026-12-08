use crate::model::{now_secs, FileCategory, FileNode, ScanTree};
use rayon::prelude::*;
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, UNIX_EPOCH};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

#[derive(Clone)]
pub struct ScanProgress {
    pub files_scanned: Arc<AtomicU64>,
    pub dirs_scanned: Arc<AtomicU64>,
    pub bytes_scanned: Arc<AtomicU64>,
    pub skipped_errors: Arc<AtomicU64>,
    pub cancel: Arc<AtomicBool>,
    pub current_path: Arc<Mutex<String>>,
}

impl ScanProgress {
    pub fn new() -> Self {
        Self {
            files_scanned: Arc::new(AtomicU64::new(0)),
            dirs_scanned: Arc::new(AtomicU64::new(0)),
            bytes_scanned: Arc::new(AtomicU64::new(0)),
            skipped_errors: Arc::new(AtomicU64::new(0)),
            cancel: Arc::new(AtomicBool::new(false)),
            current_path: Arc::new(Mutex::new(String::new())),
        }
    }
}

struct TempDirTree {
    name: String,
    modified_secs: u64,
    total_size: u64,
    file_count: u64,
    dir_count: u64,
    files: Vec<TempFile>,
    subdirs: Vec<TempDirTree>,
}

struct TempFile {
    name: String,
    ext: String,
    size: u64,
    modified_secs: u64,
    category: FileCategory,
}

fn system_time_to_secs(t: std::io::Result<std::time::SystemTime>) -> u64 {
    t.ok()
        .and_then(|st| st.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn scan_dir_recursive(path: &Path, name: String, progress: &ScanProgress, depth: usize) -> TempDirTree {
    let mut tree = TempDirTree {
        name,
        modified_secs: 0,
        total_size: 0,
        file_count: 0,
        dir_count: 0,
        files: Vec::new(),
        subdirs: Vec::new(),
    };

    if progress.cancel.load(Ordering::Relaxed) {
        return tree;
    }

    progress.dirs_scanned.fetch_add(1, Ordering::Relaxed);
    if depth <= 3 {
        if let Ok(mut cur) = progress.current_path.try_lock() {
            *cur = path.to_string_lossy().to_string();
        }
    }

    let entries = match fs::read_dir(path) {
        Ok(rd) => rd,
        Err(_) => {
            progress.skipped_errors.fetch_add(1, Ordering::Relaxed);
            return tree;
        }
    };

    let mut subdir_paths: Vec<(PathBuf, String, u64)> = Vec::new();

    for entry_res in entries {
        if progress.cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(entry) = entry_res else {
            progress.skipped_errors.fetch_add(1, Ordering::Relaxed);
            continue;
        };

        let Ok(meta) = entry.metadata() else {
            progress.skipped_errors.fetch_add(1, Ordering::Relaxed);
            continue;
        };

        // Skip symlinks and NTFS junctions to avoid loops and double-counting
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            continue;
        }

        let entry_name = entry.file_name().to_string_lossy().to_string();
        let mod_secs = system_time_to_secs(meta.modified());

        if meta.is_dir() {
            subdir_paths.push((entry.path(), entry_name, mod_secs));
        } else {
            let size = meta.len();
            let ext = Path::new(&entry_name)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_string();
            let category = FileCategory::from_ext(&ext);

            tree.total_size = tree.total_size.saturating_add(size);
            tree.file_count += 1;
            progress.files_scanned.fetch_add(1, Ordering::Relaxed);
            progress.bytes_scanned.fetch_add(size, Ordering::Relaxed);

            tree.files.push(TempFile {
                name: entry_name,
                ext,
                size,
                modified_secs: mod_secs,
                category,
            });
        }
    }

    if !subdir_paths.is_empty() && !progress.cancel.load(Ordering::Relaxed) {
        // Use rayon parallelism for upper levels; sequential for deep levels to avoid overhead
        let subtrees: Vec<TempDirTree> = if depth < 4 && subdir_paths.len() > 1 {
            subdir_paths
                .into_par_iter()
                .map(|(p, n, mod_s)| {
                    let mut sub = scan_dir_recursive(&p, n, progress, depth + 1);
                    if sub.modified_secs == 0 {
                        sub.modified_secs = mod_s;
                    }
                    sub
                })
                .collect()
        } else {
            subdir_paths
                .into_iter()
                .map(|(p, n, mod_s)| {
                    let mut sub = scan_dir_recursive(&p, n, progress, depth + 1);
                    if sub.modified_secs == 0 {
                        sub.modified_secs = mod_s;
                    }
                    sub
                })
                .collect()
        };

        for sub in subtrees {
            tree.total_size = tree.total_size.saturating_add(sub.total_size);
            tree.file_count += sub.file_count;
            tree.dir_count += 1 + sub.dir_count;
            if sub.modified_secs > tree.modified_secs {
                tree.modified_secs = sub.modified_secs;
            }
            tree.subdirs.push(sub);
        }
    }

    tree
}

fn flatten_tree(
    temp: TempDirTree,
    parent: Option<usize>,
    nodes: &mut Vec<FileNode>,
) -> usize {
    let id = nodes.len();
    nodes.push(FileNode {
        id,
        parent,
        name: temp.name,
        ext: String::new(),
        is_dir: true,
        size: temp.total_size,
        file_count: temp.file_count,
        dir_count: temp.dir_count,
        modified_secs: temp.modified_secs,
        children: Vec::with_capacity(temp.subdirs.len() + temp.files.len()),
        category: FileCategory::Other,
    });

    let mut child_ids = Vec::with_capacity(temp.subdirs.len() + temp.files.len());

    for sub in temp.subdirs {
        let cid = flatten_tree(sub, Some(id), nodes);
        child_ids.push(cid);
    }

    for f in temp.files {
        let fid = nodes.len();
        nodes.push(FileNode {
            id: fid,
            parent: Some(id),
            name: f.name,
            ext: f.ext,
            is_dir: false,
            size: f.size,
            file_count: 1,
            dir_count: 0,
            modified_secs: f.modified_secs,
            children: Vec::new(),
            category: f.category,
        });
        child_ids.push(fid);
    }

    // Sort children descending by size for TreeSize & Squarified Treemap
    child_ids.sort_unstable_by(|&a, &b| nodes[b].size.cmp(&nodes[a].size));
    nodes[id].children = child_ids;
    id
}

pub fn scan_path(root_path: &str, progress: &ScanProgress) -> ScanTree {
    let start = Instant::now();
    let path = Path::new(root_path);
    let root_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| root_path.to_string());

    let temp_root = scan_dir_recursive(path, root_name, progress, 0);
    let mut nodes = Vec::with_capacity(
        (temp_root.file_count + temp_root.dir_count + 1).min(2_000_000) as usize,
    );
    let root_id = flatten_tree(temp_root, None, &mut nodes);

    ScanTree {
        root_path: root_path.to_string(),
        root_id,
        nodes,
        scan_duration_ms: start.elapsed().as_millis() as u64,
        used_mft: false,
        skipped_errors: progress.skipped_errors.load(Ordering::Relaxed),
        timestamp_secs: now_secs(),
    }
}
