use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;
use std::fs;
use std::future::Future;
use std::path::{Component, Path};
use std::pin::Pin;
use tauri::{AppHandle, Emitter};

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
}

#[derive(Debug, Deserialize)]
struct SearchResponse {
    hits: Vec<ModrinthProject>,
}

#[derive(Debug, Deserialize)]
struct ProjectVersion {
    files: Vec<VersionFile>,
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

fn target_subdir_for_project_type(project_type: &str) -> &'static str {
    match project_type.trim().to_lowercase().as_str() {
        "resourcepack" => "resourcepacks",
        "datapack" => "datapacks",
        "shader" => "shaderpacks",
        _ => "mods",
    }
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
    let ptype = match project_type
        .as_deref()
        .unwrap_or("mod")
        .trim()
        .to_lowercase()
        .as_str()
    {
        "resourcepack" | "datapack" | "shader" | "modpack" | "mod" => project_type
            .unwrap_or_else(|| "mod".to_string())
            .trim()
            .to_lowercase(),
        _ => "mod".to_string(),
    };

    // Do not hard-filter the catalog by the active instance MC version —
    // users should see all projects; version choice happens at install time.
    let _ = mc_version;
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{}", ptype)]];
    let loader_norm = loader.trim().to_lowercase();
    if (ptype == "mod" || ptype == "modpack")
        && !loader_norm.is_empty()
        && loader_norm != "vanilla"
    {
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
) -> Result<Vec<ModrinthVersionInfo>, String> {
    let mut params: Vec<(&str, String)> = Vec::new();
    let loader_norm = loader.trim().to_lowercase();
    if !loader_norm.is_empty() && loader_norm != "vanilla" {
        params.push(("loaders", json!([loader_norm]).to_string()));
    }
    // Empty mc_version → return all loader-compatible releases for the picker UI.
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

    Ok(versions.into_iter().take(40).collect())
}

#[tauri::command]
pub async fn install_modrinth_mod(
    project_id: String,
    mc_version: String,
    loader: String,
    game_dir: String,
    project_type: Option<String>,
    version_id: Option<String>,
    app_handle: AppHandle,
) -> Result<Vec<String>, String> {
    let client = build_client()?;
    let ptype = project_type.as_deref().unwrap_or("mod");
    let subdir = target_subdir_for_project_type(ptype);
    let target_dir = Path::new(&game_dir).join(subdir);
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Ошибка создания папки {}: {}", subdir, e))?;

    let mut visited = HashSet::new();
    let mut installed = Vec::new();

    install_project_recursive(
        &client,
        &project_id,
        &mc_version,
        &loader,
        ptype,
        version_id.as_deref(),
        &target_dir,
        &app_handle,
        &mut visited,
        &mut installed,
    )
    .await?;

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
    app_handle: &'a AppHandle,
    visited: &'a mut HashSet<String>,
    installed: &'a mut Vec<String>,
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
            let ptype = project_type.trim().to_lowercase();
            let loader_norm = loader.trim().to_lowercase();
            if (ptype == "mod" || ptype == "modpack")
                && !loader_norm.is_empty()
                && loader_norm != "vanilla"
            {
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
        emit_mod_progress(app_handle, &file.filename, installed.len(), installed.len());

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
                        app_handle,
                        visited,
                        installed,
                    )
                    .await?;
                }
            }
        }

        Ok(())
    })
}
