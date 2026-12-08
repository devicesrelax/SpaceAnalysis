use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FileCategory {
    Video,
    Audio,
    Image,
    Archive,
    Document,
    Code,
    Executable,
    System,
    Other,
}

impl FileCategory {
    pub fn from_ext(ext: &str) -> Self {
        match ext.to_ascii_lowercase().as_str() {
            "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "mpg" | "mpeg" => {
                Self::Video
            }
            "mp3" | "wav" | "flac" | "aac" | "ogg" | "wma" | "m4a" | "opus" => Self::Audio,
            "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "svg" | "ico" | "tiff" | "raw"
            | "psd" | "heic" => Self::Image,
            "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "iso" | "cab" | "zst" => {
                Self::Archive
            }
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "md" | "rtf"
            | "csv" | "odt" | "epub" => Self::Document,
            "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "cpp" | "h" | "hpp" | "cs"
            | "java" | "go" | "html" | "css" | "json" | "xml" | "yaml" | "yml" | "toml"
            | "sql" | "sh" | "ps1" => Self::Code,
            "exe" | "msi" | "dll" | "bat" | "cmd" | "com" | "appx" | "msix" => Self::Executable,
            "sys" | "tmp" | "log" | "bak" | "dmp" | "cab_" | "etl" | "evtx" | "dat" | "db" => {
                Self::System
            }
            _ => Self::Other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Video => "Video",
            Self::Audio => "Audio",
            Self::Image => "Image",
            Self::Archive => "Archive",
            Self::Document => "Document",
            Self::Code => "Code / Dev",
            Self::Executable => "App / DLL",
            Self::System => "System / Log",
            Self::Other => "Other",
        }
    }

    pub fn color(self) -> egui::Color32 {
        match self {
            Self::Video => egui::Color32::from_rgb(225, 85, 105),
            Self::Audio => egui::Color32::from_rgb(165, 105, 225),
            Self::Image => egui::Color32::from_rgb(56, 152, 236),
            Self::Archive => egui::Color32::from_rgb(234, 158, 52),
            Self::Document => egui::Color32::from_rgb(52, 184, 128),
            Self::Code => egui::Color32::from_rgb(45, 196, 206),
            Self::Executable => egui::Color32::from_rgb(238, 118, 72),
            Self::System => egui::Color32::from_rgb(100, 116, 139),
            Self::Other => egui::Color32::from_rgb(130, 140, 155),
        }
    }

    pub const ALL: [Self; 9] = [
        Self::Video,
        Self::Audio,
        Self::Image,
        Self::Archive,
        Self::Document,
        Self::Code,
        Self::Executable,
        Self::System,
        Self::Other,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileNode {
    pub id: usize,
    pub parent: Option<usize>,
    pub name: String,
    pub ext: String,
    pub is_dir: bool,
    pub size: u64,
    pub file_count: u64,
    pub dir_count: u64,
    pub modified_secs: u64,
    pub children: Vec<usize>,
    pub category: FileCategory,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanTree {
    pub root_path: String,
    pub root_id: usize,
    pub nodes: Vec<FileNode>,
    pub scan_duration_ms: u64,
    pub used_mft: bool,
    pub skipped_errors: u64,
    pub timestamp_secs: u64,
}

impl ScanTree {
    pub fn node(&self, id: usize) -> Option<&FileNode> {
        self.nodes.get(id)
    }

    pub fn full_path(&self, mut id: usize) -> String {
        let mut parts = Vec::new();
        while let Some(node) = self.nodes.get(id) {
            if node.parent.is_none() {
                parts.push(self.root_path.trim_end_matches(['\\', '/']).to_string());
                break;
            }
            parts.push(node.name.clone());
            if let Some(p) = node.parent {
                id = p;
            } else {
                break;
            }
        }
        parts.reverse();
        if parts.len() == 1 && parts[0].ends_with(':') {
            format!("{}\\", parts[0])
        } else {
            parts.join("\\")
        }
    }

    pub fn ancestors(&self, mut id: usize) -> Vec<usize> {
        let mut chain = Vec::new();
        while let Some(node) = self.nodes.get(id) {
            chain.push(id);
            if let Some(p) = node.parent {
                id = p;
            } else {
                break;
            }
        }
        chain.reverse();
        chain
    }

    /// Recomputes sizes and counts bottom-up after a deletion.
    pub fn remove_node_from_tree(&mut self, target_id: usize) {
        let Some(target) = self.nodes.get(target_id).cloned() else {
            return;
        };
        let Some(parent_id) = target.parent else {
            return;
        };
        if let Some(parent) = self.nodes.get_mut(parent_id) {
            parent.children.retain(|&c| c != target_id);
        }
        let delta_size = target.size;
        let delta_files = if target.is_dir {
            target.file_count
        } else {
            1
        };
        let delta_dirs = if target.is_dir {
            target.dir_count + 1
        } else {
            0
        };

        let mut cur = Some(parent_id);
        while let Some(cid) = cur {
            if let Some(node) = self.nodes.get_mut(cid) {
                node.size = node.size.saturating_sub(delta_size);
                node.file_count = node.file_count.saturating_sub(delta_files);
                node.dir_count = node.dir_count.saturating_sub(delta_dirs);
                cur = node.parent;
            } else {
                break;
            }
        }

        if let Some(node) = self.nodes.get_mut(target_id) {
            node.size = 0;
            node.children.clear();
        }
    }
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;
    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

pub fn format_count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub fn format_timestamp(secs: u64) -> String {
    if secs == 0 {
        return "-".to_string();
    }
    // Simple UTC-to-date calculation (Howard Hinnant's civil_from_days algorithm)
    let days = (secs / 86400) as i64;
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}", y, m, d)
}

#[derive(Debug, Clone, Default)]
pub struct FilterQuery {
    pub raw: String,
    pub text_terms: Vec<String>,
    pub ext_terms: Vec<String>,
    pub min_size: Option<u64>,
}

impl FilterQuery {
    pub fn parse(raw: &str) -> Self {
        let mut q = Self {
            raw: raw.to_string(),
            ..Default::default()
        };
        for token in raw.split([';', ' ']).map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(rest) = token.strip_prefix('>') {
                if let Some(sz) = parse_size_str(rest) {
                    q.min_size = Some(sz);
                    continue;
                }
            }
            if let Some(ext) = token.strip_prefix("*.") {
                q.ext_terms.push(ext.to_ascii_lowercase());
            } else if let Some(ext) = token.strip_prefix('.') {
                q.ext_terms.push(ext.to_ascii_lowercase());
            } else {
                q.text_terms.push(token.to_ascii_lowercase());
            }
        }
        q
    }

    pub fn is_empty(&self) -> bool {
        self.text_terms.is_empty() && self.ext_terms.is_empty() && self.min_size.is_none()
    }

    pub fn matches(&self, node: &FileNode) -> bool {
        if let Some(min_sz) = self.min_size {
            if node.size < min_sz {
                return false;
            }
        }
        if !self.ext_terms.is_empty() && !node.is_dir {
            let ext_lower = node.ext.to_ascii_lowercase();
            if !self.ext_terms.iter().any(|e| e == &ext_lower) {
                return false;
            }
        }
        if !self.text_terms.is_empty() {
            let name_lower = node.name.to_ascii_lowercase();
            if !self.text_terms.iter().all(|t| name_lower.contains(t)) {
                return false;
            }
        }
        true
    }
}

fn parse_size_str(s: &str) -> Option<u64> {
    let s = s.trim().to_ascii_uppercase();
    let (num_str, mult) = if let Some(v) = s.strip_suffix("TB") {
        (v, 1024_u64 * 1024 * 1024 * 1024)
    } else if let Some(v) = s.strip_suffix("GB") {
        (v, 1024_u64 * 1024 * 1024)
    } else if let Some(v) = s.strip_suffix("MB") {
        (v, 1024_u64 * 1024)
    } else if let Some(v) = s.strip_suffix("KB") {
        (v, 1024_u64)
    } else if let Some(v) = s.strip_suffix('G') {
        (v, 1024_u64 * 1024 * 1024)
    } else if let Some(v) = s.strip_suffix('M') {
        (v, 1024_u64 * 1024)
    } else if let Some(v) = s.strip_suffix('K') {
        (v, 1024_u64)
    } else if let Some(v) = s.strip_suffix('B') {
        (v, 1_u64)
    } else {
        (s.as_str(), 1_u64)
    };
    let num: f64 = num_str.trim().parse().ok()?;
    Some((num * mult as f64) as u64)
}
