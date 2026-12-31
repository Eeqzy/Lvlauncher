use crate::config::{profiles_dir_for_game, InstanceProfile};
use crate::mods_manager::{profile_mods_dir, record_modrinth_installed};
use futures::stream::{self, StreamExt};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha1::{Digest, Sha1};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::future::Future;
use std::io::{self, Cursor};
use std::path::{Component, Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use tokio::sync::Semaphore;
use zip::ZipArchive;

fn validate_safe_filename(file_name: &str) -> Result<&str, String> {
    let path = Path::new(file_name);
    let mut components = path.components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(file_name),
        _ => Err(format!("Небезопасное имя файла в ответе Modrinth: {}", file_name)),
    }
}

fn validate_safe_id(id: &str) -> Result<&str, String> {
    let trimmed = id.trim();
    if trimmed.is_empty()
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(format!("Некорректный идентификатор Modrinth: {}", id));
    }
    Ok(trimmed)
}

fn validate_safe_rel_path(rel: &str) -> Result<String, String> {
    let normalized = rel.replace('\\', "/");
    let trimmed = normalized.trim_start_matches("./").trim_start_matches('/');
    if trimmed.is_empty() {
        return Err(format!("Пустой относительный путь: {}", rel));
    }
    let path = Path::new(trimmed);
    if path.is_absolute() {
        return Err(format!("Небезопасный абсолютный путь: {}", rel));
    }
    for comp in path.components() {
        match comp {
            Component::Normal(_) => {}
            _ => return Err(format!("Небезопасный относительный путь: {}", rel)),
        }
    }
    Ok(trimmed.to_string())
}

const MODRINTH_API_BASE: &str = "https://api.modrinth.com/v2";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthProject {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub downloads: u64,
    pub follows: u64,
    pub icon_url: Option<String>,
    pub categories: Vec<String>,
    pub versions: Vec<String>,
    pub date_modified: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthGalleryImage {
    pub url: String,
    #[serde(default)]
    pub raw_url: Option<String>,
    #[serde(default)]
    pub featured: bool,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub created: Option<String>,
    #[serde(default)]
    pub ordering: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthProjectDetail {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub body: String,
    pub downloads: u64,
    pub followers: u64,
    pub icon_url: Option<String>,
    pub categories: Vec<String>,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub project_type: String,
    #[serde(default)]
    pub gallery: Vec<ModrinthGalleryImage>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModrinthVersionFileInfo {
    pub filename: String,
    pub primary: bool,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthVersionInfo {
    pub id: String,
    pub name: String,
    pub version_number: String,
    pub changelog: Option<String>,
    pub date_published: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    #[serde(default)]
    pub files: Vec<ModrinthVersionFileInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModpackInstallResult {
    pub instance: InstanceProfile,
    pub installed_files: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct SearchResponse {
    hits: Vec<ModrinthProject>,
}

#[derive(Debug, Deserialize)]
struct ProjectVersion {
    files: Vec<VersionFile>,
    #[serde(default)]
    dependencies: Vec<VersionDependency>,
}

#[derive(Debug, Deserialize)]
struct VersionFile {
    url: String,
    filename: String,
    primary: bool,
}

#[derive(Debug, Deserialize)]
struct VersionDependency {
    project_id: Option<String>,
    dependency_type: String,
}

#[derive(Debug, Deserialize)]
struct MrpackIndex {
    #[serde(default)]
    name: String,
    #[serde(default)]
    dependencies: HashMap<String, String>,
    #[serde(default)]
    files: Vec<MrpackFile>,
}

#[derive(Debug, Deserialize)]
struct MrpackFile {
    path: String,
    #[serde(default)]
    hashes: HashMap<String, String>,
    #[serde(default)]
    env: Option<MrpackEnv>,
    #[serde(default)]
    downloads: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct MrpackEnv {
    client: Option<String>,
    #[allow(dead_code)]
    server: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct ModDownloadProgress {
    stage: String,
    file: String,
    current: usize,
    total: usize,
    percent: f32,
}

fn build_client() -> Result<Client, String> {
    crate::http::build_client(false)
}

fn emit_mod_progress(app_handle: &AppHandle, file: &str, current: usize, total: usize) {
    let percent = if total > 0 {
        (current as f32 / total as f32) * 100.0
    } else {
        0.0
    };
    let payload = ModDownloadProgress {
        stage: "modrinth".to_string(),
        file: file.to_string(),
        current,
        total,
        percent,
    };
    let _ = app_handle.emit("download-progress", payload);
}

fn normalize_project_type(project_type: Option<&str>) -> String {
    match project_type
        .unwrap_or("mod")
        .trim()
        .to_lowercase()
        .as_str()
    {
        "resourcepack" => "resourcepack".to_string(),
        "datapack" => "datapack".to_string(),
        "shader" => "shader".to_string(),
        "modpack" => "modpack".to_string(),
        _ => "mod".to_string(),
    }
}

fn is_supported_mod_loader(loader_norm: &str) -> bool {
    matches!(loader_norm, "fabric" | "forge" | "neoforge" | "quilt")
}

fn resolve_target_dir(
    game_path: &Path,
    project_type: &str,
    instance_id: Option<&str>,
    world_name: Option<&str>,
) -> Result<(PathBuf, String, String), String> {
    match project_type {
        "shader" => Ok((
            game_path.join("shaderpacks"),
            "shaderpacks".to_string(),
            String::new(),
        )),
        "resourcepack" => Ok((
            game_path.join("resourcepacks"),
            "resourcepacks".to_string(),
            String::new(),
        )),
        "datapack" => {
            if let Some(world) = world_name.map(str::trim).filter(|w| !w.is_empty()) {
                let safe_world = validate_safe_filename(world)?;
                Ok((
                    game_path.join("saves").join(safe_world).join("datapacks"),
                    format!("saves/{}/datapacks", safe_world),
                    safe_world.to_string(),
                ))
            } else {
                Ok((
                    game_path.join("datapacks"),
                    "datapacks".to_string(),
                    String::new(),
                ))
            }
        }
        "mod" => {
            if let Some(inst_id) = instance_id.map(str::trim).filter(|id| !id.is_empty()) {
                let safe_inst = validate_safe_id(inst_id)?;
                let profiles_root = profiles_dir_for_game(game_path)?;
                let mods_dir = profile_mods_dir(&profiles_root, safe_inst)?;
                Ok((
                    mods_dir,
                    format!("profiles/{}/mods", safe_inst),
                    safe_inst.to_string(),
                ))
            } else {
                Ok((game_path.join("mods"), "mods".to_string(), String::new()))
            }
        }
        "modpack" => Err("Для установки сборок (.mrpack) используйте install_modrinth_modpack".to_string()),
        _ => Ok((game_path.join("mods"), "mods".to_string(), String::new())),
    }
}

fn generate_profile_id(name: &str, profiles_root: &Path) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    let slug = slug.trim_matches('-');
    let base = if slug.is_empty() { "modpack" } else { slug };
    let base: String = base.chars().take(36).collect();
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let candidate = format!("{}-{}", base, to_base36(ts));
    if !profiles_root.join(&candidate).exists() {
        return candidate;
    }
    for n in 1..1000 {
        let alt = format!("{}-{}-{}", base, to_base36(ts), n);
        if !profiles_root.join(&alt).exists() {
            return alt;
        }
    }
    format!("modpack-{}", ts)
}

fn to_base36(mut value: u64) -> String {
    if value == 0 {
        return "0".to_string();
    }
    const CHARS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    while value > 0 {
        out.push(CHARS[(value % 36) as usize] as char);
        value /= 36;
    }
    out.into_iter().rev().collect()
}

fn extract_loader_from_mrpack_deps(deps: &HashMap<String, String>) -> (String, String) {
    if let Some(v) = deps.get("fabric-loader") {
        return ("fabric".to_string(), v.clone());
    }
    if let Some(v) = deps.get("quilt-loader") {
        return ("quilt".to_string(), v.clone());
    }
    if let Some(v) = deps.get("neoforge") {
        return ("neoforge".to_string(), v.clone());
    }
    if let Some(v) = deps.get("forge") {
        return ("forge".to_string(), v.clone());
    }
    ("vanilla".to_string(), String::new())
}

fn sha1_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha1::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

#[tauri::command]
pub async fn search_modrinth_mods(
    query: String,
    mc_version: String,
    loader: String,
    sort: String,
    limit: u32,
    offset: u32,
    project_type: Option<String>,
) -> Result<Vec<ModrinthProject>, String> {
    let ptype = normalize_project_type(project_type.as_deref());

    // Do not hard-filter the catalog by the active instance MC version —
    // users should see all projects; version choice happens at install time.
    let _ = mc_version;
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{}", ptype)]];
    let loader_norm = loader.trim().to_lowercase();
    if ptype == "mod" && is_supported_mod_loader(&loader_norm) {
        facets.push(vec![format!("categories:{}", loader_norm)]);
    }

    let facets_json = serde_json::to_string(&facets)
        .map_err(|e| format!("Ошибка сериализации facets: {}", e))?;

    let index = match sort.to_lowercase().as_str() {
        "downloads" | "updated" | "newest" | "relevance" => sort.to_lowercase(),
        _ => "relevance".to_string(),
    };

    let search_url = format!("{}/search", MODRINTH_API_BASE);
    let limit_str = limit.clamp(1, 100).to_string();
    let offset_str = offset.to_string();
    let response: SearchResponse = crate::http::send_with_fallback(|c| {
        let u = search_url.clone();
        let q = query.clone();
        let l = limit_str.clone();
        let o = offset_str.clone();
        let idx = index.clone();
        let f = facets_json.clone();
        async move {
            c.get(&u)
                .query(&[
                    ("query", q),
                    ("limit", l),
                    ("offset", o),
                    ("index", idx),
                    ("facets", f),
                ])
                .send()
                .await
        }
    })
    .await
    .map_err(|e| format!("Ошибка запроса к Modrinth API: {}", e))?
    .error_for_status()
    .map_err(|e| format!("Modrinth API вернул ошибку: {}", e))?
    .json()
    .await
    .map_err(|e| format!("Ошибка разбора ответа Modrinth API: {}", e))?;

    Ok(response.hits)
}

#[tauri::command]
pub async fn get_modrinth_project(project_id: String) -> Result<ModrinthProjectDetail, String> {
    let safe_id = validate_safe_id(&project_id)?;
    let url = format!("{}/project/{}", MODRINTH_API_BASE, safe_id);
    crate::http::send_with_fallback(|c| {
        let u = url.clone();
        async move { c.get(&u).send().await }
    })
    .await
    .map_err(|e| format!("Ошибка запроса проекта {}: {}", project_id, e))?
    .error_for_status()
    .map_err(|e| format!("Modrinth вернул ошибку для проекта {}: {}", project_id, e))?
    .json::<ModrinthProjectDetail>()
    .await
    .map_err(|e| format!("Ошибка разбора проекта {}: {}", project_id, e))
}

#[tauri::command]
pub async fn get_modrinth_versions(
    project_id: String,
    mc_version: String,
    loader: String,
    project_type: Option<String>,
) -> Result<Vec<ModrinthVersionInfo>, String> {
    let ptype = normalize_project_type(project_type.as_deref());
    let mut params: Vec<(&str, String)> = Vec::new();
    let loader_norm = loader.trim().to_lowercase();
    if ptype == "mod" && is_supported_mod_loader(&loader_norm) {
        params.push(("loaders", json!([loader_norm]).to_string()));
    }
    if !mc_version.trim().is_empty() {
        params.push(("game_versions", json!([mc_version.trim()]).to_string()));
    }

    let safe_id = validate_safe_id(&project_id)?;
    let url = format!("{}/project/{}/version", MODRINTH_API_BASE, safe_id);
    let versions: Vec<ModrinthVersionInfo> = crate::http::send_with_fallback(|c| {
        let u = url.clone();
        let p = params.clone();
        async move { c.get(&u).query(&p).send().await }
    })
    .await
    .map_err(|e| format!("Ошибка запроса версий {}: {}", project_id, e))?
    .error_for_status()
    .map_err(|e| format!("Modrinth вернул ошибку версий {}: {}", project_id, e))?
    .json()
    .await
    .map_err(|e| format!("Ошибка разбора версий {}: {}", project_id, e))?;

    Ok(versions.into_iter().take(60).collect())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn install_modrinth_mod(
    project_id: String,
    mc_version: String,
    loader: String,
    game_dir: String,
    project_type: Option<String>,
    version_id: Option<String>,
    instance_id: Option<String>,
    world_name: Option<String>,
    app_handle: AppHandle,
) -> Result<Vec<String>, String> {
    let client = build_client()?;
    let ptype = normalize_project_type(project_type.as_deref());
    let game_path = Path::new(&game_dir);

    let (target_dir, rel_prefix, scope_key) =
        resolve_target_dir(game_path, &ptype, instance_id.as_deref(), world_name.as_deref())?;

    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Ошибка создания папки {}: {}", target_dir.display(), e))?;

    let mut visited = HashSet::new();
    let mut installed = Vec::new();
    let mut installed_by_project: Vec<(String, String)> = Vec::new();

    install_project_recursive(
        &client,
        &project_id,
        &mc_version,
        &loader,
        &ptype,
        version_id.as_deref(),
        &target_dir,
        &rel_prefix,
        &app_handle,
        &mut visited,
        &mut installed,
        &mut installed_by_project,
    )
    .await?;

    // Track the root project with all installed files, and each dependency individually
    let root_rel_paths: Vec<String> = installed_by_project
        .iter()
        .filter(|(pid, _)| pid == &project_id)
        .map(|(_, rel)| rel.clone())
        .collect();
    if !root_rel_paths.is_empty() {
        record_modrinth_installed(game_path, &ptype, &project_id, &scope_key, &root_rel_paths);
    }
    for (pid, rel) in &installed_by_project {
        if pid != &project_id {
            record_modrinth_installed(game_path, &ptype, pid, &scope_key, std::slice::from_ref(rel));
        }
    }

    emit_mod_progress(&app_handle, "Готово", installed.len(), installed.len());
    Ok(installed)
}

#[allow(clippy::too_many_arguments)]
fn install_project_recursive<'a>(
    client: &'a Client,
    project_id: &'a str,
    mc_version: &'a str,
    loader: &'a str,
    project_type: &'a str,
    version_id: Option<&'a str>,
    target_dir: &'a Path,
    rel_prefix: &'a str,
    app_handle: &'a AppHandle,
    visited: &'a mut HashSet<String>,
    installed: &'a mut Vec<String>,
    installed_by_project: &'a mut Vec<(String, String)>,
) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>> {
    Box::pin(async move {
        if !visited.insert(project_id.to_string()) {
            return Ok(());
        }

        let chosen = if let Some(vid) = version_id.filter(|v| !v.trim().is_empty()) {
            let safe_vid = validate_safe_id(vid)?;
            let url = format!("{}/version/{}", MODRINTH_API_BASE, safe_vid);
            crate::http::send_with_fallback(|c| {
                let u = url.clone();
                async move { c.get(&u).send().await }
            })
            .await
            .map_err(|e| format!("Ошибка запроса версии {}: {}", vid, e))?
            .error_for_status()
            .map_err(|e| format!("Modrinth вернул ошибку для версии {}: {}", vid, e))?
            .json::<ProjectVersion>()
            .await
            .map_err(|e| format!("Ошибка разбора версии {}: {}", vid, e))?
        } else {
            let mut params: Vec<(&str, String)> = Vec::new();
            let loader_norm = loader.trim().to_lowercase();
            if project_type == "mod" && is_supported_mod_loader(&loader_norm) {
                params.push(("loaders", json!([loader_norm]).to_string()));
            }
            if !mc_version.trim().is_empty() {
                params.push(("game_versions", json!([mc_version.trim()]).to_string()));
            }

            let safe_pid = validate_safe_id(project_id)?;
            let url = format!("{}/project/{}/version", MODRINTH_API_BASE, safe_pid);
            let versions: Vec<ProjectVersion> = crate::http::send_with_fallback(|c| {
                let u = url.clone();
                let p = params.clone();
                async move { c.get(&u).query(&p).send().await }
            })
            .await
            .map_err(|e| format!("Ошибка запроса версий проекта {}: {}", project_id, e))?
            .error_for_status()
            .map_err(|e| format!("Modrinth вернул ошибку для {}: {}", project_id, e))?
            .json()
            .await
            .map_err(|e| format!("Ошибка разбора версий проекта {}: {}", project_id, e))?;

            versions.into_iter().next().ok_or_else(|| {
                format!(
                    "Подходящая версия {} не найдена для {} ({})",
                    project_id, mc_version, loader
                )
            })?
        };

        let file = chosen
            .files
            .iter()
            .find(|f| f.primary)
            .or_else(|| chosen.files.first())
            .ok_or_else(|| format!("У проекта {} отсутствует файл", project_id))?;

        let safe_name = validate_safe_filename(&file.filename)?;
        let dest = target_dir.join(safe_name);
        let step_num = installed.len() + 1;
        emit_mod_progress(
            app_handle,
            &file.filename,
            step_num.saturating_sub(1),
            step_num,
        );

        if !dest.is_file() || dest.metadata().map(|m| m.len() == 0).unwrap_or(true) {
            let file_url = file.url.clone();
            let bytes = crate::http::send_with_fallback(|c| {
                let u = file_url.clone();
                async move { c.get(&u).send().await }
            })
            .await
            .map_err(|e| format!("Ошибка загрузки файла {}: {}", file.filename, e))?
            .error_for_status()
            .map_err(|e| format!("HTTP ошибка при загрузке {}: {}", file.filename, e))?
            .bytes()
            .await
            .map_err(|e| format!("Ошибка чтения байтов {}: {}", file.filename, e))?;

            fs::write(&dest, &bytes)
                .map_err(|e| format!("Ошибка записи {}: {}", file.filename, e))?;
        }

        installed.push(file.filename.clone());
        let rel_path = format!("{}/{}", rel_prefix.trim_end_matches('/'), safe_name);
        installed_by_project.push((project_id.to_string(), rel_path));
        emit_mod_progress(app_handle, &file.filename, installed.len(), installed.len());

        // Only resolve required mod dependencies for mods (not shaders/resourcepacks/datapacks)
        if project_type == "mod" {
            for dep in &chosen.dependencies {
                if dep.dependency_type == "required" {
                    if let Some(dep_id) = &dep.project_id {
                        // Dependencies follow the chosen MC/loader, not a pinned version id.
                        install_project_recursive(
                            client,
                            dep_id,
                            mc_version,
                            loader,
                            project_type,
                            None,
                            target_dir,
                            rel_prefix,
                            app_handle,
                            visited,
                            installed,
                            installed_by_project,
                        )
                        .await?;
                    }
                }
            }
        }

        Ok(())
    })
}

#[tauri::command]
pub async fn install_modrinth_modpack(
    project_id: String,
    version_id: Option<String>,
    mc_version: String,
    game_dir: String,
    app_handle: AppHandle,
) -> Result<ModpackInstallResult, String> {
    let safe_pid = validate_safe_id(&project_id)?;
    let game_path = Path::new(&game_dir);
    fs::create_dir_all(game_path)
        .map_err(|e| format!("Ошибка создания папки игры: {}", e))?;

    emit_mod_progress(&app_handle, "Получение метаданных сборки…", 0, 1);

    let chosen: ProjectVersion = if let Some(vid) = version_id.as_deref().filter(|v| !v.trim().is_empty()) {
        let safe_vid = validate_safe_id(vid)?;
        let url = format!("{}/version/{}", MODRINTH_API_BASE, safe_vid);
        crate::http::send_with_fallback(|c| {
            let u = url.clone();
            async move { c.get(&u).send().await }
        })
        .await
        .map_err(|e| format!("Ошибка запроса версии сборки {}: {}", vid, e))?
        .error_for_status()
        .map_err(|e| format!("Modrinth вернул ошибку для версии {}: {}", vid, e))?
        .json()
        .await
        .map_err(|e| format!("Ошибка разбора версии сборки {}: {}", vid, e))?
    } else {
        let mut params: Vec<(&str, String)> = Vec::new();
        if !mc_version.trim().is_empty() {
            params.push(("game_versions", json!([mc_version.trim()]).to_string()));
        }
        let url = format!("{}/project/{}/version", MODRINTH_API_BASE, safe_pid);
        let versions: Vec<ProjectVersion> = crate::http::send_with_fallback(|c| {
            let u = url.clone();
            let p = params.clone();
            async move { c.get(&u).query(&p).send().await }
        })
        .await
        .map_err(|e| format!("Ошибка запроса версий сборки {}: {}", project_id, e))?
        .error_for_status()
        .map_err(|e| format!("Modrinth вернул ошибку для сборки {}: {}", project_id, e))?
        .json()
        .await
        .map_err(|e| format!("Ошибка разбора версий сборки {}: {}", project_id, e))?;

        let first = versions.into_iter().next();
        match first {
            Some(v) => v,
            None => {
                // Fallback without game_version filter
                let url_all = format!("{}/project/{}/version", MODRINTH_API_BASE, safe_pid);
                let all: Vec<ProjectVersion> = crate::http::send_with_fallback(|c| {
                    let u = url_all.clone();
                    async move { c.get(&u).send().await }
                })
                .await
                .map_err(|e| format!("Ошибка запроса версий сборки {}: {}", project_id, e))?
                .error_for_status()
                .map_err(|e| format!("Modrinth вернул ошибку для сборки {}: {}", project_id, e))?
                .json()
                .await
                .map_err(|e| format!("Ошибка разбора версий сборки {}: {}", project_id, e))?;

                all.into_iter()
                    .next()
                    .ok_or_else(|| format!("Версии сборки {} не найдены", project_id))?
            }
        }
    };

    let mrpack_file = chosen
        .files
        .iter()
        .find(|f| f.filename.to_lowercase().ends_with(".mrpack"))
        .or_else(|| chosen.files.iter().find(|f| f.primary))
        .or_else(|| chosen.files.first())
        .ok_or_else(|| format!("У сборки {} отсутствует файл .mrpack", project_id))?;

    emit_mod_progress(&app_handle, &mrpack_file.filename, 0, 1);
    let mrpack_url = mrpack_file.url.clone();
    let mrpack_bytes = crate::http::send_with_fallback(|c| {
        let u = mrpack_url.clone();
        async move { c.get(&u).send().await }
    })
    .await
    .map_err(|e| format!("Ошибка загрузки сборки {}: {}", mrpack_file.filename, e))?
    .error_for_status()
    .map_err(|e| format!("HTTP ошибка при загрузке сборки {}: {}", mrpack_file.filename, e))?
    .bytes()
    .await
    .map_err(|e| format!("Ошибка чтения сборки {}: {}", mrpack_file.filename, e))?
    .to_vec();

    // Parse modrinth.index.json from the archive
    let index: MrpackIndex = {
        let cursor = Cursor::new(&mrpack_bytes);
        let mut archive = ZipArchive::new(cursor)
            .map_err(|e| format!("Ошибка чтения архива .mrpack: {}", e))?;
        let mut index_file = archive
            .by_name("modrinth.index.json")
            .map_err(|_| "В архиве .mrpack отсутствует modrinth.index.json".to_string())?;
        let mut raw = String::new();
        io::Read::read_to_string(&mut index_file, &mut raw)
            .map_err(|e| format!("Ошибка чтения modrinth.index.json: {}", e))?;
        serde_json::from_str(&raw)
            .map_err(|e| format!("Ошибка разбора modrinth.index.json: {}", e))?
    };

    let pack_name = if !index.name.trim().is_empty() {
        index.name.trim().to_string()
    } else {
        project_id.clone()
    };
    let pack_mc_version = index
        .dependencies
        .get("minecraft")
        .cloned()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| mc_version.trim().to_string());
    let (pack_loader, pack_loader_version) = extract_loader_from_mrpack_deps(&index.dependencies);

    let profiles_root = profiles_dir_for_game(game_path)?;
    let new_id = generate_profile_id(&pack_name, &profiles_root);
    let profile_dir = profiles_root.join(&new_id);
    let profile_mods = profile_mods_dir(&profiles_root, &new_id)?;
    fs::create_dir_all(&profile_mods)
        .map_err(|e| format!("Ошибка создания папки модов сборки: {}", e))?;

    // Collect client files to download
    let client_files: Vec<(PathBuf, String, Vec<String>, Option<String>)> = index
        .files
        .into_iter()
        .filter(|f| {
            f.env
                .as_ref()
                .and_then(|e| e.client.as_deref())
                .map(|c| !c.eq_ignore_ascii_case("unsupported"))
                .unwrap_or(true)
        })
        .filter(|f| !f.downloads.is_empty())
        .filter_map(|f| {
            let rel = validate_safe_rel_path(&f.path).ok()?;
            let dest = if let Some(rest) = rel.strip_prefix("mods/") {
                profile_mods.join(rest)
            } else if let Some(rest) = rel.strip_prefix("resourcepacks/") {
                game_path.join("resourcepacks").join(rest)
            } else if let Some(rest) = rel.strip_prefix("shaderpacks/") {
                game_path.join("shaderpacks").join(rest)
            } else {
                game_path.join(&rel)
            };
            let sha1 = f.hashes.get("sha1").cloned();
            Some((dest, rel, f.downloads, sha1))
        })
        .collect();

    let total_files = client_files.len();
    let done_counter = Arc::new(AtomicUsize::new(0));
    let semaphore = Arc::new(Semaphore::new(10));
    let app_arc = app_handle.clone();

    let download_results: Vec<Result<String, String>> = stream::iter(client_files)
        .map(|(dest, rel, urls, expected_sha1)| {
            let sem = semaphore.clone();
            let counter = done_counter.clone();
            let app = app_arc.clone();
            async move {
                let _permit = sem
                    .acquire()
                    .await
                    .map_err(|e| format!("Ошибка семафора загрузки: {}", e))?;

                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("Ошибка создания папки {}: {}", parent.display(), e))?;
                }

                let already_ok = if dest.is_file() {
                    if let Some(ref want) = expected_sha1 {
                        fs::read(&dest)
                            .map(|b| sha1_hex(&b).eq_ignore_ascii_case(want))
                            .unwrap_or(false)
                    } else {
                        dest.metadata().map(|m| m.len() > 0).unwrap_or(false)
                    }
                } else {
                    false
                };

                if !already_ok {
                    let mut last_err = String::new();
                    let mut saved = false;
                    for url in urls {
                        let u = url.clone();
                        match crate::http::send_with_fallback(|c| {
                            let u2 = u.clone();
                            async move { c.get(&u2).send().await }
                        })
                        .await
                        {
                            Ok(resp) => match resp.error_for_status() {
                                Ok(ok_resp) => match ok_resp.bytes().await {
                                    Ok(bytes) => {
                                        if let Some(ref want) = expected_sha1 {
                                            if !sha1_hex(&bytes).eq_ignore_ascii_case(want) {
                                                last_err = format!("Несовпадение SHA1 для {}", rel);
                                                continue;
                                            }
                                        }
                                        fs::write(&dest, &bytes).map_err(|e| {
                                            format!("Ошибка записи {}: {}", rel, e)
                                        })?;
                                        saved = true;
                                        break;
                                    }
                                    Err(e) => last_err = e.to_string(),
                                },
                                Err(e) => last_err = e.to_string(),
                            },
                            Err(e) => last_err = e,
                        }
                    }
                    if !saved {
                        return Err(format!("Не удалось скачать {}: {}", rel, last_err));
                    }
                }

                let current = counter.fetch_add(1, Ordering::Relaxed) + 1;
                emit_mod_progress(&app, &rel, current, total_files);
                Ok(rel)
            }
        })
        .buffer_unordered(10)
        .collect()
        .await;

    let mut installed_files = Vec::new();
    for res in download_results {
        installed_files.push(res?);
    }

    // Extract overrides/ and client-overrides/ into <game_dir> without overwriting options.txt / servers.dat
    {
        let cursor = Cursor::new(&mrpack_bytes);
        let mut archive = ZipArchive::new(cursor)
            .map_err(|e| format!("Ошибка повторного чтения .mrpack: {}", e))?;

        let mut total_extracted: u64 = 0;
        const MAX_OVERRIDE_FILE_BYTES: u64 = 256 * 1024 * 1024;
        const MAX_OVERRIDE_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;

        for i in 0..archive.len() {
            let entry = archive
                .by_index(i)
                .map_err(|e| format!("Ошибка чтения записи архива: {}", e))?;
            if entry.is_dir() {
                continue;
            }
            let entry_name = entry.name().replace('\\', "/");
            let stripped = entry_name
                .strip_prefix("client-overrides/")
                .or_else(|| entry_name.strip_prefix("overrides/"));
            let Some(raw_rel) = stripped else {
                continue;
            };
            let Ok(rel) = validate_safe_rel_path(raw_rel) else {
                continue;
            };

            let rel_lower = rel.to_lowercase();
            let dest = if let Some(rest) = rel.strip_prefix("mods/") {
                profile_mods.join(rest)
            } else {
                game_path.join(&rel)
            };

            // Preserve user's existing options.txt and servers.dat
            if (rel_lower == "options.txt" || rel_lower == "servers.dat") && dest.exists() {
                continue;
            }

            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Ошибка создания папки {}: {}", parent.display(), e))?;
            }
            let mut out = fs::File::create(&dest)
                .map_err(|e| format!("Ошибка создания файла {}: {}", rel, e))?;
            let remaining = MAX_OVERRIDE_TOTAL_BYTES.saturating_sub(total_extracted);
            let limit = MAX_OVERRIDE_FILE_BYTES.min(remaining);
            let mut limited = io::Read::take(entry, limit.saturating_add(1));
            let written = io::copy(&mut limited, &mut out)
                .map_err(|e| format!("Ошибка распаковки {}: {}", rel, e))?;
            if written > limit {
                let _ = fs::remove_file(&dest);
                return Err(format!("Превышен допустимый размер файла при распаковке: {}", rel));
            }
            total_extracted = total_extracted.saturating_add(written);
        }
    }

    let instance = InstanceProfile {
        id: new_id.clone(),
        name: pack_name,
        icon: "layers".to_string(),
        mc_version: pack_mc_version,
        loader: pack_loader,
        loader_version: pack_loader_version,
    };

    // Track modpack installation by its profile folder path so it stays "Установлено" while present
    let profile_rel = format!("profiles/{}", new_id);
    if profile_dir.is_dir() {
        record_modrinth_installed(
            game_path,
            "modpack",
            &project_id,
            &new_id,
            std::slice::from_ref(&profile_rel),
        );
    }

    emit_mod_progress(&app_handle, "Сборка установлена", total_files.max(1), total_files.max(1));

    Ok(ModpackInstallResult {
        instance,
        installed_files,
    })
}
