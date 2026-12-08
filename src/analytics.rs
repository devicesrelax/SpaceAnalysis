use crate::model::{
    format_bytes, format_count, format_timestamp, now_secs, FileCategory, ScanTree,
};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;

#[derive(Debug, Clone)]
pub struct CategoryStat {
    pub category: FileCategory,
    pub total_bytes: u64,
    pub file_count: u64,
}

#[derive(Debug, Clone)]
pub struct ExtStat {
    pub ext: String,
    pub total_bytes: u64,
    pub file_count: u64,
}

#[derive(Debug, Clone)]
pub struct FileEntrySummary {
    pub node_id: usize,
    pub name: String,
    pub path: String,
    pub size: u64,
    pub modified_secs: u64,
}

#[derive(Debug, Clone)]
pub struct DuplicateGroup {
    pub size: u64,
    pub hash_hex: String,
    pub files: Vec<FileEntrySummary>,
}

impl DuplicateGroup {
    pub fn wasted_bytes(&self) -> u64 {
        self.size.saturating_mul(self.files.len().saturating_sub(1) as u64)
    }
}

#[derive(Debug, Clone)]
pub struct SnapshotDiffItem {
    pub path: String,
    pub old_size: u64,
    pub new_size: u64,
    pub delta: i64,
}

fn collect_subtree_ids(tree: &ScanTree, root_id: usize) -> Vec<usize> {
    let mut stack = vec![root_id];
    let mut out = Vec::new();
    while let Some(id) = stack.pop() {
        out.push(id);
        if let Some(node) = tree.node(id) {
            for &cid in &node.children {
                stack.push(cid);
            }
        }
    }
    out
}

pub fn compute_category_and_ext_stats(
    tree: &ScanTree,
    root_id: usize,
) -> (Vec<CategoryStat>, Vec<ExtStat>) {
    let mut cat_map: HashMap<FileCategory, (u64, u64)> = HashMap::new();
    let mut ext_map: HashMap<String, (u64, u64)> = HashMap::new();

    for id in collect_subtree_ids(tree, root_id) {
        let Some(node) = tree.node(id) else {
            continue;
        };
        if node.is_dir || node.size == 0 {
            continue;
        }
        let ce = cat_map.entry(node.category).or_insert((0, 0));
        ce.0 += node.size;
        ce.1 += 1;

        let ext_key = if node.ext.is_empty() {
            "(no ext)".to_string()
        } else {
            format!(".{}", node.ext.to_ascii_lowercase())
        };
        let ee = ext_map.entry(ext_key).or_insert((0, 0));
        ee.0 += node.size;
        ee.1 += 1;
    }

    let mut cats: Vec<CategoryStat> = cat_map
        .into_iter()
        .map(|(category, (total_bytes, file_count))| CategoryStat {
            category,
            total_bytes,
            file_count,
        })
        .collect();
    cats.sort_by(|a, b| b.total_bytes.cmp(&a.total_bytes));

    let mut exts: Vec<ExtStat> = ext_map
        .into_iter()
        .map(|(ext, (total_bytes, file_count))| ExtStat {
            ext,
            total_bytes,
            file_count,
        })
        .collect();
    exts.sort_by(|a, b| b.total_bytes.cmp(&a.total_bytes));
    exts.truncate(30);

    (cats, exts)
}

pub fn find_top_largest_files(
    tree: &ScanTree,
    root_id: usize,
    limit: usize,
) -> Vec<FileEntrySummary> {
    let mut files: Vec<usize> = collect_subtree_ids(tree, root_id)
        .into_iter()
        .filter(|&id| tree.node(id).is_some_and(|n| !n.is_dir && n.size > 0))
        .collect();

    files.sort_unstable_by(|&a, &b| tree.nodes[b].size.cmp(&tree.nodes[a].size));
    files.truncate(limit);

    files
        .into_iter()
        .filter_map(|id| {
            let n = tree.node(id)?;
            Some(FileEntrySummary {
                node_id: id,
                name: n.name.clone(),
                path: tree.full_path(id),
                size: n.size,
                modified_secs: n.modified_secs,
            })
        })
        .collect()
}

pub fn find_old_or_temp_files(
    tree: &ScanTree,
    root_id: usize,
    older_than_days: u64,
    only_temp_patterns: bool,
    min_size: u64,
    limit: usize,
) -> Vec<FileEntrySummary> {
    let cutoff = now_secs().saturating_sub(older_than_days * 86400);
    let temp_exts = ["tmp", "temp", "log", "bak", "old", "dmp", "cache", "chk"];

    let mut matched: Vec<usize> = collect_subtree_ids(tree, root_id)
        .into_iter()
        .filter(|&id| {
            let Some(n) = tree.node(id) else {
                return false;
            };
            if n.is_dir || n.size < min_size {
                return false;
            }
            let is_temp = temp_exts.contains(&n.ext.to_ascii_lowercase().as_str())
                || n.name.to_ascii_lowercase().contains("cache");
            if only_temp_patterns {
                return is_temp;
            }
            (older_than_days == 0 || (n.modified_secs > 0 && n.modified_secs < cutoff)) || is_temp
        })
        .collect();

    matched.sort_unstable_by(|&a, &b| tree.nodes[b].size.cmp(&tree.nodes[a].size));
    matched.truncate(limit);

    matched
        .into_iter()
        .filter_map(|id| {
            let n = tree.node(id)?;
            Some(FileEntrySummary {
                node_id: id,
                name: n.name.clone(),
                path: tree.full_path(id),
                size: n.size,
                modified_secs: n.modified_secs,
            })
        })
        .collect()
}

fn hash_file_prefix(path: &str) -> Option<[u8; 32]> {
    let mut f = File::open(path).ok()?;
    let mut buf = [0u8; 4096];
    let n = f.read(&mut buf).ok()?;
    let mut hasher = Sha256::new();
    hasher.update(&buf[..n]);
    Some(hasher.finalize().into())
}

fn hash_file_full(path: &str) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut buf = [0u8; 65536];
    let mut hasher = Sha256::new();
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    Some(digest.iter().map(|b| format!("{:02x}", b)).collect())
}

pub fn find_duplicates(
    tree: &ScanTree,
    root_id: usize,
    min_size: u64,
) -> Vec<DuplicateGroup> {
    // Stage 1: Group by exact file size
    let mut by_size: HashMap<u64, Vec<(usize, String)>> = HashMap::new();
    for id in collect_subtree_ids(tree, root_id) {
        let Some(n) = tree.node(id) else {
            continue;
        };
        if !n.is_dir && n.size >= min_size {
            by_size
                .entry(n.size)
                .or_default()
                .push((id, tree.full_path(id)));
        }
    }

    let size_candidates: Vec<(u64, Vec<(usize, String)>)> = by_size
        .into_iter()
        .filter(|(_, list)| list.len() > 1)
        .collect();

    // Stage 2: Parallel 4KB prefix hash
    let prefix_groups: Vec<(u64, Vec<(usize, String)>)> = size_candidates
        .into_par_iter()
        .flat_map(|(sz, list)| {
            let mut map: HashMap<[u8; 32], Vec<(usize, String)>> = HashMap::new();
            for (id, path) in list {
                if let Some(h) = hash_file_prefix(&path) {
                    map.entry(h).or_default().push((id, path));
                }
            }
            map.into_values()
                .filter(|g| g.len() > 1)
                .map(|g| (sz, g))
                .collect::<Vec<_>>()
        })
        .collect();

    // Stage 3: Parallel full-file SHA-256 hash
    let mut groups: Vec<DuplicateGroup> = prefix_groups
        .into_par_iter()
        .flat_map(|(sz, list)| {
            let mut map: HashMap<String, Vec<FileEntrySummary>> = HashMap::new();
            for (id, path) in list {
                if let Some(full_h) = hash_file_full(&path) {
                    if let Some(n) = tree.node(id) {
                        map.entry(full_h).or_default().push(FileEntrySummary {
                            node_id: id,
                            name: n.name.clone(),
                            path,
                            size: n.size,
                            modified_secs: n.modified_secs,
                        });
                    }
                }
            }
            map.into_iter()
                .filter(|(_, files)| files.len() > 1)
                .map(|(hash_hex, files)| DuplicateGroup {
                    size: sz,
                    hash_hex,
                    files,
                })
                .collect::<Vec<_>>()
        })
        .collect();

    groups.sort_by(|a, b| b.wasted_bytes().cmp(&a.wasted_bytes()));
    groups
}

pub fn compare_snapshots(old: &ScanTree, new: &ScanTree) -> Vec<SnapshotDiffItem> {
    let mut old_dirs: HashMap<String, u64> = HashMap::new();
    for n in &old.nodes {
        if n.is_dir {
            old_dirs.insert(old.full_path(n.id), n.size);
        }
    }

    let mut diffs = Vec::new();
    for n in &new.nodes {
        if !n.is_dir {
            continue;
        }
        let path = new.full_path(n.id);
        let old_size = old_dirs.remove(&path).unwrap_or(0);
        if old_size != n.size {
            let delta = n.size as i64 - old_size as i64;
            if delta.abs() >= 1024 * 1024 {
                diffs.push(SnapshotDiffItem {
                    path,
                    old_size,
                    new_size: n.size,
                    delta,
                });
            }
        }
    }

    for (path, old_size) in old_dirs {
        if old_size >= 1024 * 1024 {
            diffs.push(SnapshotDiffItem {
                path,
                old_size,
                new_size: 0,
                delta: -(old_size as i64),
            });
        }
    }

    diffs.sort_by(|a, b| b.delta.abs().cmp(&a.delta.abs()));
    diffs.truncate(300);
    diffs
}

pub fn export_csv(tree: &ScanTree, root_id: usize, out_path: &str) -> Result<(), String> {
    let mut csv = String::from("Type,Name,Path,SizeBytes,SizeFormatted,Files,Folders,Modified\n");
    if let Some(root) = tree.node(root_id) {
        let mut stack = vec![root.id];
        while let Some(id) = stack.pop() {
            if let Some(n) = tree.node(id) {
                let kind = if n.is_dir { "DIR" } else { "FILE" };
                let path = tree.full_path(id).replace('"', "\"\"");
                let name = n.name.replace('"', "\"\"");
                csv.push_str(&format!(
                    "{},\"{}\",\"{}\",{},\"{}\",{},{},{}\n",
                    kind,
                    name,
                    path,
                    n.size,
                    format_bytes(n.size),
                    n.file_count,
                    n.dir_count,
                    format_timestamp(n.modified_secs)
                ));
                if n.is_dir {
                    for &cid in n.children.iter().rev() {
                        stack.push(cid);
                    }
                }
            }
        }
    }
    std::fs::write(out_path, csv).map_err(|e| e.to_string())
}

pub fn export_html(tree: &ScanTree, root_id: usize, out_path: &str) -> Result<(), String> {
    let Some(root) = tree.node(root_id) else {
        return Err("Invalid root node".to_string());
    };
    let top_files = find_top_largest_files(tree, root_id, 50);
    let mut rows = String::new();
    for &cid in &root.children {
        if let Some(c) = tree.node(cid) {
            let pct = if root.size > 0 {
                (c.size as f64 / root.size as f64) * 100.0
            } else {
                0.0
            };
            rows.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{:.1}%</td><td>{}</td><td>{}</td></tr>\n",
                if c.is_dir { "📁" } else { "📄" },
                html_escape(&c.name),
                format_bytes(c.size),
                pct,
                format_count(c.file_count),
                format_timestamp(c.modified_secs)
            ));
        }
    }

    let mut top_rows = String::new();
    for f in top_files {
        top_rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td></tr>\n",
            html_escape(&f.path),
            format_bytes(f.size),
            format_timestamp(f.modified_secs)
        ));
    }

    let html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>SpaceAnalysis Report - {root_path}</title>
<style>
body {{ font-family: Segoe UI, sans-serif; background: #111827; color: #e5e7eb; margin: 24px; }}
h1, h2 {{ color: #60a5fa; }}
table {{ border-collapse: collapse; width: 100%; margin-bottom: 24px; background: #1f2937; }}
th, td {{ border: 1px solid #374151; padding: 8px 10px; text-align: left; font-size: 13px; }}
th {{ background: #111827; }}
</style>
</head>
<body>
<h1>SpaceAnalysis Report</h1>
<p><strong>Root:</strong> {root_path} | <strong>Total Size:</strong> {total_size} | <strong>Files:</strong> {files} | <strong>Folders:</strong> {dirs}</p>
<h2>Direct Children</h2>
<table>
<tr><th>Type</th><th>Name</th><th>Size</th><th>% Parent</th><th>Files</th><th>Modified</th></tr>
{rows}
</table>
<h2>Top 50 Largest Files</h2>
<table>
<tr><th>Path</th><th>Size</th><th>Modified</th></tr>
{top_rows}
</table>
</body>
</html>"#,
        root_path = html_escape(&tree.full_path(root_id)),
        total_size = format_bytes(root.size),
        files = format_count(root.file_count),
        dirs = format_count(root.dir_count),
        rows = rows,
        top_rows = top_rows
    );
    std::fs::write(out_path, html).map_err(|e| e.to_string())
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
