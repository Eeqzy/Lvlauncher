use futures::stream::{self, StreamExt};
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

fn validate_safe_segment(segment: &str) -> Result<&str, String> {
    let path = Path::new(segment);
    let mut components = path.components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(segment),
        _ => Err(format!("Небезопасный идентификатор пути: {}", segment)),
    }
}

fn validate_safe_rel_path(rel: &str) -> Result<&str, String> {
    let path = Path::new(rel);
    if path.is_absolute() || rel.trim().is_empty() {
        return Err(format!("Небезопасный относительный путь: {}", rel));
    }
    for comp in path.components() {
        match comp {
            Component::Normal(_) => {}
            _ => return Err(format!("Небезопасный относительный путь: {}", rel)),
        }
    }
    Ok(rel)
}
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::process::Command;
use tokio::sync::Semaphore;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

const MOJANG_MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const MOJANG_RESOURCES_URL: &str = "https://resources.download.minecraft.net";
const MOJANG_LIBRARIES_URL: &str = "https://libraries.minecraft.net/";
const FABRIC_MAVEN_URL: &str = "https://maven.fabricmc.net/";
const QUILT_MAVEN_URL: &str = "https://maven.quiltmc.org/repository/release/";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub stage: String,
    pub file: String,
    pub current: usize,
    pub total: usize,
    pub percent: f32,
}

#[derive(Debug, Deserialize)]
struct VersionManifest {
    versions: Vec<ManifestVersionEntry>,
}

#[derive(Debug, Deserialize)]
struct ManifestVersionEntry {
    id: String,
    url: String,
}

#[derive(Debug, Deserialize)]
struct AssetIndexFile {
    objects: HashMap<String, AssetObject>,
}

#[derive(Debug, Deserialize)]
struct AssetObject {
    hash: String,
    #[allow(dead_code)]
    size: u64,
}

fn emit_progress(app_handle: &AppHandle, stage: &str, file: &str, current: usize, total: usize) {
    let percent = if total > 0 {
        (current as f32 / total as f32) * 100.0
    } else {
        0.0
    };
    let payload = DownloadProgress {
        stage: stage.to_string(),
        file: file.to_string(),
        current,
        total,
        percent,
    };
    let _ = app_handle.emit("download-progress", payload);
}

pub fn current_os_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

pub fn is_rule_allowed(rules: Option<&[Value]>) -> bool {
    let rules = match rules {
        Some(r) if !r.is_empty() => r,
        _ => return true,
    };

    let os_name = current_os_name();
    let is_64 = cfg!(target_pointer_width = "64");
    let mut allowed = false;

    for rule in rules {
        let action = rule
            .get("action")
            .and_then(|v| v.as_str())
            .unwrap_or("disallow");

        let os_match = if let Some(os_obj) = rule.get("os").and_then(|v| v.as_object()) {
            let name_ok = os_obj
                .get("name")
                .and_then(|v| v.as_str())
                .map(|n| n == os_name)
                .unwrap_or(true);
            let arch_ok = os_obj
                .get("arch")
                .and_then(|v| v.as_str())
                .map(|a| {
                    if a == "x86" {
                        !is_64
                    } else if a == "x64" || a == "x86_64" {
                        is_64
                    } else {
                        cfg!(target_arch = "aarch64") && a.contains("arm")
                    }
                })
                .unwrap_or(true);
            name_ok && arch_ok
        } else {
            true
        };

        // Strictly evaluate feature flags (all quick_play / demo / custom resolution default to false)
        let features_match =
            if let Some(features_obj) = rule.get("features").and_then(|v| v.as_object()) {
                features_obj.iter().all(|(key, expected)| {
                    let actual = match key.as_str() {
                        "is_demo_user"
                        | "has_custom_resolution"
                        | "has_quick_plays_support"
                        | "is_quick_play_singleplayer"
                        | "is_quick_play_multiplayer"
                        | "is_quick_play_realms" => false,
                        _ => false,
                    };
                    expected.as_bool().map(|v| v == actual).unwrap_or(false)
                })
            } else {
                true
            };

        if os_match && features_match {
            allowed = action == "allow";
        }
    }

    allowed
}

fn compute_sha1(path: &Path) -> Result<String, String> {
    let data = fs::read(path).map_err(|e| format!("Ошибка чтения файла {:?}: {}", path, e))?;
    let mut hasher = Sha1::new();
    hasher.update(&data);
    Ok(hex::encode(hasher.finalize()))
}

fn verify_sha1_bytes(bytes: &[u8], expected: &str) -> bool {
    let mut hasher = Sha1::new();
    hasher.update(bytes);
    let actual = hex::encode(hasher.finalize());
    actual.eq_ignore_ascii_case(expected)
}

async fn download_file_verified(
    _client: &Client,
    url: &str,
    dest: &Path,
    expected_sha1: Option<&str>,
    expected_size: Option<u64>,
) -> Result<(), String> {
    if dest.exists() {
        if let Ok(meta) = dest.metadata() {
            let len = meta.len();
            // Fast-path: skip SHA-1 recomputation when file size matches manifest size
            if let Some(sz) = expected_size {
                if sz > 0 && len == sz {
                    return Ok(());
                }
            } else if expected_sha1.is_none() && len > 0 {
                return Ok(());
            }
        }
        if let Some(sha) = expected_sha1 {
            if let Ok(actual) = compute_sha1(dest) {
                if actual.eq_ignore_ascii_case(sha) {
                    return Ok(());
                }
            }
        }
    }

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Ошибка создания директории {:?}: {}", parent, e))?;
    }

    let url_owned = url.to_string();
    let response = crate::http::send_with_fallback(|c| {
        let u = url_owned.clone();
        async move { c.get(&u).send().await }
    })
    .await
    .map_err(|e| format!("Ошибка загрузки {}: {}", url, e))?;

    if !response.status().is_success() {
        return Err(format!(
            "HTTP {} при загрузке {}",
            response.status(),
            url
        ));
    }

    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("Ошибка чтения ответа {}: {}", url, e))?;

    if let Some(sha) = expected_sha1 {
        if !verify_sha1_bytes(&bytes, sha) {
            return Err(format!("Несовпадение SHA-1 для файла {:?}", dest));
        }
    }

    fs::write(dest, &bytes).map_err(|e| format!("Ошибка записи файла {:?}: {}", dest, e))?;
    Ok(())
}

pub fn maven_coord_to_path(coord: &str) -> Result<String, String> {
    let (main_part, ext) = match coord.split_once('@') {
        Some((m, e)) => (m, e),
        None => (coord, "jar"),
    };
    let parts: Vec<&str> = main_part.split(':').collect();
    if parts.len() < 3 {
        return Err(format!("Некорректная Maven-координата: {}", coord));
    }
    let group_path = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let filename = if parts.len() >= 4 {
        format!("{}-{}-{}.{}", artifact, version, parts[3], ext)
    } else {
        format!("{}-{}.{}", artifact, version, ext)
    };
    Ok(format!("{}/{}/{}/{}", group_path, artifact, version, filename))
}

fn build_client() -> Result<Client, String> {
    crate::http::build_client(false)
}

#[derive(Debug, Clone)]
struct DownloadTask {
    url: String,
    dest: PathBuf,
    sha1: Option<String>,
    size: Option<u64>,
    label: String,
}

fn collect_vanilla_library_tasks(libraries: &[Value], game_dir: &Path) -> Vec<DownloadTask> {
    let mut tasks = Vec::new();
    let os_name = current_os_name();
    let arch_bits = if cfg!(target_pointer_width = "64") {
        "64"
    } else {
        "32"
    };

    for lib in libraries {
        let rules = lib.get("rules").and_then(|v| v.as_array());
        if !is_rule_allowed(rules.map(|v| v.as_slice())) {
            continue;
        }

        let downloads = lib.get("downloads");

        // Main artifact
        if let Some(artifact) = downloads.and_then(|d| d.get("artifact")) {
            if let (Some(path), Some(url)) = (
                artifact.get("path").and_then(|v| v.as_str()),
                artifact.get("url").and_then(|v| v.as_str()),
            ) {
                if validate_safe_rel_path(path).is_err() {
                    continue;
                }
                let sha1 = artifact
                    .get("sha1")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let size = artifact.get("size").and_then(|v| v.as_u64());
                tasks.push(DownloadTask {
                    url: url.to_string(),
                    dest: game_dir.join("libraries").join(path),
                    sha1,
                    size,
                    label: path.to_string(),
                });
            }
        } else if let Some(name) = lib.get("name").and_then(|v| v.as_str()) {
            if let Ok(rel_path) = maven_coord_to_path(name) {
                if validate_safe_rel_path(&rel_path).is_err() {
                    continue;
                }
                let base_url = lib
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or(MOJANG_LIBRARIES_URL);
                let normalized_base = if base_url.ends_with('/') {
                    base_url.to_string()
                } else {
                    format!("{}/", base_url)
                };
                tasks.push(DownloadTask {
                    url: format!("{}{}", normalized_base, rel_path),
                    dest: game_dir.join("libraries").join(&rel_path),
                    sha1: lib
                        .get("sha1")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    size: lib.get("size").and_then(|v| v.as_u64()),
                    label: rel_path,
                });
            }
        }

        // Native classifiers
        if let (Some(natives), Some(classifiers)) = (
            lib.get("natives").and_then(|v| v.as_object()),
            downloads.and_then(|d| d.get("classifiers")).and_then(|v| v.as_object()),
        ) {
            if let Some(raw_key) = natives.get(os_name).and_then(|v| v.as_str()) {
                let classifier_key = raw_key.replace("${arch}", arch_bits);
                if let Some(native_artifact) = classifiers.get(&classifier_key) {
                    if let (Some(path), Some(url)) = (
                        native_artifact.get("path").and_then(|v| v.as_str()),
                        native_artifact.get("url").and_then(|v| v.as_str()),
                    ) {
                        let sha1 = native_artifact
                            .get("sha1")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        let size = native_artifact.get("size").and_then(|v| v.as_u64());
                        tasks.push(DownloadTask {
                            url: url.to_string(),
                            dest: game_dir.join("libraries").join(path),
                            sha1,
                            size,
                            label: path.to_string(),
                        });
                    }
                }
            }
        }
    }

    tasks
}

async fn run_parallel_downloads(
    client: &Client,
    tasks: Vec<DownloadTask>,
    concurrency: usize,
    stage: &str,
    app_handle: &AppHandle,
) -> Result<(), String> {
    let total = tasks.len();
    if total == 0 {
        emit_progress(app_handle, stage, "", 0, 0);
        return Ok(());
    }

    let semaphore = Arc::new(Semaphore::new(concurrency));
    let completed = Arc::new(AtomicUsize::new(0));
    let stage_owned = stage.to_string();

    let results: Vec<Result<(), String>> = stream::iter(tasks.into_iter().map(|task| {
        let client = client.clone();
        let sem = Arc::clone(&semaphore);
        let done = Arc::clone(&completed);
        let handle = app_handle.clone();
        let stage_name = stage_owned.clone();

        async move {
            let _permit = sem
                .acquire()
                .await
                .map_err(|e| format!("Ошибка семафора загрузки: {}", e))?;
            download_file_verified(
                &client,
                &task.url,
                &task.dest,
                task.sha1.as_deref(),
                task.size,
            )
            .await?;
            let current = done.fetch_add(1, Ordering::Relaxed) + 1;
            emit_progress(&handle, &stage_name, &task.label, current, total);
            Ok(())
        }
    }))
    .buffer_unordered(concurrency)
    .collect()
    .await;

    for res in results {
        res?;
    }

    Ok(())
}

#[tauri::command]
pub fn get_installed_versions(game_dir: String) -> Result<Vec<String>, String> {
    let versions_dir = PathBuf::from(&game_dir).join("versions");
    if !versions_dir.is_dir() {
        return Ok(Vec::new());
    }

    let entries = fs::read_dir(&versions_dir)
        .map_err(|e| format!("Ошибка чтения папки versions: {}", e))?;

    let mut installed = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if let Some(id) = path.file_name().and_then(|n| n.to_str()) {
            let json_path = path.join(format!("{}.json", id));
            if json_path.is_file() {
                installed.push(id.to_string());
            }
        }
    }

    installed.sort_by(|a, b| b.cmp(a));
    Ok(installed)
}

#[derive(Debug, Serialize, Deserialize)]
struct VerifiedMarker {
    version: String,
    libraries: usize,
    #[serde(default)]
    assets: Option<usize>,
}

fn verified_marker_path(game_path: &Path, version_id: &str) -> PathBuf {
    game_path.join("versions").join(version_id).join(".verified")
}

fn write_verified_marker(
    game_path: &Path,
    version_id: &str,
    libraries: usize,
    assets: Option<usize>,
) {
    let marker = VerifiedMarker {
        version: version_id.to_string(),
        libraries,
        assets,
    };
    if let Ok(bytes) = serde_json::to_vec(&marker) {
        let _ = fs::write(verified_marker_path(game_path, version_id), bytes);
    }
}

fn read_profile_library_count(game_path: &Path, version_id: &str) -> usize {
    let json_path = game_path
        .join("versions")
        .join(version_id)
        .join(format!("{}.json", version_id));
    fs::read_to_string(&json_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|json| {
            json.get("libraries")
                .and_then(|v| v.as_array())
                .map(|a| a.len())
        })
        .unwrap_or(0)
}

fn is_version_verified(game_path: &Path, version_id: &str, require_jar: bool) -> bool {
    let version_dir = game_path.join("versions").join(version_id);
    let json_path = version_dir.join(format!("{}.json", version_id));
    let marker_path = verified_marker_path(game_path, version_id);

    if !json_path.is_file() || !marker_path.is_file() {
        return false;
    }
    if require_jar && !version_dir.join(format!("{}.jar", version_id)).is_file() {
        return false;
    }

    let Ok(marker_raw) = fs::read_to_string(&marker_path) else {
        return false;
    };
    let Ok(marker) = serde_json::from_str::<VerifiedMarker>(&marker_raw) else {
        return false;
    };
    if marker.version != version_id {
        return false;
    }

    let Ok(json_raw) = fs::read_to_string(&json_path) else {
        return false;
    };
    let Ok(version_json) = serde_json::from_str::<Value>(&json_raw) else {
        return false;
    };
    let lib_count = version_json
        .get("libraries")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    if marker.libraries != lib_count {
        return false;
    }

    if marker.assets.is_some() {
        if let Some(index_id) = version_json
            .get("assetIndex")
            .and_then(|a| a.get("id"))
            .and_then(|v| v.as_str())
        {
            let index_path = game_path
                .join("assets")
                .join("indexes")
                .join(format!("{}.json", index_id));
            if !index_path.is_file() {
                return false;
            }
        }
    }

    true
}

fn expected_loader_profile_id(
    loader: &str,
    mc_version: &str,
    loader_version: &str,
) -> Option<String> {
    match loader {
        "fabric" => Some(format!("fabric-loader-{}-{}", loader_version, mc_version)),
        "quilt" => Some(format!("quilt-loader-{}-{}", loader_version, mc_version)),
        "forge" => Some(format!("{}-forge-{}", mc_version, loader_version)),
        "neoforge" => Some(format!("neoforge-{}", loader_version)),
        "optifine" => Some(format!("{}-OptiFine_{}", mc_version, loader_version)),
        _ => None,
    }
}

#[tauri::command]
pub async fn download_minecraft_version(
    version_id: String,
    game_dir: String,
    force_repair: Option<bool>,
    app_handle: AppHandle,
) -> Result<(), String> {
    validate_safe_segment(&version_id)?;
    let game_path = PathBuf::from(&game_dir);

    if !force_repair.unwrap_or(false) && is_version_verified(&game_path, &version_id, true) {
        emit_progress(&app_handle, "done", &version_id, 1, 1);
        return Ok(());
    }

    let client = build_client()?;

    emit_progress(&app_handle, "manifest", "version_manifest_v2.json", 0, 1);
    let manifest: VersionManifest = crate::http::send_with_fallback(|c| async move {
        c.get(MOJANG_MANIFEST_URL).send().await
    })
    .await
    .map_err(|e| format!("Ошибка запроса манифеста Mojang: {}", e))?
    .json()
    .await
    .map_err(|e| format!("Ошибка разбора манифеста Mojang: {}", e))?;

    let entry = manifest
        .versions
        .into_iter()
        .find(|v| v.id == version_id)
        .ok_or_else(|| format!("Версия {} не найдена в манифесте Mojang", version_id))?;

    emit_progress(&app_handle, "manifest", &format!("{}.json", version_id), 0, 1);
    let entry_url = entry.url.clone();
    let version_json: Value = crate::http::send_with_fallback(|c| {
        let u = entry_url.clone();
        async move { c.get(&u).send().await }
    })
    .await
    .map_err(|e| format!("Ошибка запроса JSON версии {}: {}", version_id, e))?
    .json()
    .await
    .map_err(|e| format!("Ошибка разбора JSON версии {}: {}", version_id, e))?;

    let version_dir = game_path.join("versions").join(&version_id);
    fs::create_dir_all(&version_dir)
        .map_err(|e| format!("Ошибка создания директории версии: {}", e))?;

    let version_json_path = version_dir.join(format!("{}.json", version_id));
    let json_bytes = serde_json::to_vec_pretty(&version_json)
        .map_err(|e| format!("Ошибка сериализации JSON версии: {}", e))?;
    fs::write(&version_json_path, json_bytes)
        .map_err(|e| format!("Ошибка записи JSON версии: {}", e))?;
    emit_progress(&app_handle, "manifest", &format!("{}.json", version_id), 1, 1);

    // Client JAR with SHA-1 verification
    if let Some(client_dl) = version_json
        .get("downloads")
        .and_then(|d| d.get("client"))
    {
        let jar_url = client_dl
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or("В JSON версии отсутствует downloads.client.url")?;
        let jar_sha1 = client_dl.get("sha1").and_then(|v| v.as_str());
        let jar_size = client_dl.get("size").and_then(|v| v.as_u64());
        let jar_path = version_dir.join(format!("{}.jar", version_id));

        emit_progress(&app_handle, "client", &format!("{}.jar", version_id), 0, 1);
        download_file_verified(&client, jar_url, &jar_path, jar_sha1, jar_size).await?;
        emit_progress(&app_handle, "client", &format!("{}.jar", version_id), 1, 1);
    }

    // Libraries + natives
    let lib_count = version_json
        .get("libraries")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    if let Some(libraries) = version_json.get("libraries").and_then(|v| v.as_array()) {
        let lib_tasks = collect_vanilla_library_tasks(libraries, &game_path);
        run_parallel_downloads(&client, lib_tasks, 12, "libraries", &app_handle).await?;
    }

    // Asset index
    let mut asset_count: Option<usize> = None;
    if let Some(asset_index) = version_json.get("assetIndex") {
        let index_id = asset_index
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or("Отсутствует assetIndex.id")?;
        let index_url = asset_index
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or("Отсутствует assetIndex.url")?;
        let index_sha1 = asset_index.get("sha1").and_then(|v| v.as_str());
        let index_size = asset_index.get("size").and_then(|v| v.as_u64());

        let index_path = game_path
            .join("assets")
            .join("indexes")
            .join(format!("{}.json", index_id));
        emit_progress(&app_handle, "asset-index", &format!("{}.json", index_id), 0, 1);
        download_file_verified(&client, index_url, &index_path, index_sha1, index_size).await?;
        emit_progress(&app_handle, "asset-index", &format!("{}.json", index_id), 1, 1);

        let index_content = fs::read_to_string(&index_path)
            .map_err(|e| format!("Ошибка чтения assetIndex: {}", e))?;
        let parsed_index: AssetIndexFile = serde_json::from_str(&index_content)
            .map_err(|e| format!("Ошибка разбора assetIndex: {}", e))?;

        let mut asset_tasks = Vec::with_capacity(parsed_index.objects.len());
        let mut seen_hashes = std::collections::HashSet::new();
        for obj in parsed_index.objects.into_values() {
            if obj.hash.len() < 2 || !seen_hashes.insert(obj.hash.clone()) {
                continue;
            }
            let prefix = &obj.hash[0..2];
            let url = format!("{}/{}/{}", MOJANG_RESOURCES_URL, prefix, obj.hash);
            let dest = game_path
                .join("assets")
                .join("objects")
                .join(prefix)
                .join(&obj.hash);
            asset_tasks.push(DownloadTask {
                url,
                dest,
                sha1: Some(obj.hash.clone()),
                size: Some(obj.size),
                label: obj.hash,
            });
        }

        // Parallel assets download with Semaphore(20)
        asset_count = Some(asset_tasks.len());
        run_parallel_downloads(&client, asset_tasks, 20, "assets", &app_handle).await?;
    }

    write_verified_marker(&game_path, &version_id, lib_count, asset_count);
    emit_progress(&app_handle, "done", &version_id, 1, 1);
    Ok(())
}

async fn install_maven_profile_loader(
    client: &Client,
    profile_url: &str,
    default_maven: &str,
    stage: &str,
    game_path: &Path,
    app_handle: &AppHandle,
) -> Result<(), String> {
    emit_progress(app_handle, stage, "profile.json", 0, 1);
    let profile_url_owned = profile_url.to_string();
    let profile_json: Value = crate::http::send_with_fallback(|c| {
        let u = profile_url_owned.clone();
        async move { c.get(&u).send().await }
    })
    .await
    .map_err(|e| format!("Ошибка запроса профиля {}: {}", profile_url, e))?
    .json()
    .await
    .map_err(|e| format!("Ошибка разбора профиля {}: {}", profile_url, e))?;

    let profile_id = profile_json
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or("В профиле лоадера отсутствует поле id")?;
    validate_safe_segment(profile_id)?;

    let version_dir = game_path.join("versions").join(profile_id);
    fs::create_dir_all(&version_dir)
        .map_err(|e| format!("Ошибка создания директории {}: {}", profile_id, e))?;
    let profile_path = version_dir.join(format!("{}.json", profile_id));
    let bytes = serde_json::to_vec_pretty(&profile_json)
        .map_err(|e| format!("Ошибка сериализации профиля лоадера: {}", e))?;
    fs::write(&profile_path, bytes)
        .map_err(|e| format!("Ошибка записи профиля лоадера: {}", e))?;
    emit_progress(app_handle, stage, &format!("{}.json", profile_id), 1, 1);

    let mut tasks = Vec::new();
    if let Some(libraries) = profile_json.get("libraries").and_then(|v| v.as_array()) {
        for lib in libraries {
            let name = match lib.get("name").and_then(|v| v.as_str()) {
                Some(n) => n,
                None => continue,
            };
            let rel_path = maven_coord_to_path(name)?;
            validate_safe_rel_path(&rel_path)?;
            let base = lib
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or(default_maven);
            let normalized_base = if base.ends_with('/') {
                base.to_string()
            } else {
                format!("{}/", base)
            };
            tasks.push(DownloadTask {
                url: format!("{}{}", normalized_base, rel_path),
                dest: game_path.join("libraries").join(&rel_path),
                sha1: lib
                    .get("sha1")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                size: lib.get("size").and_then(|v| v.as_u64()),
                label: rel_path,
            });
        }
    }

    let lib_count = profile_json
        .get("libraries")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    run_parallel_downloads(client, tasks, 12, &format!("{}-libraries", stage), app_handle).await?;
    write_verified_marker(game_path, profile_id, lib_count, None);
    emit_progress(app_handle, "done", profile_id, 1, 1);
    Ok(())
}

async fn run_java_installer(
    installer_path: &Path,
    game_path: &Path,
    app_handle: &AppHandle,
    stage: &str,
) -> Result<(), String> {
    let launcher_profiles = game_path.join("launcher_profiles.json");
    if !launcher_profiles.exists() {
        fs::create_dir_all(game_path)
            .map_err(|e| format!("Ошибка создания папки игры: {}", e))?;
        fs::write(&launcher_profiles, r#"{"profiles":{}}"#)
            .map_err(|e| format!("Ошибка создания launcher_profiles.json: {}", e))?;
    }

    let java_list = crate::java::find_java_installations().await?;
    let java_path = java_list
        .first()
        .map(|j| j.path.clone())
        .unwrap_or_else(|| "java".to_string());

    emit_progress(app_handle, stage, "Running installer", 0, 1);
    let mut cmd = Command::new(&java_path);
    cmd.arg("-jar")
        .arg(installer_path)
        .arg("--installClient")
        .arg(game_path);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd
        .output()
        .await
        .map_err(|e| format!("Ошибка запуска инсталлятора через {}: {}", java_path, e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "Инсталлятор завершился с кодом {:?}:\n{}\n{}",
            output.status.code(),
            stdout,
            stderr
        ));
    }

    emit_progress(app_handle, stage, "Installer finished", 1, 1);
    Ok(())
}

#[tauri::command]
pub async fn install_loader(
    loader: String,
    mc_version: String,
    loader_version: String,
    game_dir: String,
    force_repair: Option<bool>,
    app_handle: AppHandle,
) -> Result<(), String> {
    validate_safe_segment(&mc_version)?;
    validate_safe_segment(&loader_version)?;
    let game_path = PathBuf::from(&game_dir);
    let loader_key = loader.to_lowercase();

    if !force_repair.unwrap_or(false) {
        if let Some(expected_id) =
            expected_loader_profile_id(&loader_key, &mc_version, &loader_version)
        {
            if is_version_verified(&game_path, &expected_id, false) {
                emit_progress(&app_handle, "done", &expected_id, 1, 1);
                return Ok(());
            }
        }
    }

    let client = build_client()?;

    match loader_key.as_str() {
        "fabric" => {
            let url = format!(
                "https://meta.fabricmc.net/v2/versions/loader/{}/{}/profile/json",
                mc_version, loader_version
            );
            install_maven_profile_loader(
                &client,
                &url,
                FABRIC_MAVEN_URL,
                "fabric",
                &game_path,
                &app_handle,
            )
            .await
        }
        "quilt" => {
            let url = format!(
                "https://meta.quiltmc.org/v2/versions/loader/{}/{}/profile/json",
                mc_version, loader_version
            );
            install_maven_profile_loader(
                &client,
                &url,
                QUILT_MAVEN_URL,
                "quilt",
                &game_path,
                &app_handle,
            )
            .await
        }
        "forge" => {
            let file_name = format!("forge-{}-{}-installer.jar", mc_version, loader_version);
            let url = format!(
                "https://maven.minecraftforge.net/net/minecraftforge/forge/{}-{}/{}",
                mc_version, loader_version, file_name
            );
            let installer_path = game_path.join("cache").join(&file_name);
            emit_progress(&app_handle, "forge", &file_name, 0, 1);
            download_file_verified(&client, &url, &installer_path, None, None).await?;
            run_java_installer(&installer_path, &game_path, &app_handle, "forge").await?;
            let profile_id = format!("{}-forge-{}", mc_version, loader_version);
            let lib_count = read_profile_library_count(&game_path, &profile_id);
            write_verified_marker(&game_path, &profile_id, lib_count, None);
            emit_progress(&app_handle, "done", &file_name, 1, 1);
            Ok(())
        }
        "neoforge" => {
            let file_name = format!("neoforge-{}-installer.jar", loader_version);
            let url = format!(
                "https://maven.neoforged.net/releases/net/neoforged/neoforge/{}/{}",
                loader_version, file_name
            );
            let installer_path = game_path.join("cache").join(&file_name);
            emit_progress(&app_handle, "neoforge", &file_name, 0, 1);
            download_file_verified(&client, &url, &installer_path, None, None).await?;
            run_java_installer(&installer_path, &game_path, &app_handle, "neoforge").await?;
            let profile_id = format!("neoforge-{}", loader_version);
            let lib_count = read_profile_library_count(&game_path, &profile_id);
            write_verified_marker(&game_path, &profile_id, lib_count, None);
            emit_progress(&app_handle, "done", &file_name, 1, 1);
            Ok(())
        }
        "optifine" => {
            let optifine_ver = format!("{}_HD_U_{}", mc_version, loader_version);
            let adload_url = format!(
                "https://optifine.net/adloadx?f=OptiFine_{}.jar",
                optifine_ver
            );
            emit_progress(&app_handle, "optifine", "adloadx", 0, 2);
            let adload_owned = adload_url.clone();
            let html = crate::http::send_with_fallback(|c| {
                let u = adload_owned.clone();
                async move { c.get(&u).send().await }
            })
            .await
            .map_err(|e| format!("Ошибка запроса страницы OptiFine: {}", e))?
            .text()
            .await
            .map_err(|e| format!("Ошибка чтения HTML OptiFine: {}", e))?;

            let re = Regex::new(r#"downloadx\?f=[^"'&\s]+&(?:amp;)?x=[^"'\s]+"#)
                .map_err(|e| format!("Ошибка regex: {}", e))?;
            let matched = re
                .find(&html)
                .ok_or("Не удалось найти ссылку downloadx на странице OptiFine")?
                .as_str()
                .replace("&amp;", "&");

            let download_url = format!("https://optifine.net/{}", matched);
            let jar_rel = format!(
                "optifine/OptiFine/{}/OptiFine-{}.jar",
                optifine_ver, optifine_ver
            );
            let jar_dest = game_path.join("libraries").join(&jar_rel);

            emit_progress(&app_handle, "optifine", &format!("OptiFine-{}.jar", optifine_ver), 1, 2);
            download_file_verified(&client, &download_url, &jar_dest, None, None).await?;

            let profile_id = format!("{}-OptiFine_{}", mc_version, loader_version);
            let profile_dir = game_path.join("versions").join(&profile_id);
            fs::create_dir_all(&profile_dir)
                .map_err(|e| format!("Ошибка создания папки профиля OptiFine: {}", e))?;

            let profile_json = json!({
                "id": profile_id,
                "inheritsFrom": mc_version,
                "type": "release",
                "mainClass": "net.minecraft.launchwrapper.Launch",
                "libraries": [
                    {
                        "name": format!("optifine:OptiFine:{}", optifine_ver)
                    }
                ],
                "arguments": {
                    "game": [
                        "--tweakClass",
                        "optifine.OptiFineTweaker"
                    ]
                }
            });

            let profile_path = profile_dir.join(format!("{}.json", profile_id));
            let bytes = serde_json::to_vec_pretty(&profile_json)
                .map_err(|e| format!("Ошибка сериализации профиля OptiFine: {}", e))?;
            fs::write(&profile_path, bytes)
                .map_err(|e| format!("Ошибка записи профиля OptiFine: {}", e))?;

            write_verified_marker(&game_path, &profile_id, 1, None);
            emit_progress(&app_handle, "done", &profile_id, 2, 2);
            Ok(())
        }
        other => Err(format!("Неподдерживаемый лоадер: {}", other)),
    }
}
