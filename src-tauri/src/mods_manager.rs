use crate::config::{legacy_app_data_profiles_dir, profiles_dir_for_game};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use std::collections::HashMap;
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

fn copy_tree_if_missing(src: &Path, dst: &Path) {
    if !src.exists() || is_link_or_junction(src) {
        return;
    }
    if src.is_dir() {
        let _ = fs::create_dir_all(dst);
        if let Ok(entries) = fs::read_dir(src) {
            for entry in entries.flatten() {
                let from = entry.path();
                let to = dst.join(entry.file_name());
                copy_tree_if_missing(&from, &to);
            }
        }
    } else if src.is_file() && !dst.exists() {
        if let Some(parent) = dst.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::copy(src, dst);
    }
}

/// Safely migrates legacy profiles from `app_data_dir()/profiles` and `<game_dir>/instances/<id>/mods`
/// into `<game_dir>/profiles/<id>/mods` without overwriting existing files or touching `<game_dir>/mods`.
pub fn migrate_legacy_instances_inner(
    game_dir: &Path,
    legacy_app_data_profiles: Option<&Path>,
) -> Result<(), String> {
    let profiles_root = profiles_dir_for_game(game_dir)?;

    // 1. Copy legacy app_data_dir()/profiles/<id> -> <game_dir>/profiles/<id> (never overwrite existing files)
    if let Some(legacy_profiles_dir) = legacy_app_data_profiles {
        if legacy_profiles_dir.is_dir()
            && !is_link_or_junction(legacy_profiles_dir)
            && legacy_profiles_dir != profiles_root
        {
            if let Ok(entries) = fs::read_dir(legacy_profiles_dir) {
                for entry in entries.flatten() {
                    let inst_path = entry.path();
                    if !inst_path.is_dir() || is_link_or_junction(&inst_path) {
                        continue;
                    }
                    let Some(inst_id) = inst_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|s| s.to_string())
                    else {
                        continue;
                    };
                    if validate_safe_filename(&inst_id).is_err() {
                        continue;
                    }
                    let target_inst = profiles_root.join(&inst_id);
                    copy_tree_if_missing(&inst_path, &target_inst);
                }
            }
        }
    }

    if !game_dir.is_dir() {
        return Ok(());
    }

    // 2. Migrate legacy instances/<id>/mods -> <game_dir>/profiles/<id>/mods and remove junctions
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
pub fn migrate_legacy_instances(base_dir: String, app_handle: AppHandle) -> Result<(), String> {
    let legacy_dir = legacy_app_data_profiles_dir(&app_handle).ok();
    migrate_legacy_instances_inner(Path::new(&base_dir), legacy_dir.as_deref())
}

#[tauri::command]
pub fn ensure_profile_mods_dir(game_dir: String, instance_id: String) -> Result<String, String> {
    let profiles_root = profiles_dir_for_game(Path::new(&game_dir))?;
    let mods_dir = profile_mods_dir(&profiles_root, &instance_id)?;
    fs::create_dir_all(&mods_dir)
        .map_err(|e| format!("Не удалось создать папку модов профиля: {}", e))?;
    Ok(mods_dir.to_string_lossy().to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InstalledCatalogState {
    pub mods_files: Vec<String>,
    pub shaderpack_files: Vec<String>,
    pub resourcepack_files: Vec<String>,
    pub datapack_files: Vec<String>,
    pub tracked_projects: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct ModrinthTrackedEntry {
    project_type: String,
    project_id: String,
    files: Vec<String>,
}

const MODRINTH_INDEX_FILENAME: &str = ".lvlauncher_modrinth_index.json";

fn load_tracked_entries(game_path: &Path) -> HashMap<String, ModrinthTrackedEntry> {
    let path = game_path.join(MODRINTH_INDEX_FILENAME);
    if !path.is_file() {
        return HashMap::new();
    }
    fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<HashMap<String, ModrinthTrackedEntry>>(&raw).ok())
        .unwrap_or_default()
}

pub fn record_modrinth_installed(
    game_path: &Path,
    project_type: &str,
    project_id: &str,
    scope_key: &str,
    installed_rel_paths: &[String],
) {
    if installed_rel_paths.is_empty() {
        return;
    }
    let mut entries = load_tracked_entries(game_path);
    let key = if scope_key.is_empty() {
        format!("{}:{}", project_type, project_id)
    } else {
        format!("{}:{}:{}", project_type, scope_key, project_id)
    };
    entries.insert(
        key,
        ModrinthTrackedEntry {
            project_type: project_type.to_string(),
            project_id: project_id.to_string(),
            files: installed_rel_paths.to_vec(),
        },
    );
    if let Ok(bytes) = serde_json::to_vec_pretty(&entries) {
        let _ = fs::write(game_path.join(MODRINTH_INDEX_FILENAME), bytes);
    }
}

fn list_dir_entry_names(dir: &Path) -> Vec<String> {
    if !dir.is_dir() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if !name.starts_with('.') {
                    out.push(name.to_string());
                }
            }
        }
    }
    out.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    out
}

#[tauri::command]
pub fn get_minecraft_worlds(game_dir: String) -> Result<Vec<String>, String> {
    let saves_dir = Path::new(&game_dir).join("saves");
    if !saves_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut worlds_with_level = Vec::new();
    let mut other_dirs = Vec::new();
    let entries =
        fs::read_dir(&saves_dir).map_err(|e| format!("Ошибка чтения папки saves: {}", e))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if path.join("level.dat").is_file() {
            worlds_with_level.push(name.to_string());
        } else {
            other_dirs.push(name.to_string());
        }
    }
    worlds_with_level.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    other_dirs.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    worlds_with_level.extend(other_dirs);
    Ok(worlds_with_level)
}

#[tauri::command]
pub fn get_installed_catalog_state(
    game_dir: String,
    instance_id: String,
) -> Result<InstalledCatalogState, String> {
    let game_path = Path::new(&game_dir);
    let trimmed_instance = instance_id.trim();

    let mods_files =
        if !trimmed_instance.is_empty() && validate_safe_filename(trimmed_instance).is_ok() {
            let mods_dir = game_path
                .join("profiles")
                .join(trimmed_instance)
                .join("mods");
            list_dir_entry_names(&mods_dir)
                .into_iter()
                .filter(|n| is_mod_file_name(n))
                .collect()
        } else {
            Vec::new()
        };

    let shaderpack_files = list_dir_entry_names(&game_path.join("shaderpacks"));
    let resourcepack_files = list_dir_entry_names(&game_path.join("resourcepacks"));

    let mut datapack_files = list_dir_entry_names(&game_path.join("datapacks"));
    let saves_dir = game_path.join("saves");
    if saves_dir.is_dir() {
        if let Ok(worlds) = fs::read_dir(&saves_dir) {
            for world in worlds.flatten() {
                let dp_dir = world.path().join("datapacks");
                for f in list_dir_entry_names(&dp_dir) {
                    if !datapack_files.contains(&f) {
                        datapack_files.push(f);
                    }
                }
            }
        }
    }

    let entries = load_tracked_entries(game_path);
    let mut tracked_projects: HashMap<String, Vec<String>> = HashMap::new();
    let mut valid_entries: HashMap<String, ModrinthTrackedEntry> = HashMap::new();
    let mut dirty = false;

    for (key, entry) in entries {
        let existing_files: Vec<String> = entry
            .files
            .iter()
            .filter(|rel| {
                let p = game_path.join(rel);
                if p.exists() {
                    return true;
                }
                if entry.project_type == "mod" && rel.ends_with(".jar") {
                    let disabled = game_path.join(format!("{}.disabled", rel));
                    return disabled.exists();
                }
                false
            })
            .cloned()
            .collect();

        if existing_files.is_empty() {
            dirty = true;
            continue;
        }
        if existing_files.len() != entry.files.len() {
            dirty = true;
        }

        let include_in_active = if entry.project_type == "mod" {
            key.starts_with(&format!("mod:{}:", trimmed_instance))
        } else {
            true
        };

        if include_in_active {
            let out_key = format!("{}:{}", entry.project_type, entry.project_id);
            let list = tracked_projects.entry(out_key).or_default();
            for f in &existing_files {
                if !list.contains(f) {
                    list.push(f.clone());
                }
            }
        }

        valid_entries.insert(
            key,
            ModrinthTrackedEntry {
                project_type: entry.project_type,
                project_id: entry.project_id,
                files: existing_files,
            },
        );
    }

    if dirty {
        if let Ok(bytes) = serde_json::to_vec_pretty(&valid_entries) {
            let _ = fs::write(game_path.join(MODRINTH_INDEX_FILENAME), bytes);
        }
    }

    Ok(InstalledCatalogState {
        mods_files,
        shaderpack_files,
        resourcepack_files,
        datapack_files,
        tracked_projects,
    })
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
