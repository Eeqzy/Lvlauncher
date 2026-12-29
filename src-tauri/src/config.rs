use crate::auth::Account;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceProfile {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub mc_version: String,
    pub loader: String,
    pub loader_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LauncherConfig {
    pub ram_mb: u32,
    pub java_path: String,
    pub game_dir: String,
    pub selected_version: String,
    pub selected_loader: String,
    pub accounts: Vec<Account>,
    pub active_account_uuid: Option<String>,
    pub close_on_launch: bool,
    #[serde(default)]
    pub instances: Vec<InstanceProfile>,
    #[serde(default)]
    pub active_instance_id: Option<String>,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    #[serde(default = "default_snowfall")]
    pub snowfall: bool,
}

fn default_theme() -> String {
    "dark".to_string()
}

fn default_accent_color() -> String {
    "#D96B27".to_string()
}

fn default_snowfall() -> bool {
    true
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            ram_mb: 4096,
            java_path: String::new(),
            game_dir: String::new(),
            selected_version: String::new(),
            selected_loader: "vanilla".to_string(),
            accounts: Vec::new(),
            active_account_uuid: None,
            close_on_launch: false,
            instances: Vec::new(),
            active_instance_id: None,
            theme: default_theme(),
            accent_color: default_accent_color(),
            snowfall: default_snowfall(),
        }
    }
}

fn config_file_path(app_handle: &AppHandle) -> Result<PathBuf, String> {
    let dir = app_handle
        .path()
        .app_config_dir()
        .map_err(|e| format!("Не удалось получить app_config_dir: {}", e))?;
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Не удалось создать папку конфигурации: {}", e))?;
    Ok(dir.join("config.json"))
}

pub fn legacy_app_data_profiles_dir(app_handle: &AppHandle) -> Result<PathBuf, String> {
    let dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| format!("Не удалось получить app_data_dir: {}", e))?
        .join("profiles");
    Ok(dir)
}

pub fn profiles_dir_for_game(game_dir: &std::path::Path) -> Result<PathBuf, String> {
    let dir = game_dir.join("profiles");
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Не удалось создать папку профилей: {}", e))?;
    Ok(dir)
}

pub fn launcher_profiles_dir(
    app_handle: &AppHandle,
    game_dir: Option<&str>,
) -> Result<PathBuf, String> {
    let resolved_game_dir = if let Some(dir) = game_dir.map(str::trim).filter(|s| !s.is_empty()) {
        PathBuf::from(dir)
    } else {
        let cfg = load_config_inner(app_handle).unwrap_or_default();
        let cfg_dir = cfg.game_dir.trim();
        if !cfg_dir.is_empty() {
            PathBuf::from(cfg_dir)
        } else {
            default_game_dir_inner(app_handle)?
        }
    };
    profiles_dir_for_game(&resolved_game_dir)
}

pub fn default_game_dir_inner(app_handle: &AppHandle) -> Result<PathBuf, String> {
    let base = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| format!("Не удалось получить app_data_dir: {}", e))?;
    Ok(base.join(".lvlauncher").join("minecraft"))
}

#[tauri::command]
pub fn get_profiles_dir(
    app_handle: AppHandle,
    game_dir: Option<String>,
) -> Result<String, String> {
    launcher_profiles_dir(&app_handle, game_dir.as_deref())
        .map(|p| p.to_string_lossy().to_string())
}

#[tauri::command]
pub fn get_default_game_dir(app_handle: AppHandle) -> Result<String, String> {
    default_game_dir_inner(&app_handle).map(|p| p.to_string_lossy().to_string())
}

pub fn load_config_inner(app_handle: &AppHandle) -> Result<LauncherConfig, String> {
    let path = config_file_path(app_handle)?;
    if !path.is_file() {
        return Ok(LauncherConfig::default());
    }
    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("Ошибка чтения config.json: {}", e))?;
    serde_json::from_str(&raw).map_err(|e| format!("Ошибка разбора config.json: {}", e))
}

pub fn save_config_inner(config: &LauncherConfig, app_handle: &AppHandle) -> Result<(), String> {
    let path = config_file_path(app_handle)?;
    let bytes = serde_json::to_vec_pretty(config)
        .map_err(|e| format!("Ошибка сериализации config.json: {}", e))?;
    fs::write(&path, bytes).map_err(|e| format!("Ошибка записи config.json: {}", e))
}

#[tauri::command]
pub fn load_config(app_handle: AppHandle) -> Result<LauncherConfig, String> {
    load_config_inner(&app_handle)
}

#[tauri::command]
pub fn save_config(config: LauncherConfig, app_handle: AppHandle) -> Result<(), String> {
    save_config_inner(&config, &app_handle)
}
