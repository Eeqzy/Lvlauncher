use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};
use tokio::process::Command;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JavaInfo {
    pub path: String,
    pub version: String,
    pub major_version: u32,
}

#[tauri::command]
pub async fn find_java_installations() -> Result<Vec<JavaInfo>, String> {
    let mut candidate_paths: Vec<PathBuf> = Vec::new();
    let java_exe = if cfg!(target_os = "windows") {
        "java.exe"
    } else {
        "java"
    };

    // 1. JAVA_HOME
    if let Ok(java_home) = env::var("JAVA_HOME") {
        let p = PathBuf::from(java_home).join("bin").join(java_exe);
        if p.is_file() {
            candidate_paths.push(p);
        }
    }

    // 2. where java (Windows) / which java (Unix)
    let locate_cmd = if cfg!(target_os = "windows") {
        "where"
    } else {
        "which"
    };
    let mut cmd = Command::new(locate_cmd);
    cmd.arg("java");
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    if let Ok(output) = cmd.output().await {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    let p = PathBuf::from(trimmed);
                    if p.is_file() {
                        candidate_paths.push(p);
                    }
                }
            }
        }
    }

    // 3. Standard installation directories (recursive search)
    let mut search_dirs: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "windows")]
    {
        search_dirs.push(PathBuf::from(r"C:\Program Files\Java"));
        search_dirs.push(PathBuf::from(r"C:\Program Files\Eclipse Adoptium"));
        search_dirs.push(PathBuf::from(r"C:\Program Files\BellSoft"));
        search_dirs.push(PathBuf::from(r"C:\Program Files\Microsoft"));
        search_dirs.push(PathBuf::from(r"C:\Program Files\Zulu"));
        search_dirs.push(PathBuf::from(r"C:\Program Files (x86)\Java"));
        if let Ok(local_app_data) = env::var("LOCALAPPDATA") {
            search_dirs.push(PathBuf::from(local_app_data).join("Programs"));
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        search_dirs.push(PathBuf::from("/usr/lib/jvm"));
        search_dirs.push(PathBuf::from("/usr/local/opt"));
        search_dirs.push(PathBuf::from("/Library/Java/JavaVirtualMachines"));
    }

    for dir in search_dirs {
        if dir.is_dir() {
            collect_java_binaries(&dir, java_exe, 0, 5, &mut candidate_paths);
        }
    }

    // Deduplicate paths
    let mut seen: HashSet<String> = HashSet::new();
    let mut unique_paths: Vec<PathBuf> = Vec::new();
    for path in candidate_paths {
        let canonical = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        let key = if cfg!(target_os = "windows") {
            canonical.to_string_lossy().to_lowercase()
        } else {
            canonical.to_string_lossy().to_string()
        };
        if seen.insert(key) {
            unique_paths.push(path);
        }
    }

    // Probe each unique Java binary with `-version`
    let mut results: Vec<JavaInfo> = Vec::new();
    for path in unique_paths {
        if let Some(info) = probe_java_version(&path).await {
            results.push(info);
        }
    }

    // Sort descending by major version, then version string
    results.sort_by(|a, b| {
        b.major_version
            .cmp(&a.major_version)
            .then_with(|| b.version.cmp(&a.version))
    });

    Ok(results)
}

fn collect_java_binaries(
    dir: &Path,
    java_exe: &str,
    depth: usize,
    max_depth: usize,
    out: &mut Vec<PathBuf>,
) {
    if depth > max_depth {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_java_binaries(&path, java_exe, depth + 1, max_depth, out);
        } else if path.is_file() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                let is_match = if cfg!(target_os = "windows") {
                    name.eq_ignore_ascii_case(java_exe)
                } else {
                    name == java_exe
                };
                if is_match {
                    let parent_is_bin = path
                        .parent()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .map(|n| n.eq_ignore_ascii_case("bin"))
                        .unwrap_or(false);
                    if parent_is_bin {
                        out.push(path);
                    }
                }
            }
        }
    }
}

async fn probe_java_version(path: &Path) -> Option<JavaInfo> {
    let mut cmd = Command::new(path);
    cmd.arg("-version");
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd.output().await.ok()?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );

    let version = parse_java_version_string(&combined)?;
    let major_version = parse_major_version(&version)?;

    Some(JavaInfo {
        path: path.to_string_lossy().to_string(),
        version,
        major_version,
    })
}

fn parse_java_version_string(output: &str) -> Option<String> {
    let re = Regex::new(r#"(?i)version\s+"([^"]+)""#).ok()?;
    re.captures(output)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_string())
}

fn parse_major_version(version: &str) -> Option<u32> {
    let parts: Vec<&str> = version.split(['.', '_', '-']).collect();
    let first = parts.first()?.parse::<u32>().ok()?;
    if first == 1 {
        parts.get(1)?.parse::<u32>().ok()
    } else {
        Some(first)
    }
}
