use crate::config::launcher_profiles_dir;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use tauri::AppHandle;
use zip::ZipArchive;

fn validate_safe_filename(file_name: &str) -> Result<&str, String> {
    let path = Path::new(file_name);
    let mut components = path.components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(file_name),
        _ => Err(format!("Некорректное имя файла мода: {}", file_name)),
    }
}

fn is_mod_file_name(name: &str) -> bool {
    name.ends_with(".jar") || name.ends_with(".jar.disabled")
}

fn is_link_or_junction(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

pub fn profile_mods_dir(profiles_root: &Path, instance_id: &str) -> Result<PathBuf, String> {
    validate_safe_filename(instance_id)?;
    Ok(profiles_root.join(instance_id).join("mods"))
}

/// Returns the user's selected game directory directly (no forced `/minecraft` subfolder).
pub fn minecraft_game_dir(game_dir: &Path) -> PathBuf {
    game_dir.to_path_buf()
}

fn file_mtime_secs(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn compute_mods_signature(dir: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if is_mod_file_name(name) {
                    let meta = fs::metadata(&path).ok();
                    let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                    let mtime = meta
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    parts.push(format!("{}:{}:{}", name, len, mtime));
                }
            }
        }
    }
    parts.sort();
    parts.join("|")
}

fn sync_marker_path(profiles_root: &Path) -> PathBuf {
    profiles_root.join(".active_sync")
}

fn format_sync_marker(game_dir: &Path, instance_id: &str, sig: &str) -> String {
    format!("{}\n{}\n{}", instance_id, game_dir.to_string_lossy(), sig)
}

/// Fast check (<1ms) whether `<game_dir>/mods` is already synchronized with the active profile.
pub fn is_profile_mods_synced(game_dir: &Path, profiles_root: &Path, instance_id: &str) -> bool {
    let Ok(src_dir) = profile_mods_dir(profiles_root, instance_id) else {
        return false;
    };
    let dst_dir = minecraft_game_dir(game_dir).join("mods");
    if !dst_dir.is_dir() {
        return false;
    }
    let marker_path = sync_marker_path(profiles_root);
    let Ok(existing) = fs::read_to_string(&marker_path) else {
        return false;
    };
    let expected = format_sync_marker(game_dir, instance_id, &compute_mods_signature(&src_dir));
    existing == expected
}

/// Synchronizes `<profiles_root>/<instance_id>/mods` -> `<game_dir>/mods`.
/// Stores all launcher state inside `profiles_root` (app_data_dir) so `game_dir` stays clean.
pub fn sync_profile_mods_inner(
    game_dir: &Path,
    profiles_root: &Path,
    instance_id: &str,
) -> Result<(), String> {
    let src_dir = profile_mods_dir(profiles_root, instance_id)?;
    let dst_dir = minecraft_game_dir(game_dir).join("mods");

    fs::create_dir_all(&src_dir)
        .map_err(|e| format!("Ошибка создания папки модов профиля {:?}: {}", src_dir, e))?;
    fs::create_dir_all(&dst_dir)
        .map_err(|e| format!("Ошибка создания папки mods {:?}: {}", dst_dir, e))?;

    let mut expected: std::collections::HashMap<String, PathBuf> = std::collections::HashMap::new();
    if let Ok(entries) = fs::read_dir(&src_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if is_mod_file_name(name) {
                    expected.insert(name.to_string(), path);
                }
            }
        }
    }

    // Remove mods from <game_dir>/mods that aren't in the active profile
    if let Ok(entries) = fs::read_dir(&dst_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if is_mod_file_name(name) && !expected.contains_key(name) {
                    let _ = fs::remove_file(&path);
                }
            }
        }
    }

    // Copy missing or modified mods from profile into <game_dir>/mods
    for (name, src_path) in expected {
        let dst_path = dst_dir.join(&name);
        let needs_copy = if dst_path.is_file() {
            let src_len = fs::metadata(&src_path).map(|m| m.len()).unwrap_or(0);
            let dst_len = fs::metadata(&dst_path).map(|m| m.len()).unwrap_or(0);
            src_len != dst_len || file_mtime_secs(&src_path) > file_mtime_secs(&dst_path)
        } else {
            true
        };

        if needs_copy {
            fs::copy(&src_path, &dst_path)
                .map_err(|e| format!("Ошибка синхронизации мода {}: {}", name, e))?;
        }
    }

    let sig = compute_mods_signature(&src_dir);
    let _ = fs::write(
        sync_marker_path(profiles_root),
        format_sync_marker(game_dir, instance_id, &sig),
    );

    Ok(())
}

fn move_user_data_if_missing(src: &Path, dst: &Path) {
    if !src.exists() || is_link_or_junction(src) {
        return;
    }
    if src.is_dir() {
        if dst.is_dir() {
            if let Ok(entries) = fs::read_dir(src) {
                for entry in entries.flatten() {
                    let from = entry.path();
                    let to = dst.join(entry.file_name());
                    if !to.exists() {
                        move_user_data_if_missing(&from, &to);
                    }
                }
            }
        } else if !dst.exists() {
            if let Some(parent) = dst.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if fs::rename(src, dst).is_err() {
                let _ = fs::create_dir_all(dst);
                if let Ok(entries) = fs::read_dir(src) {
                    for entry in entries.flatten() {
                        let from = entry.path();
                        let to = dst.join(entry.file_name());
                        move_user_data_if_missing(&from, &to);
                    }
                }
            }
        }
    } else if src.is_file() && !dst.exists() {
        if let Some(parent) = dst.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::rename(src, dst).is_err() {
            let _ = fs::copy(src, dst);
        }
    }
}

/// Safely migrates legacy `<game_dir>/profiles/<id>/mods` and `<game_dir>/instances/<id>/mods`
/// into `<profiles_root>/<id>/mods` (inside launcher app_data_dir) without creating `minecraft/`.
pub fn migrate_legacy_instances_inner(game_dir: &Path, profiles_root: &Path) -> Result<(), String> {
    if !game_dir.is_dir() {
        return Ok(());
    }

    let _ = fs::create_dir_all(profiles_root);

    // 1. Migrate legacy <game_dir>/profiles/<id>/mods -> <profiles_root>/<id>/mods
    let legacy_profiles_dir = game_dir.join("profiles");
    if legacy_profiles_dir.is_dir()
        && !is_link_or_junction(&legacy_profiles_dir)
        && legacy_profiles_dir != profiles_root
    {
        if let Ok(entries) = fs::read_dir(&legacy_profiles_dir) {
            for entry in entries.flatten() {
                let inst_path = entry.path();
                if !inst_path.is_dir() || is_link_or_junction(&inst_path) {
                    continue;
                }
                let Some(inst_id) = inst_path.file_name().and_then(|n| n.to_str()).map(|s| s.to_string()) else {
                    continue;
                };
                if validate_safe_filename(&inst_id).is_err() {
                    continue;
                }
                let legacy_mods = inst_path.join("mods");
                if legacy_mods.is_dir() && !is_link_or_junction(&legacy_mods) {
                    let target_mods = profiles_root.join(&inst_id).join("mods");
                    let _ = fs::create_dir_all(&target_mods);
                    if let Ok(mod_entries) = fs::read_dir(&legacy_mods) {
                        for mod_entry in mod_entries.flatten() {
                            let from = mod_entry.path();
                            if !from.is_file() {
                                continue;
                            }
                            if let Some(name) = from.file_name().and_then(|n| n.to_str()) {
                                if is_mod_file_name(name) {
                                    let to = target_mods.join(name);
                                    move_user_data_if_missing(&from, &to);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Migrate legacy instances/<id>/mods -> <profiles_root>/<id>/mods and remove junctions
    let instances_dir = game_dir.join("instances");
    if !instances_dir.is_dir() {
        return Ok(());
    }

    let entries = match fs::read_dir(&instances_dir) {
        Ok(e) => e,
        Err(_) => return Ok(()),
    };

    for entry in entries.flatten() {
        let inst_path = entry.path();
        if !inst_path.is_dir() || is_link_or_junction(&inst_path) {
            continue;
        }
        let Some(inst_id) = inst_path.file_name().and_then(|n| n.to_str()).map(|s| s.to_string()) else {
            continue;
        };

        // Move mods into <profiles_root>/<inst_id>/mods
        let legacy_mods = inst_path.join("mods");
        if legacy_mods.is_dir() && !is_link_or_junction(&legacy_mods) {
            let target_mods = profiles_root.join(&inst_id).join("mods");
            let _ = fs::create_dir_all(&target_mods);
            if let Ok(mod_entries) = fs::read_dir(&legacy_mods) {
                for mod_entry in mod_entries.flatten() {
                    let from = mod_entry.path();
                    if !from.is_file() {
                        continue;
                    }
                    if let Some(name) = from.file_name().and_then(|n| n.to_str()) {
                        if is_mod_file_name(name) {
                            let to = target_mods.join(name);
                            if !to.exists() {
                                if fs::rename(&from, &to).is_err() {
                                    let _ = fs::copy(&from, &to);
                                    let _ = fs::remove_file(&from);
                                }
                            } else {
                                let _ = fs::remove_file(&from);
                            }
                        }
                    }
                }
            }
            let _ = fs::remove_dir(&legacy_mods);
        }

        // Remove junctions/symlinks safely WITHOUT touching target contents!
        if let Ok(children) = fs::read_dir(&inst_path) {
            for child in children.flatten() {
                let child_path = child.path();
                if is_link_or_junction(&child_path) {
                    let _ = fs::remove_dir(&child_path).or_else(|_| fs::remove_file(&child_path));
                }
            }
        }

        // Remove leftover non-link duplicated folders inside legacy instance dir
        if let Ok(children) = fs::read_dir(&inst_path) {
            for child in children.flatten() {
                let child_path = child.path();
                if is_link_or_junction(&child_path) {
                    let _ = fs::remove_dir(&child_path);
                    continue;
                }
                if child_path.is_dir() {
                    let _ = fs::remove_dir_all(&child_path);
                } else {
                    let _ = fs::remove_file(&child_path);
                }
            }
        }

        let _ = fs::remove_dir(&inst_path);
    }

    // Remove instances directory if now empty
    let is_empty = fs::read_dir(&instances_dir)
        .map(|mut i| i.next().is_none())
        .unwrap_or(false);
    if is_empty {
        let _ = fs::remove_dir(&instances_dir);
    }

    Ok(())
}

#[tauri::command]
pub fn sync_profile_mods(
    base_dir: String,
    instance_id: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    let profiles_root = launcher_profiles_dir(&app_handle)?;
    sync_profile_mods_inner(Path::new(&base_dir), &profiles_root, &instance_id)
}

#[tauri::command]
pub fn migrate_legacy_instances(base_dir: String, app_handle: AppHandle) -> Result<(), String> {
    let profiles_root = launcher_profiles_dir(&app_handle)?;
    migrate_legacy_instances_inner(Path::new(&base_dir), &profiles_root)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModInfo {
    pub file_name: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    pub loader: String,
    pub compatible_mc_version: String,
    pub is_compatible: bool,
}

#[derive(Debug, Default)]
struct ParsedModMeta {
    name: Option<String>,
    version: Option<String>,
    description: Option<String>,
    loader: String,
    mc_version: String,
}

#[tauri::command]
pub fn get_installed_mods(
    game_dir: String,
    current_mc_version: String,
    current_loader: String,
) -> Result<Vec<ModInfo>, String> {
    let mods_dir = Path::new(&game_dir).join("mods");
    if !mods_dir.exists() {
        return Ok(Vec::new());
    }

    let entries =
        fs::read_dir(&mods_dir).map_err(|e| format!("Ошибка чтения папки mods: {}", e))?;

    let mut mods = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let file_name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };

        let enabled = if file_name.ends_with(".jar") {
            true
        } else if file_name.ends_with(".jar.disabled") {
            false
        } else {
            continue;
        };

        let meta = read_mod_metadata(&path).unwrap_or_else(|| ParsedModMeta {
            loader: "unknown".to_string(),
            ..Default::default()
        });

        let fallback_name = file_name
            .trim_end_matches(".disabled")
            .trim_end_matches(".jar")
            .to_string();

        let is_compatible = check_compatibility(
            &meta.loader,
            &meta.mc_version,
            &current_loader,
            &current_mc_version,
        );

        mods.push(ModInfo {
            file_name,
            name: meta.name.unwrap_or(fallback_name),
            version: meta.version.unwrap_or_else(|| "unknown".to_string()),
            description: meta.description.unwrap_or_default(),
            enabled,
            loader: if meta.loader.is_empty() {
                "unknown".to_string()
            } else {
                meta.loader
            },
            compatible_mc_version: meta.mc_version,
            is_compatible,
        });
    }

    mods.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(mods)
}

#[tauri::command]
pub fn toggle_mod(game_dir: String, file_name: String) -> Result<bool, String> {
    validate_safe_filename(&file_name)?;
    let mods_dir = Path::new(&game_dir).join("mods");
    let current_path = mods_dir.join(&file_name);

    if !current_path.is_file() {
        return Err(format!("Файл мода не найден: {}", file_name));
    }

    let (new_name, new_enabled) = if let Some(stripped) = file_name.strip_suffix(".disabled") {
        if stripped.ends_with(".jar") {
            (stripped.to_string(), true)
        } else {
            return Err(format!("Неподдерживаемое расширение файла: {}", file_name));
        }
    } else if file_name.ends_with(".jar") {
        (format!("{}.disabled", file_name), false)
    } else {
        return Err(format!("Неподдерживаемое расширение файла: {}", file_name));
    };

    let target_path = mods_dir.join(&new_name);
    fs::rename(&current_path, &target_path)
        .map_err(|e| format!("Ошибка переименования мода: {}", e))?;

    Ok(new_enabled)
}

#[tauri::command]
pub fn delete_mod(game_dir: String, file_name: String) -> Result<(), String> {
    validate_safe_filename(&file_name)?;
    let target = Path::new(&game_dir).join("mods").join(&file_name);
    if !target.is_file() {
        return Err(format!("Файл мода не найден: {}", file_name));
    }
    fs::remove_file(&target).map_err(|e| format!("Ошибка удаления мода: {}", e))
}

#[tauri::command]
pub fn install_local_mod(game_dir: String, source_path: String) -> Result<String, String> {
    let src = Path::new(&source_path);
    if !src.is_file() {
        return Err(format!("Исходный файл не найден: {}", source_path));
    }

    let file_name = src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Некорректное имя файла")?
        .to_string();

    if !file_name.ends_with(".jar") && !file_name.ends_with(".jar.disabled") {
        return Err("Можно устанавливать только .jar файлы модов".to_string());
    }

    let mods_dir = Path::new(&game_dir).join("mods");
    fs::create_dir_all(&mods_dir)
        .map_err(|e| format!("Ошибка создания папки mods: {}", e))?;

    let dest = mods_dir.join(&file_name);
    fs::copy(src, &dest).map_err(|e| format!("Ошибка копирования мода: {}", e))?;

    Ok(file_name)
}

fn read_zip_entry_to_string(archive: &mut ZipArchive<File>, entry_name: &str) -> Option<String> {
    let mut file = archive.by_name(entry_name).ok()?;
    let mut content = String::new();
    file.read_to_string(&mut content).ok()?;
    Some(content)
}

fn read_mod_metadata(path: &Path) -> Option<ParsedModMeta> {
    let file = File::open(path).ok()?;
    let mut archive = ZipArchive::new(file).ok()?;

    if let Some(raw) = read_zip_entry_to_string(&mut archive, "fabric.mod.json") {
        if let Some(meta) = parse_fabric_mod_json(&raw) {
            return Some(meta);
        }
    }

    if let Some(raw) = read_zip_entry_to_string(&mut archive, "quilt.mod.json") {
        if let Some(meta) = parse_quilt_mod_json(&raw) {
            return Some(meta);
        }
    }

    if let Some(raw) = read_zip_entry_to_string(&mut archive, "META-INF/neoforge.mods.toml") {
        if let Some(meta) = parse_forge_mods_toml(&raw, "neoforge") {
            return Some(meta);
        }
    }

    if let Some(raw) = read_zip_entry_to_string(&mut archive, "META-INF/mods.toml") {
        if let Some(meta) = parse_forge_mods_toml(&raw, "forge") {
            return Some(meta);
        }
    }

    None
}

fn parse_fabric_mod_json(raw: &str) -> Option<ParsedModMeta> {
    let json: JsonValue = serde_json::from_str(raw).ok()?;
    let name = json
        .get("name")
        .and_then(|v| v.as_str())
        .or_else(|| json.get("id").and_then(|v| v.as_str()))
        .map(|s| s.to_string());
    let version = json
        .get("version")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let description = json
        .get("description")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let mc_version = match json.get("depends").and_then(|d| d.get("minecraft")) {
        Some(JsonValue::String(s)) => s.clone(),
        Some(JsonValue::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    };

    Some(ParsedModMeta {
        name,
        version,
        description,
        loader: "fabric".to_string(),
        mc_version,
    })
}

fn parse_quilt_mod_json(raw: &str) -> Option<ParsedModMeta> {
    let json: JsonValue = serde_json::from_str(raw).ok()?;
    let ql = json.get("quilt_loader")?;
    let metadata = ql.get("metadata");

    let name = metadata
        .and_then(|m| m.get("name"))
        .and_then(|v| v.as_str())
        .or_else(|| ql.get("id").and_then(|v| v.as_str()))
        .map(|s| s.to_string());
    let version = ql
        .get("version")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let description = metadata
        .and_then(|m| m.get("description"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let mut mc_version = String::new();
    if let Some(deps) = ql.get("depends").and_then(|d| d.as_array()) {
        for dep in deps {
            if dep.get("id").and_then(|v| v.as_str()) == Some("minecraft") {
                if let Some(ver) = dep.get("versions").and_then(|v| v.as_str()) {
                    mc_version = ver.to_string();
                    break;
                }
            }
        }
    }

    Some(ParsedModMeta {
        name,
        version,
        description,
        loader: "quilt".to_string(),
        mc_version,
    })
}

fn parse_forge_mods_toml(raw: &str, loader_name: &str) -> Option<ParsedModMeta> {
    let doc: toml::Value = toml::from_str(raw).ok()?;
    let first_mod = doc.get("mods")?.as_array()?.first()?;

    let mod_id = first_mod.get("modId").and_then(|v| v.as_str());
    let name = first_mod
        .get("displayName")
        .and_then(|v| v.as_str())
        .or(mod_id)
        .map(|s| s.to_string());
    let version = first_mod
        .get("version")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let description = first_mod
        .get("description")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string());

    let mut mc_version = String::new();
    if let Some(deps_table) = doc.get("dependencies").and_then(|v| v.as_table()) {
        let candidate_deps = mod_id
            .and_then(|id| deps_table.get(id))
            .and_then(|v| v.as_array())
            .or_else(|| deps_table.values().find_map(|v| v.as_array()));

        if let Some(deps) = candidate_deps {
            for dep in deps {
                let dep_id = dep
                    .get("modId")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                if dep_id.eq_ignore_ascii_case("minecraft") {
                    if let Some(range) = dep.get("versionRange").and_then(|v| v.as_str()) {
                        mc_version = range.to_string();
                        break;
                    }
                }
            }
        }
    }

    Some(ParsedModMeta {
        name,
        version,
        description,
        loader: loader_name.to_string(),
        mc_version,
    })
}

fn check_compatibility(
    mod_loader: &str,
    mod_mc_req: &str,
    current_loader: &str,
    current_mc: &str,
) -> bool {
    let cur_loader = current_loader.trim().to_lowercase();
    let m_loader = mod_loader.trim().to_lowercase();

    let loader_ok = if cur_loader.is_empty() || cur_loader == "all" {
        true
    } else if cur_loader == "vanilla" || cur_loader == "optifine" {
        false
    } else if m_loader == "unknown" || m_loader.is_empty() {
        false
    } else if cur_loader == "quilt" && m_loader == "fabric" {
        true
    } else {
        m_loader == cur_loader
    };

    if !loader_ok {
        return false;
    }

    if current_mc.trim().is_empty() || mod_mc_req.trim().is_empty() || mod_mc_req.trim() == "*" {
        return true;
    }

    check_mc_version_requirement(mod_mc_req, current_mc)
}

fn parse_ver_tuple(ver: &str) -> Vec<u32> {
    ver.trim()
        .split('.')
        .map(|part| {
            let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u32>().unwrap_or(0)
        })
        .collect()
}

fn cmp_ver(a: &str, b: &str) -> std::cmp::Ordering {
    let va = parse_ver_tuple(a);
    let vb = parse_ver_tuple(b);
    let max_len = va.len().max(vb.len());
    for i in 0..max_len {
        let ai = *va.get(i).unwrap_or(&0);
        let bi = *vb.get(i).unwrap_or(&0);
        match ai.cmp(&bi) {
            std::cmp::Ordering::Equal => continue,
            other => return other,
        }
    }
    std::cmp::Ordering::Equal
}

fn check_mc_version_requirement(req: &str, current: &str) -> bool {
    let req_trimmed = req.trim();

    // Maven version range: [1.20,1.21)
    if (req_trimmed.starts_with('[') || req_trimmed.starts_with('('))
        && (req_trimmed.ends_with(']') || req_trimmed.ends_with(')'))
    {
        let min_inc = req_trimmed.starts_with('[');
        let max_inc = req_trimmed.ends_with(']');
        let inner = &req_trimmed[1..req_trimmed.len() - 1];
        let mut parts = inner.splitn(2, ',');
        let min_str = parts.next().unwrap_or("").trim();
        let max_str = parts.next().unwrap_or("").trim();

        if !min_str.is_empty() {
            let ord = cmp_ver(current, min_str);
            if min_inc && ord == std::cmp::Ordering::Less {
                return false;
            }
            if !min_inc && ord != std::cmp::Ordering::Greater {
                return false;
            }
        }
        if !max_str.is_empty() {
            let ord = cmp_ver(current, max_str);
            if max_inc && ord == std::cmp::Ordering::Greater {
                return false;
            }
            if !max_inc && ord != std::cmp::Ordering::Less {
                return false;
            }
        }
        return true;
    }

    // Comma-separated alternatives (Fabric array joined with ", ")
    if req_trimmed.contains(',') {
        return req_trimmed
            .split(',')
            .any(|alt| check_single_constraint_group(alt.trim(), current));
    }

    check_single_constraint_group(req_trimmed, current)
}

fn check_single_constraint_group(group: &str, current: &str) -> bool {
    if group.is_empty() || group == "*" {
        return true;
    }
    for token in group.split_whitespace() {
        if let Some(v) = token.strip_prefix(">=") {
            if cmp_ver(current, v) == std::cmp::Ordering::Less {
                return false;
            }
        } else if let Some(v) = token.strip_prefix("<=") {
            if cmp_ver(current, v) == std::cmp::Ordering::Greater {
                return false;
            }
        } else if let Some(v) = token.strip_prefix('>') {
            if cmp_ver(current, v) != std::cmp::Ordering::Greater {
                return false;
            }
        } else if let Some(v) = token.strip_prefix('<') {
            if cmp_ver(current, v) != std::cmp::Ordering::Less {
                return false;
            }
        } else if let Some(v) = token.strip_prefix('=') {
            if cmp_ver(current, v) != std::cmp::Ordering::Equal {
                return false;
            }
        } else if let Some(v) = token.strip_prefix('~') {
            let base = parse_ver_tuple(v);
            let cur = parse_ver_tuple(current);
            if cmp_ver(current, v) == std::cmp::Ordering::Less {
                return false;
            }
            if base.first() != cur.first() || base.get(1) != cur.get(1) {
                return false;
            }
        } else if let Some(v) = token.strip_prefix('^') {
            let base = parse_ver_tuple(v);
            let cur = parse_ver_tuple(current);
            if cmp_ver(current, v) == std::cmp::Ordering::Less {
                return false;
            }
            if base.first() != cur.first() {
                return false;
            }
        } else if token.ends_with(".x") || token.ends_with(".*") {
            let prefix = token.trim_end_matches(".x").trim_end_matches(".*");
            if !current.starts_with(prefix) {
                return false;
            }
        } else if cmp_ver(current, token) != std::cmp::Ordering::Equal {
            return false;
        }
    }
    true
}
