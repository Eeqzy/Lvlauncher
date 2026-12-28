use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path};
use zip::ZipArchive;

fn validate_safe_filename(file_name: &str) -> Result<&str, String> {
    let path = Path::new(file_name);
    let mut components = path.components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(file_name),
        _ => Err(format!("Некорректное имя файла мода: {}", file_name)),
    }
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
