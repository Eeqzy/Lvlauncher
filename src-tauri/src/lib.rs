// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod auth;
mod config;
mod downloader;
mod http;
mod java;
mod launcher;
mod modrinth;
mod mods_manager;

use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MinecraftVersion {
    pub id: String,
    pub type_: String,
    pub release_time: String,
    pub url: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LoaderInfo {
    pub id: String,
    pub loader: String,
    pub minecraft_version: String,
    pub url: String,
    pub timestamp: String,
}

#[tauri::command]
async fn get_minecraft_versions() -> Result<Vec<MinecraftVersion>, String> {
    let response = http::send_with_fallback(|c| async move {
        c.get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")
            .send()
            .await
    })
    .await
    .map_err(|e| format!("Ошибка при запросе к Mojang API: {}", e))?
    .json::<serde_json::Value>()
    .await
    .map_err(|e| format!("Ошибка при разборе ответа Mojang API: {}", e))?;

    let versions = response["versions"]
        .as_array()
        .ok_or("Неверный формат данных версий")?
        .iter()
        .filter_map(|version| {
            let obj = version.as_object()?;
            Some(MinecraftVersion {
                id: obj.get("id")?.as_str()?.to_string(),
                type_: obj.get("type")?.as_str()?.to_string(),
                release_time: obj.get("releaseTime")?.as_str()?.to_string(),
                url: obj.get("url")?.as_str()?.to_string(),
            })
        })
        .collect();

    Ok(versions)
}

#[tauri::command]
async fn get_loader_versions(
    loader: String,
    mc_version: String,
) -> Result<Vec<LoaderInfo>, String> {
    let loader_norm = loader.trim().to_lowercase();
    let mc = mc_version.trim();
    if !mc.is_empty()
        && !mc
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
    {
        return Err(format!("Некорректная версия Minecraft: {}", mc));
    }

    let versions = match loader_norm.as_str() {
        "fabric" => {
            let url = if mc.is_empty() {
                "https://meta.fabricmc.net/v2/versions/loader".to_string()
            } else {
                format!("https://meta.fabricmc.net/v2/versions/loader/{}", mc)
            };
            let response = http::send_with_fallback(|c| {
                let u = url.clone();
                async move { c.get(&u).send().await }
            })
            .await
            .map_err(|e| format!("Ошибка при запросе к Fabric API: {}", e))?
            .json::<serde_json::Value>()
            .await
            .map_err(|e| format!("Ошибка при разборе ответа Fabric API: {}", e))?;

            response
                .as_array()
                .ok_or("Неверный формат данных версий Fabric")?
                .iter()
                .take(30)
                .filter_map(|entry| {
                    let obj = entry.as_object()?;
                    let id = obj
                        .get("loader")
                        .and_then(|l| l.get("version"))
                        .and_then(|v| v.as_str())
                        .or_else(|| obj.get("version").and_then(|v| v.as_str()))?;
                    Some(LoaderInfo {
                        id: id.to_string(),
                        loader: "fabric".to_string(),
                        minecraft_version: mc.to_string(),
                        url: String::new(),
                        timestamp: String::new(),
                    })
                })
                .collect()
        }
        "quilt" => {
            let url = if mc.is_empty() {
                "https://meta.quiltmc.org/v2/versions/loader".to_string()
            } else {
                format!("https://meta.quiltmc.org/v2/versions/loader/{}", mc)
            };
            let response = http::send_with_fallback(|c| {
                let u = url.clone();
                async move { c.get(&u).send().await }
            })
            .await
            .map_err(|e| format!("Ошибка при запросе к Quilt API: {}", e))?
            .json::<serde_json::Value>()
            .await
            .map_err(|e| format!("Ошибка при разборе ответа Quilt API: {}", e))?;

            response
                .as_array()
                .ok_or("Неверный формат данных версий Quilt")?
                .iter()
                .take(30)
                .filter_map(|entry| {
                    let obj = entry.as_object()?;
                    let id = obj
                        .get("loader")
                        .and_then(|l| l.get("version"))
                        .and_then(|v| v.as_str())
                        .or_else(|| obj.get("version").and_then(|v| v.as_str()))?;
                    Some(LoaderInfo {
                        id: id.to_string(),
                        loader: "quilt".to_string(),
                        minecraft_version: mc.to_string(),
                        url: String::new(),
                        timestamp: String::new(),
                    })
                })
                .collect()
        }
        "forge" => {
            let response = http::send_with_fallback(|c| async move {
                c.get("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json")
                    .send()
                    .await
            })
            .await
            .map_err(|e| format!("Ошибка при запросе к Forge API: {}", e))?
            .json::<serde_json::Value>()
            .await
            .map_err(|e| format!("Ошибка при разборе ответа Forge API: {}", e))?;

            let promos = response
                .get("promos")
                .and_then(|v| v.as_object())
                .ok_or("Неверный формат данных Forge promotions")?;

            let mut out = Vec::new();
            for suffix in ["recommended", "latest"] {
                let key = format!("{}-{}", mc, suffix);
                if let Some(ver) = promos.get(&key).and_then(|v| v.as_str()) {
                    if !out.iter().any(|x: &LoaderInfo| x.id == ver) {
                        out.push(LoaderInfo {
                            id: ver.to_string(),
                            loader: "forge".to_string(),
                            minecraft_version: mc.to_string(),
                            url: String::new(),
                            timestamp: suffix.to_string(),
                        });
                    }
                }
            }
            out
        }
        "neoforge" => {
            let response = http::send_with_fallback(|c| async move {
                c.get("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge")
                    .send()
                    .await
            })
            .await
            .map_err(|e| format!("Ошибка при запросе к NeoForge API: {}", e))?
            .json::<serde_json::Value>()
            .await
            .map_err(|e| format!("Ошибка при разборе ответа NeoForge API: {}", e))?;

            let versions = response
                .get("versions")
                .and_then(|v| v.as_array())
                .ok_or("Неверный формат данных версий NeoForge")?;

            // NeoForge versions drop leading "1." (e.g. 1.21.4 -> 21.4.x, 1.21 -> 21.0.x)
            let mc_parts: Vec<&str> = mc.split('.').collect();
            let prefix = if mc_parts.len() >= 3 && mc_parts[0] == "1" {
                Some(format!("{}.{}.", mc_parts[1], mc_parts[2]))
            } else if mc_parts.len() == 2 && mc_parts[0] == "1" {
                Some(format!("{}.0.", mc_parts[1]))
            } else {
                None
            };

            let filtered: Vec<LoaderInfo> = versions
                .iter()
                .rev()
                .filter_map(|v| v.as_str())
                .filter(|ver| {
                    if let Some(p) = &prefix {
                        ver.starts_with(p)
                    } else {
                        true
                    }
                })
                .take(30)
                .map(|ver| LoaderInfo {
                    id: ver.to_string(),
                    loader: "neoforge".to_string(),
                    minecraft_version: mc.to_string(),
                    url: String::new(),
                    timestamp: String::new(),
                })
                .collect();

            filtered
        }
        "optifine" => {
            let html = http::send_with_fallback(|c| async move {
                c.get("https://optifine.net/downloads").send().await
            })
            .await
            .map_err(|e| format!("Ошибка при запросе к OptiFine: {}", e))?
            .text()
            .await
            .map_err(|e| format!("Ошибка при чтении страницы OptiFine: {}", e))?;

            let escaped_mc = regex::escape(mc);
            let pattern = format!(r"OptiFine_{}_HD_U_([A-Za-z0-9_]+)\.jar", escaped_mc);
            let re = Regex::new(&pattern).map_err(|e| format!("Ошибка regex OptiFine: {}", e))?;

            let mut out = Vec::new();
            let mut seen = std::collections::HashSet::new();
            for caps in re.captures_iter(&html) {
                if let Some(m) = caps.get(1) {
                    let ver = m.as_str().to_string();
                    if seen.insert(ver.clone()) {
                        out.push(LoaderInfo {
                            id: ver,
                            loader: "optifine".to_string(),
                            minecraft_version: mc.to_string(),
                            url: String::new(),
                            timestamp: String::new(),
                        });
                    }
                }
            }
            out
        }
        _ => vec![],
    };

    Ok(versions)
}

#[tauri::command]
fn open_game_folder(path: String) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Путь к папке игры не указан".to_string());
    }
    let target = std::path::PathBuf::from(trimmed);
    if !target.is_absolute() {
        return Err("Путь к папке игры должен быть абсолютным".to_string());
    }
    if target
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("Небезопасный путь к папке игры".to_string());
    }
    std::fs::create_dir_all(&target)
        .map_err(|e| format!("Не удалось создать папку игры: {}", e))?;

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&target)
            .spawn()
            .map_err(|e| format!("Не удалось открыть Проводник: {}", e))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&target)
            .spawn()
            .map_err(|e| format!("Не удалось открыть Finder: {}", e))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&target)
            .spawn()
            .map_err(|e| format!("Не удалось открыть файловый менеджер: {}", e))?;
    }

    Ok(())
}

#[tauri::command]
fn pick_folder(default_path: Option<String>) -> Result<Option<String>, String> {
    let mut dialog = rfd::FileDialog::new();
    if let Some(p) = default_path.filter(|s| !s.trim().is_empty()) {
        dialog = dialog.set_directory(p);
    }
    Ok(dialog.pick_folder().map(|p| p.to_string_lossy().to_string()))
}

#[tauri::command]
fn pick_java_file(default_path: Option<String>) -> Result<Option<String>, String> {
    let mut dialog = rfd::FileDialog::new().add_filter("Java executable", &["exe"]);
    if let Some(p) = default_path.filter(|s| !s.trim().is_empty()) {
        let path = std::path::Path::new(&p);
        let dir = if path.is_file() {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        if dir.exists() {
            dialog = dialog.set_directory(dir);
        }
    }
    Ok(dialog.pick_file().map(|p| p.to_string_lossy().to_string()))
}

#[tauri::command]
fn pick_mod_files() -> Result<Vec<String>, String> {
    let files = rfd::FileDialog::new()
        .add_filter("Minecraft Mods", &["jar"])
        .pick_files()
        .unwrap_or_default();
    Ok(files
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            // Run legacy instance migration asynchronously after the window is created
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Ok(cfg) = config::load_config_inner(&handle) {
                    let base_path = {
                        let base = cfg.game_dir.trim();
                        if !base.is_empty() {
                            Some(std::path::PathBuf::from(base))
                        } else {
                            config::default_game_dir_inner(&handle).ok()
                        }
                    };
                    if let Some(base_path) = base_path {
                        let legacy_profiles = config::legacy_app_data_profiles_dir(&handle).ok();
                        let _ = mods_manager::migrate_legacy_instances_inner(
                            &base_path,
                            legacy_profiles.as_deref(),
                        );
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_minecraft_versions,
            get_loader_versions,
            open_game_folder,
            pick_folder,
            pick_java_file,
            pick_mod_files,
            downloader::download_minecraft_version,
            downloader::install_loader,
            downloader::get_installed_versions,
            java::find_java_installations,
            launcher::launch_minecraft,
            launcher::get_running_minecraft,
            launcher::kill_running_minecraft,
            mods_manager::get_installed_mods,
            mods_manager::toggle_mod,
            mods_manager::delete_mod,
            mods_manager::install_local_mod,
            mods_manager::migrate_legacy_instances,
            mods_manager::ensure_profile_mods_dir,
            mods_manager::get_minecraft_worlds,
            mods_manager::get_installed_catalog_state,
            modrinth::search_modrinth_mods,
            modrinth::get_modrinth_project,
            modrinth::get_modrinth_versions,
            modrinth::install_modrinth_mod,
            modrinth::install_modrinth_modpack,
            config::load_config,
            config::save_config,
            config::get_profiles_dir,
            config::get_default_game_dir,
            auth::add_offline_account,
            auth::refresh_microsoft_account,
            auth::remove_account,
            auth::set_active_account,
            auth::start_microsoft_oauth,
            auth::open_microsoft_oauth_browser,
            auth::complete_microsoft_oauth,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
