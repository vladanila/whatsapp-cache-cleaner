use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheCategory {
    Media,
    AppCache,
}

#[derive(Debug, Clone)]
pub struct CacheTarget {
    pub category: CacheCategory,
    pub description: String,
    pub path: PathBuf,
    pub recreate: bool,
    pub bytes: u64,
    pub files: usize,
    pub selected: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ScanResult {
    pub whatsapp_detected: bool,
    pub targets: Vec<CacheTarget>,
    pub media_bytes: u64,
    pub media_files: usize,
    pub app_bytes: u64,
    pub app_files: usize,
}

impl ScanResult {
    pub fn total_bytes(&self) -> u64 {
        self.media_bytes + self.app_bytes
    }

    pub fn total_files(&self) -> usize {
        self.media_files + self.app_files
    }

    pub fn selected_bytes(&self) -> u64 {
        self.targets
            .iter()
            .filter(|t| t.selected)
            .map(|t| t.bytes)
            .sum()
    }

    pub fn selected_files(&self) -> usize {
        self.targets
            .iter()
            .filter(|t| t.selected)
            .map(|t| t.files)
            .sum()
    }
}

#[derive(Debug, Clone)]
pub struct TargetCleanResult {
    pub description: String,
    pub freed_bytes: u64,
    pub removed_files: usize,
}

#[derive(Debug, Clone, Default)]
pub struct CleanSummary {
    pub total_freed_bytes: u64,
    pub total_removed_files: usize,
    pub total_skipped_items: usize,
    pub details: Vec<TargetCleanResult>,
    pub aborted_message: Option<String>,
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;

    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.2} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub fn scan_system_cache() -> ScanResult {
    let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let app_data = std::env::var_os("APPDATA").map(PathBuf::from);
    scan_with_roots(local_app_data.as_deref(), app_data.as_deref())
}

pub fn scan_with_roots(local_app_data: Option<&Path>, app_data: Option<&Path>) -> ScanResult {
    let mut whatsapp_detected = false;
    let mut targets = Vec::new();

    if let Some(local) = local_app_data {
        let packages_dir = local.join("Packages");
        if let Ok(entries) = fs::read_dir(&packages_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if !name.contains("whatsapp") {
                    continue;
                }
                whatsapp_detected = true;

                // Discover all 'transfers' folders dynamically inside LocalState (covers any session hash or shared dir)
                let local_state = path.join("LocalState");
                if local_state.is_dir() {
                    let mut transfer_dirs = Vec::new();
                    find_transfers_dirs(&local_state, &mut transfer_dirs);
                    for t_dir in transfer_dirs {
                        let parent_name = t_dir
                            .parent()
                            .and_then(|p| p.file_name())
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "session".to_string());
                        let (bytes, files) = measure_dir(&t_dir);
                        targets.push(CacheTarget {
                            category: CacheCategory::Media,
                            description: format!("Downloaded Media ({parent_name}\\transfers)"),
                            path: t_dir,
                            recreate: true,
                            bytes,
                            files,
                            selected: true,
                        });
                    }
                }

                // Standardized WebView2 / Chromium / AppContainer cache locations
                let app_cache_defs: &[(&str, &str, bool)] = &[
                    ("LocalCache\\EBWebView\\Default\\Cache", "WebView2 HTTP & Media Stream Cache", true),
                    ("LocalCache\\EBWebView\\Default\\Code Cache", "WebView2 Compiled JS & WASM Cache", true),
                    ("LocalCache\\EBWebView\\Default\\GPUCache", "GPU Shader & Pipeline Cache", true),
                    ("LocalCache\\EBWebView\\Default\\DawnGraphiteCache", "Dawn Graphite Graphics Cache", false),
                    ("LocalCache\\EBWebView\\Default\\DawnWebGPUCache", "Dawn WebGPU Cache", false),
                    ("LocalCache\\EBWebView\\Default\\Service Worker\\CacheStorage", "Service Worker Offline Storage", false),
                    ("LocalCache\\EBWebView\\Default\\Service Worker\\ScriptCache", "Service Worker Script Cache", false),
                    ("LocalCache\\EBWebView\\GrShaderCache", "Skia GrShader Graphics Cache", false),
                    ("LocalCache\\EBWebView\\GPUPersistentCache", "WebView2 GPU Persistent Cache", false),
                    ("LocalCache\\EBWebView\\ShaderCache", "Chromium Shader Cache", false),
                    ("LocalCache\\EBWebView\\Crashpad", "Crash Dump Reports", false),
                    ("LocalCache\\EBWebView\\component_crx_cache", "Component Extension Download Cache", false),
                    ("LocalState\\rotatedLogs", "Archived Application Logs", true),
                    ("AC\\Temp", "AppContainer Temporary Files", true),
                    ("AC\\INetCache", "AppContainer Internet Cache", true),
                    ("TempState", "Application Temporary State", true),
                ];

                for (rel, desc, recreate) in app_cache_defs {
                    let candidate = path.join(rel);
                    if candidate.is_dir() {
                        let (bytes, files) = measure_dir(&candidate);
                        targets.push(CacheTarget {
                            category: CacheCategory::AppCache,
                            description: (*desc).to_string(),
                            path: candidate,
                            recreate: *recreate,
                            bytes,
                            files,
                            selected: true,
                        });
                    }
                }
            }
        }

        // Legacy LocalAppData Win32 path
        let legacy_local_cache = local.join("WhatsApp\\Cache");
        if legacy_local_cache.is_dir() {
            whatsapp_detected = true;
            let (bytes, files) = measure_dir(&legacy_local_cache);
            targets.push(CacheTarget {
                category: CacheCategory::AppCache,
                description: "Legacy Local Cache".to_string(),
                path: legacy_local_cache,
                recreate: true,
                bytes,
                files,
                selected: true,
            });
        }
    }

    // Legacy Roaming AppData Electron / Win32 paths
    if let Some(roaming) = app_data {
        let legacy_root = roaming.join("WhatsApp");
        if legacy_root.is_dir() {
            whatsapp_detected = true;
            let legacy_defs: &[(&str, &str, bool)] = &[
                ("Cache", "Legacy WhatsApp HTTP Cache", true),
                ("Code Cache", "Legacy JavaScript Code Cache", true),
                ("GPUCache", "Legacy GPU Cache", true),
                ("Service Worker\\CacheStorage", "Legacy Service Worker Cache", false),
                ("Service Worker\\ScriptCache", "Legacy Service Worker Scripts", false),
                ("logs", "Legacy Application Logs", true),
            ];
            for (rel, desc, recreate) in legacy_defs {
                let candidate = legacy_root.join(rel);
                if candidate.is_dir() {
                    let (bytes, files) = measure_dir(&candidate);
                    targets.push(CacheTarget {
                        category: CacheCategory::AppCache,
                        description: (*desc).to_string(),
                        path: candidate,
                        recreate: *recreate,
                        bytes,
                        files,
                        selected: true,
                    });
                }
            }
        }
    }

    // Sort so Media comes first, then largest caches at the top
    targets.sort_by(|a, b| {
        let cat_ord = match (a.category, b.category) {
            (CacheCategory::Media, CacheCategory::AppCache) => std::cmp::Ordering::Less,
            (CacheCategory::AppCache, CacheCategory::Media) => std::cmp::Ordering::Greater,
            _ => std::cmp::Ordering::Equal,
        };
        cat_ord.then_with(|| b.bytes.cmp(&a.bytes))
    });

    let mut result = ScanResult {
        whatsapp_detected,
        targets,
        ..Default::default()
    };

    for t in &result.targets {
        match t.category {
            CacheCategory::Media => {
                result.media_bytes += t.bytes;
                result.media_files += t.files;
            }
            CacheCategory::AppCache => {
                result.app_bytes += t.bytes;
                result.app_files += t.files;
            }
        }
    }

    result
}

fn find_transfers_dirs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() || !ft.is_dir() {
            continue;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name == "transfers" {
            out.push(path);
        } else if name != "rotatedlogs" {
            find_transfers_dirs(&path, out);
        }
    }
}

pub fn measure_dir(dir: &Path) -> (u64, usize) {
    let mut total_bytes = 0u64;
    let mut total_files = 0usize;
    let mut stack = vec![dir.to_path_buf()];

    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file() {
                total_files += 1;
                if let Ok(meta) = entry.metadata() {
                    total_bytes += meta.len();
                }
            }
        }
    }

    (total_bytes, total_files)
}

pub fn clean_targets(targets: &[CacheTarget]) -> CleanSummary {
    let mut summary = CleanSummary::default();

    for target in targets {
        if !target.selected || !target.path.is_dir() {
            continue;
        }

        let (bytes_before, files_before) = measure_dir(&target.path);
        let skipped = clear_dir_contents(&target.path);

        if target.recreate && !target.path.exists() {
            let _ = fs::create_dir_all(&target.path);
        }

        let (bytes_after, files_after) = measure_dir(&target.path);
        let freed_bytes = bytes_before.saturating_sub(bytes_after);
        let removed_files = files_before.saturating_sub(files_after);

        summary.total_freed_bytes += freed_bytes;
        summary.total_removed_files += removed_files;
        summary.total_skipped_items += skipped;
        summary.details.push(TargetCleanResult {
            description: target.description.clone(),
            freed_bytes,
            removed_files,
        });
    }

    summary
}

fn clear_dir_contents(dir: &Path) -> usize {
    let mut skipped = 0usize;
    let Ok(entries) = fs::read_dir(dir) else {
        return 1;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            if fs::remove_dir_all(&path).is_err() {
                // Fall back to recursive granular deletion so locked individual files don't block sibling cleanup
                skipped += clear_dir_contents(&path);
                let _ = fs::remove_dir(&path);
            }
        } else if fs::remove_file(&path).is_err() {
            skipped += 1;
        }
    }

    skipped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_bytes() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.00 KB");
        assert_eq!(format_bytes(1024 * 1024), "1.00 MB");
        assert_eq!(format_bytes(2 * 1024 * 1024 * 1024), "2.00 GB");
    }

    #[test]
    fn test_format_count() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(42), "42");
        assert_eq!(format_count(1234), "1,234");
        assert_eq!(format_count(1234567), "1,234,567");
    }

    #[test]
    fn test_scan_and_clean_preserves_session() {
        let base = std::env::temp_dir().join(format!("wa_rs_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);

        let local = base.join("Local");
        let pkg = local.join("Packages\\5319275A.WhatsAppDesktop_test");
        let transfers = pkg.join("LocalState\\sessions\\ABC123\\transfers\\2026-49");
        let cache = pkg.join("LocalCache\\EBWebView\\Default\\Cache\\Cache_Data");
        let session_db = pkg.join("LocalState\\session.db");
        let indexed_db = pkg.join("LocalCache\\EBWebView\\Default\\IndexedDB\\keep.bin");

        fs::create_dir_all(&transfers).unwrap();
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(indexed_db.parent().unwrap()).unwrap();

        fs::write(transfers.join("photo[1].jpg"), vec![b'x'; 2048]).unwrap();
        fs::write(cache.join("data_0"), vec![b'y'; 4096]).unwrap();
        fs::write(&session_db, b"SESSION_DATA").unwrap();
        fs::write(&indexed_db, b"INDEXED_DATA").unwrap();

        let scan = scan_with_roots(Some(&local), None);
        assert!(scan.whatsapp_detected);
        assert_eq!(scan.media_bytes, 2048);
        assert_eq!(scan.media_files, 1);
        assert_eq!(scan.app_bytes, 4096);
        assert_eq!(scan.app_files, 1);
        assert_eq!(scan.total_bytes(), 6144);

        let summary = clean_targets(&scan.targets);
        assert_eq!(summary.total_freed_bytes, 6144);
        assert_eq!(summary.total_removed_files, 2);
        assert_eq!(summary.total_skipped_items, 0);

        // Protected databases must remain untouched, and root cache dirs recreated
        assert!(session_db.exists());
        assert!(indexed_db.exists());
        assert!(pkg.join("LocalState\\sessions\\ABC123\\transfers").exists());
        assert!(pkg.join("LocalCache\\EBWebView\\Default\\Cache").exists());

        let after_scan = scan_with_roots(Some(&local), None);
        assert_eq!(after_scan.total_bytes(), 0);
        assert_eq!(after_scan.total_files(), 0);

        let _ = fs::remove_dir_all(&base);
    }
}
