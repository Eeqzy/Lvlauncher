use crate::config::profiles_dir_for_game;
use crate::downloader::{current_os_name, is_rule_allowed, maven_coord_to_path};
use crate::mods_manager::{minecraft_game_dir, profile_mods_dir};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use zip::ZipArchive;

fn validate_safe_segment(segment: &str) -> Result<&str, String> {
    let path = Path::new(segment);
    let mut components = path.components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(segment),
        _ => Err(format!("Небезопасный идентификатор пути: {}", segment)),
    }
}

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Serialize, Deserialize)]
struct LaunchCache {
    version_id: String,
    main_class: String,
    classpath: String,
    jvm_arg_templates: Vec<String>,
    game_arg_templates: Vec<String>,
    assets_index_name: String,
    version_type: String,
    profile_mtime_secs: u64,
}

fn file_mtime_secs(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn escape_java_argfile_token(arg: &str) -> String {
    if arg.is_empty() {
        return "\"\"".to_string();
    }
    let needs_quote = arg
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, '"' | '\\' | '#' | '\''));
    if !needs_quote {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 8);
    out.push('"');
    for ch in arg.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn write_args_file(path: &Path, args: &[String]) -> Result<(), String> {
    let mut content = String::new();
    for arg in args {
        content.push_str(&escape_java_argfile_token(arg));
        content.push('\n');
    }
    fs::write(path, content.as_bytes())
        .map_err(|e| format!("Ошибка записи файла аргументов {:?}: {}", path, e))
}

struct MergedProfile {
    main_class: String,
    libraries: Vec<Value>,
    jvm_args: Vec<Value>,
    game_args: Vec<Value>,
    legacy_minecraft_args: Option<String>,
    assets_index_name: String,
    version_type: String,
    jar_path: PathBuf,
}

fn load_and_merge_profile(
    version_id: &str,
    game_dir: &Path,
    visited: &mut HashSet<String>,
) -> Result<MergedProfile, String> {
    validate_safe_segment(version_id)?;
    if !visited.insert(version_id.to_string()) {
        return Err(format!("Обнаружена циклическая зависимость inheritsFrom: {}", version_id));
    }

    let json_path = game_dir
        .join("versions")
        .join(version_id)
        .join(format!("{}.json", version_id));
    let raw = fs::read_to_string(&json_path)
        .map_err(|e| format!("Ошибка чтения профиля {:?}: {}", json_path, e))?;
    let json: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Ошибка разбора JSON {:?}: {}", json_path, e))?;

    let own_jar = game_dir
        .join("versions")
        .join(version_id)
        .join(format!("{}.jar", version_id));

    let own_libraries = json
        .get("libraries")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let own_jvm_args = json
        .get("arguments")
        .and_then(|a| a.get("jvm"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let own_game_args = json
        .get("arguments")
        .and_then(|a| a.get("game"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let own_legacy = json
        .get("minecraftArguments")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let own_main_class = json
        .get("mainClass")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let own_assets = json
        .get("assetIndex")
        .and_then(|a| a.get("id"))
        .and_then(|v| v.as_str())
        .or_else(|| json.get("assets").and_then(|v| v.as_str()))
        .map(|s| s.to_string());
    let own_type = json
        .get("type")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    if let Some(parent_id) = json.get("inheritsFrom").and_then(|v| v.as_str()) {
        let parent = load_and_merge_profile(parent_id, game_dir, visited)?;

        // Child libraries first so deduplication prefers child versions
        let mut libraries = own_libraries;
        libraries.extend(parent.libraries);

        let mut jvm_args = parent.jvm_args;
        jvm_args.extend(own_jvm_args);

        let mut game_args = parent.game_args;
        game_args.extend(own_game_args);

        let jar_path = if own_jar.is_file() {
            own_jar
        } else {
            parent.jar_path
        };

        Ok(MergedProfile {
            main_class: own_main_class.unwrap_or(parent.main_class),
            libraries,
            jvm_args,
            game_args,
            legacy_minecraft_args: own_legacy.or(parent.legacy_minecraft_args),
            assets_index_name: own_assets.unwrap_or(parent.assets_index_name),
            version_type: own_type.unwrap_or(parent.version_type),
            jar_path,
        })
    } else {
        Ok(MergedProfile {
            main_class: own_main_class
                .ok_or_else(|| format!("В профиле {} отсутствует mainClass", version_id))?,
            libraries: own_libraries,
            jvm_args: own_jvm_args,
            game_args: own_game_args,
            legacy_minecraft_args: own_legacy,
            assets_index_name: own_assets.unwrap_or_else(|| version_id.to_string()),
            version_type: own_type.unwrap_or_else(|| "release".to_string()),
            jar_path: own_jar,
        })
    }
}

fn artifact_dedup_key(lib: &Value) -> Option<String> {
    let name = lib.get("name")?.as_str()?;
    let main_part = name.split('@').next().unwrap_or(name);
    let parts: Vec<&str> = main_part.split(':').collect();
    if parts.len() >= 4 {
        Some(format!("{}:{}:{}", parts[0], parts[1], parts[3]))
    } else if parts.len() >= 2 {
        Some(format!("{}:{}", parts[0], parts[1]))
    } else {
        None
    }
}

fn resolve_library_jar_path(lib: &Value, game_dir: &Path) -> Option<PathBuf> {
    if let Some(rel_path) = lib
        .get("downloads")
        .and_then(|d| d.get("artifact"))
        .and_then(|a| a.get("path"))
        .and_then(|v| v.as_str())
    {
        return Some(game_dir.join("libraries").join(rel_path));
    }
    if let Some(name) = lib.get("name").and_then(|v| v.as_str()) {
        if let Ok(rel_path) = maven_coord_to_path(name) {
            return Some(game_dir.join("libraries").join(rel_path));
        }
    }
    None
}

fn extract_natives(
    libraries: &[Value],
    game_dir: &Path,
    natives_dir: &Path,
) -> Result<(), String> {
    fs::create_dir_all(natives_dir)
        .map_err(|e| format!("Ошибка создания папки natives: {}", e))?;

    let os_name = current_os_name();
    let arch_bits = if cfg!(target_pointer_width = "64") {
        "64"
    } else {
        "32"
    };

    // Collect native jars to build a cache stamp
    let mut native_entries: Vec<(PathBuf, Vec<String>)> = Vec::new();
    let mut stamp_parts: Vec<String> = Vec::new();

    for lib in libraries {
        let rules = lib.get("rules").and_then(|v| v.as_array());
        if !is_rule_allowed(rules.map(|v| v.as_slice())) {
            continue;
        }

        let natives_map = match lib.get("natives").and_then(|v| v.as_object()) {
            Some(m) => m,
            None => continue,
        };
        let raw_key = match natives_map.get(os_name).and_then(|v| v.as_str()) {
            Some(k) => k,
            None => continue,
        };
        let classifier_key = raw_key.replace("${arch}", arch_bits);

        let native_rel_path = match lib
            .get("downloads")
            .and_then(|d| d.get("classifiers"))
            .and_then(|c| c.get(&classifier_key))
            .and_then(|a| a.get("path"))
            .and_then(|v| v.as_str())
        {
            Some(p) => p,
            None => continue,
        };

        let jar_path = game_dir.join("libraries").join(native_rel_path);
        if !jar_path.is_file() {
            continue;
        }

        let jar_len = jar_path.metadata().map(|m| m.len()).unwrap_or(0);
        stamp_parts.push(format!("{}:{}", native_rel_path, jar_len));

        let excludes: Vec<String> = lib
            .get("extract")
            .and_then(|e| e.get("exclude"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();

        native_entries.push((jar_path, excludes));
    }

    if native_entries.is_empty() {
        return Ok(());
    }

    stamp_parts.sort();
    let expected_stamp = stamp_parts.join("\n");
    let stamp_path = natives_dir.join(".natives_stamp");
    if let Ok(existing_stamp) = fs::read_to_string(&stamp_path) {
        if existing_stamp == expected_stamp {
            let has_native_file = fs::read_dir(natives_dir)
                .map(|entries| {
                    entries.flatten().any(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        name.ends_with(".dll")
                            || name.ends_with(".so")
                            || name.ends_with(".dylib")
                            || name.contains(".so.")
                    })
                })
                .unwrap_or(false);
            if has_native_file {
                return Ok(());
            }
        }
    }

    for (jar_path, excludes) in native_entries {
        let file = File::open(&jar_path)
            .map_err(|e| format!("Ошибка открытия native jar {:?}: {}", jar_path, e))?;
        let mut archive = ZipArchive::new(file)
            .map_err(|e| format!("Ошибка чтения zip {:?}: {}", jar_path, e))?;

        for i in 0..archive.len() {
            let entry = archive
                .by_index(i)
                .map_err(|e| format!("Ошибка чтения элемента zip: {}", e))?;
            let name = entry.name().to_string();

            if entry.is_dir() || excludes.iter().any(|ex| name.starts_with(ex)) {
                continue;
            }

            let is_native_lib = name.ends_with(".dll")
                || name.ends_with(".so")
                || name.ends_with(".dylib")
                || name.contains(".so.");
            if !is_native_lib {
                continue;
            }

            let out_name = Path::new(&name)
                .file_name()
                .ok_or_else(|| format!("Некорректное имя файла в архиве: {}", name))?;
            let out_name_str = out_name
                .to_str()
                .ok_or_else(|| format!("Некорректная кодировка имени файла: {}", name))?;
            validate_safe_segment(out_name_str)?;
            let out_path = natives_dir.join(out_name);
            if !out_path.starts_with(natives_dir) {
                return Err(format!("Обнаружена попытка Zip Slip: {}", name));
            }
            let mut out_file = File::create(&out_path)
                .map_err(|e| format!("Ошибка создания {:?}: {}", out_path, e))?;
            const MAX_NATIVE_BYTES: u64 = 128 * 1024 * 1024;
            let mut limited = io::Read::take(entry, MAX_NATIVE_BYTES + 1);
            let written = io::copy(&mut limited, &mut out_file)
                .map_err(|e| format!("Ошибка распаковки {:?}: {}", out_path, e))?;
            if written > MAX_NATIVE_BYTES {
                let _ = fs::remove_file(&out_path);
                return Err(format!("Превышен допустимый размер native-библиотеки: {}", name));
            }
        }
    }

    let _ = fs::write(&stamp_path, expected_stamp);
    Ok(())
}

fn build_classpath(libraries: &[Value], game_dir: &Path, version_jar: &Path) -> String {
    let mut seen_artifacts: HashSet<String> = HashSet::new();
    let mut seen_paths: HashSet<PathBuf> = HashSet::new();
    let mut cp_entries: Vec<String> = Vec::new();

    for lib in libraries {
        let rules = lib.get("rules").and_then(|v| v.as_array());
        if !is_rule_allowed(rules.map(|v| v.as_slice())) {
            continue;
        }

        if let Some(key) = artifact_dedup_key(lib) {
            if !seen_artifacts.insert(key) {
                continue;
            }
        }

        if let Some(jar_path) = resolve_library_jar_path(lib, game_dir) {
            if jar_path.is_file() && seen_paths.insert(jar_path.clone()) {
                cp_entries.push(jar_path.to_string_lossy().to_string());
            }
        }
    }

    if version_jar.is_file() {
        cp_entries.push(version_jar.to_string_lossy().to_string());
    }

    let separator = if cfg!(target_os = "windows") {
        ";"
    } else {
        ":"
    };
    cp_entries.join(separator)
}

fn expand_argument_values(items: &[Value]) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        if let Some(s) = item.as_str() {
            out.push(s.to_string());
        } else if let Some(obj) = item.as_object() {
            let rules = obj.get("rules").and_then(|v| v.as_array());
            if !is_rule_allowed(rules.map(|v| v.as_slice())) {
                continue;
            }
            if let Some(val) = obj.get("value") {
                if let Some(s) = val.as_str() {
                    out.push(s.to_string());
                } else if let Some(arr) = val.as_array() {
                    for v in arr {
                        if let Some(s) = v.as_str() {
                            out.push(s.to_string());
                        }
                    }
                }
            }
        }
    }
    out
}

fn substitute_vars(arg: &str, vars: &[(&str, &str)]) -> String {
    let mut result = arg.to_string();
    for (key, value) in vars {
        result = result.replace(key, value);
    }
    result
}

fn is_quick_play_flag(arg: &str) -> bool {
    matches!(
        arg,
        "--quickPlayPath"
            | "--quickPlaySingleplayer"
            | "--quickPlayMultiplayer"
            | "--quickPlayRealms"
    )
}

fn sanitize_game_args(raw_args: Vec<String>, is_offline: bool) -> Vec<String> {
    let mut sanitized = Vec::with_capacity(raw_args.len());
    let mut i = 0;

    while i < raw_args.len() {
        let arg = &raw_args[i];

        if is_quick_play_flag(arg) {
            i += 1;
            if i < raw_args.len() && !raw_args[i].starts_with("--") {
                i += 1;
            }
            continue;
        }

        if arg.starts_with("--quickPlay") {
            if let Some((_, _val)) = arg.split_once('=') {
                i += 1;
                continue;
            }
        }

        // Offline accounts must not send MSA-only xuid/clientId flags (1.16.4+ disables Multiplayer)
        if is_offline && matches!(arg.as_str(), "--xuid" | "--clientId") {
            i += 1;
            if i < raw_args.len() && !raw_args[i].starts_with("--") {
                i += 1;
            }
            continue;
        }

        if is_offline && (arg.starts_with("--xuid=") || arg.starts_with("--clientId=")) {
            i += 1;
            continue;
        }

        if arg.starts_with("--") && i + 1 < raw_args.len() && !raw_args[i + 1].starts_with("--") {
            let val = &raw_args[i + 1];
            if val.contains("${") && val.contains('}') {
                i += 2;
                continue;
            }
            sanitized.push(arg.clone());
            sanitized.push(val.clone());
            i += 2;
            continue;
        }

        if arg.contains("${") && arg.contains('}') {
            i += 1;
            continue;
        }

        sanitized.push(arg.clone());
        i += 1;
    }

    sanitized
}

fn detect_java_major_from_release(java_path: &str) -> Option<u32> {
    let java_bin = Path::new(java_path);
    let java_home = java_bin.parent()?.parent()?;
    let release_path = java_home.join("release");
    let content = fs::read_to_string(release_path).ok()?;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("JAVA_VERSION=") {
            let ver = rest.trim().trim_matches('"');
            let first = ver.split('.').next()?;
            let major: u32 = first.parse().ok()?;
            if major == 1 {
                let second = ver.split('.').nth(1)?;
                return second.parse().ok();
            }
            return Some(major);
        }
    }
    None
}

const MODERN_G1GC_FLAGS: &[&str] = &[
    "-XX:+UseG1GC",
    "-XX:+UnlockExperimentalVMOptions",
    "-XX:G1NewSizePercent=20",
    "-XX:G1ReservePercent=20",
    "-XX:MaxGCPauseMillis=50",
    "-XX:G1HeapRegionSize=32M",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoaderKind {
    Fabric,
    Quilt,
    Forge,
    NeoForge,
    Other,
}

fn detect_loader_kind(version_id: &str, main_class: &str) -> LoaderKind {
    let ver = version_id.to_lowercase();
    let mc = main_class.to_lowercase();

    if mc.contains("quiltmc") || ver.contains("quilt") {
        LoaderKind::Quilt
    } else if mc.contains("fabricmc") || ver.contains("fabric") {
        LoaderKind::Fabric
    } else if mc.contains("neoforge") || ver.contains("neoforge") {
        LoaderKind::NeoForge
    } else if ver.contains("forge")
        || mc.contains("forge")
        || mc.contains("cpw.mods.bootstraplauncher")
        || mc.contains("cpw.mods.modlauncher")
    {
        LoaderKind::Forge
    } else {
        LoaderKind::Other
    }
}

fn collect_active_mod_jars(mods_dir: &Path) -> Vec<PathBuf> {
    let mut jars = Vec::new();
    if let Ok(entries) = fs::read_dir(mods_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if name.ends_with(".jar") {
                    jars.push(path);
                }
            }
        }
    }
    jars.sort();
    jars
}

fn hash_str_sha1(value: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(value.as_bytes());
    hex::encode(hasher.finalize())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunningGameInstance {
    pub pid: u32,
    pub seq: u64,
    pub instance_name: String,
    pub username: String,
    pub version_id: String,
}

static RUNNING_INSTANCES: OnceLock<Mutex<Vec<RunningGameInstance>>> = OnceLock::new();
static NEXT_INSTANCE_SEQ: AtomicU64 = AtomicU64::new(1);

fn running_instances() -> &'static Mutex<Vec<RunningGameInstance>> {
    RUNNING_INSTANCES.get_or_init(|| Mutex::new(Vec::new()))
}

fn snapshot_running_instances() -> Vec<RunningGameInstance> {
    running_instances()
        .lock()
        .map(|list| list.clone())
        .unwrap_or_default()
}

fn emit_running_instances(app_handle: &AppHandle) {
    let list = snapshot_running_instances();
    let _ = app_handle.emit("game-instances-changed", list);
}

#[tauri::command]
pub fn get_running_minecraft() -> Vec<RunningGameInstance> {
    snapshot_running_instances()
}

fn kill_pid_tree(pid: u32) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("taskkill");
        cmd.args(["/F", "/T", "/PID", &pid.to_string()]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let status = cmd
            .status()
            .map_err(|e| format!("Не удалось выполнить taskkill для PID {}: {}", pid, e))?;
        if !status.success() {
            // Process may already be exiting; ignore non-zero only if already gone
            let _ = status;
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status();
        Ok(())
    }
}

#[tauri::command]
pub fn kill_running_minecraft(pid: Option<u32>, app_handle: AppHandle) -> Result<usize, String> {
    let pids_to_kill: Vec<u32> = {
        let mut guard = running_instances()
            .lock()
            .map_err(|_| "Не удалось получить доступ к списку процессов".to_string())?;
        let targets: Vec<u32> = match pid {
            Some(target) => guard
                .iter()
                .filter(|item| item.pid == target)
                .map(|item| item.pid)
                .collect(),
            None => guard.iter().map(|item| item.pid).collect(),
        };
        guard.retain(|item| !targets.contains(&item.pid));
        targets
    };

    for target_pid in &pids_to_kill {
        kill_pid_tree(*target_pid)?;
    }

    emit_running_instances(&app_handle);
    Ok(pids_to_kill.len())
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
struct LaunchArgsMeta {
    version_id: String,
    game_dir: String,
    instance_id: String,
    profile_mods_dir: String,
    mods_arg_hash: String,
    java_path: String,
    ram_mb: u32,
    username: String,
    uuid: String,
    token_hash: String,
    user_type: String,
    #[serde(default)]
    offline_env_rev: u32,
    profile_mtime_secs: u64,
}

fn spawn_and_monitor(
    mut cmd: Command,
    java_path: &str,
    effective_game_dir: &Path,
    instance_name: String,
    username: String,
    version_id: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    cmd.current_dir(effective_game_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Ошибка запуска Java ({}): {}", java_path, e))?;

    let spawned_pid = child.id();
    if let Some(pid) = spawned_pid {
        let seq = NEXT_INSTANCE_SEQ.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut list) = running_instances().lock() {
            list.push(RunningGameInstance {
                pid,
                seq,
                instance_name,
                username,
                version_id,
            });
        }
        emit_running_instances(&app_handle);
    }

    if let Some(stdout) = child.stdout.take() {
        let handle = app_handle.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = handle.emit("game-log", line);
            }
        });
    }

    if let Some(stderr) = child.stderr.take() {
        let handle = app_handle.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = handle.emit("game-log", line);
            }
        });
    }

    // Keep waiting in background so zombie processes are reaped and PID state stays accurate
    let handle = app_handle.clone();
    tokio::spawn(async move {
        let status = child.wait().await;
        if let Some(pid) = spawned_pid {
            if let Ok(mut list) = running_instances().lock() {
                list.retain(|item| item.pid != pid);
            }
            emit_running_instances(&handle);
        }
        if let Ok(status) = status {
            let _ = handle.emit(
                "game-log",
                format!("[LVLauncher] Minecraft exited with status: {}", status),
            );
        }
    });

    Ok(())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn launch_minecraft(
    java_path: String,
    version_id: String,
    game_dir: String,
    instance_dir: Option<String>,
    instance_id: Option<String>,
    instance_name: Option<String>,
    username: String,
    uuid: String,
    access_token: String,
    account_type: Option<String>,
    ram_mb: u32,
    app_handle: AppHandle,
) -> Result<(), String> {
    validate_safe_segment(&version_id)?;

    let is_offline = account_type
        .as_deref()
        .map(|t| t.eq_ignore_ascii_case("offline"))
        .unwrap_or_else(|| access_token.trim().is_empty() || access_token.trim() == "0");
    let effective_user_type = if is_offline { "legacy" } else { "msa" };
    let effective_access_token = if access_token.trim().is_empty() {
        "0"
    } else {
        access_token.trim()
    };
    let display_instance_name = instance_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| instance_id.clone())
        .unwrap_or_else(|| version_id.clone());

    let game_path = PathBuf::from(&game_dir);
    let effective_game_dir = minecraft_game_dir(&game_path);

    let resolved_instance_id = instance_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            instance_dir
                .as_deref()
                .map(Path::new)
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .map(|s| s.to_string())
        });

    let resolved_profile_mods_dir: Option<PathBuf> = match (
        resolved_instance_id.as_deref(),
        profiles_dir_for_game(&game_path),
    ) {
        (Some(inst_id), Ok(profiles_root)) => {
            let dir = profile_mods_dir(&profiles_root, inst_id)?;
            fs::create_dir_all(&dir)
                .map_err(|e| format!("Ошибка создания папки модов профиля {:?}: {}", dir, e))?;
            Some(dir)
        }
        _ => None,
    };

    let profile_mods_dir_str = resolved_profile_mods_dir
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let is_forge_like_version = version_id.to_lowercase().contains("forge");
    let mods_arg_value_for_meta = if is_forge_like_version {
        resolved_profile_mods_dir
            .as_deref()
            .map(|dir| {
                collect_active_mod_jars(dir)
                    .into_iter()
                    .map(|p| p.to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default()
    } else {
        String::new()
    };

    let version_dir = game_path.join("versions").join(&version_id);
    let json_path = version_dir.join(format!("{}.json", version_id));
    let verified_marker = version_dir.join(".verified");
    let cache_path = version_dir.join("launch_cache.json");
    let args_file_path = version_dir.join("launch_args.txt");
    let args_meta_path = version_dir.join("launch_args.meta");
    let natives_dir = version_dir.join("natives");
    let current_mtime = file_mtime_secs(&json_path);

    let expected_meta = LaunchArgsMeta {
        version_id: version_id.clone(),
        game_dir: effective_game_dir.to_string_lossy().to_string(),
        instance_id: resolved_instance_id.clone().unwrap_or_default(),
        profile_mods_dir: profile_mods_dir_str.clone(),
        mods_arg_hash: hash_str_sha1(&mods_arg_value_for_meta),
        java_path: java_path.clone(),
        ram_mb,
        username: username.clone(),
        uuid: uuid.clone(),
        token_hash: hash_str_sha1(effective_access_token),
        user_type: effective_user_type.to_string(),
        offline_env_rev: 2,
        profile_mtime_secs: current_mtime,
    };

    // Instant launch fast-path: spawn javaw.exe with @launch_args.txt immediately
    if verified_marker.is_file()
        && cache_path.is_file()
        && args_file_path.is_file()
        && args_meta_path.is_file()
    {
        if let Ok(raw_meta) = fs::read_to_string(&args_meta_path) {
            if let Ok(saved_meta) = serde_json::from_str::<LaunchArgsMeta>(&raw_meta) {
                if saved_meta == expected_meta {
                    let mut cmd = Command::new(&java_path);
                    cmd.arg(format!("@{}", args_file_path.to_string_lossy()));
                    return spawn_and_monitor(
                        cmd,
                        &java_path,
                        &effective_game_dir,
                        display_instance_name,
                        username,
                        version_id,
                        app_handle,
                    );
                }
            }
        }
    }

    let cached_profile: Option<LaunchCache> =
        if verified_marker.is_file() && cache_path.is_file() && natives_dir.is_dir() {
            fs::read_to_string(&cache_path)
                .ok()
                .and_then(|raw| serde_json::from_str::<LaunchCache>(&raw).ok())
                .filter(|c| c.version_id == version_id && c.profile_mtime_secs == current_mtime)
        } else {
            None
        };

    let cache = if let Some(c) = cached_profile {
        c
    } else {
        let mut visited = HashSet::new();
        let profile = load_and_merge_profile(&version_id, &game_path, &mut visited)?;
        extract_natives(&profile.libraries, &game_path, &natives_dir)?;
        let classpath = build_classpath(&profile.libraries, &game_path, &profile.jar_path);
        let jvm_arg_templates = expand_argument_values(&profile.jvm_args);
        let game_arg_templates = if !profile.game_args.is_empty() {
            expand_argument_values(&profile.game_args)
        } else if let Some(legacy) = profile.legacy_minecraft_args {
            legacy.split_whitespace().map(|s| s.to_string()).collect()
        } else {
            Vec::new()
        };

        let built = LaunchCache {
            version_id: version_id.clone(),
            main_class: profile.main_class,
            classpath,
            jvm_arg_templates,
            game_arg_templates,
            assets_index_name: profile.assets_index_name,
            version_type: profile.version_type,
            profile_mtime_secs: current_mtime,
        };
        if let Ok(bytes) = serde_json::to_vec(&built) {
            let _ = fs::write(&cache_path, bytes);
        }
        built
    };

    let assets_root = game_path.join("assets");
    let libraries_dir = game_path.join("libraries");
    let cp_sep = if cfg!(target_os = "windows") {
        ";"
    } else {
        ":"
    };

    let natives_str = natives_dir.to_string_lossy().to_string();
    let game_dir_str = effective_game_dir.to_string_lossy().to_string();
    let assets_root_str = assets_root.to_string_lossy().to_string();
    let libs_dir_str = libraries_dir.to_string_lossy().to_string();

    let vars: Vec<(&str, &str)> = vec![
        ("${auth_player_name}", &username),
        ("${version_name}", &version_id),
        ("${game_directory}", &game_dir_str),
        ("${assets_root}", &assets_root_str),
        ("${assets_index_name}", &cache.assets_index_name),
        ("${auth_uuid}", &uuid),
        ("${auth_access_token}", effective_access_token),
        ("${user_type}", effective_user_type),
        ("${version_type}", &cache.version_type),
        ("${natives_directory}", &natives_str),
        ("${launcher_name}", "LVLauncher"),
        ("${launcher_version}", "0.2.7"),
        ("${classpath}", &cache.classpath),
        ("${library_directory}", &libs_dir_str),
        ("${classpath_separator}", cp_sep),
        ("${clientid}", "0"),
        ("${auth_xuid}", "0"),
        ("${resolution_width}", "1280"),
        ("${resolution_height}", "720"),
    ];

    let mut cmd_args: Vec<String> = Vec::new();
    let min_ram = ram_mb.min(512);
    cmd_args.push(format!("-Xmx{}M", ram_mb));
    cmd_args.push(format!("-Xms{}M", min_ram));

    let java_major = detect_java_major_from_release(&java_path).unwrap_or(0);
    let has_gc_flag = cache.jvm_arg_templates.iter().any(|a| {
        a.contains("UseG1GC")
            || a.contains("UseZGC")
            || a.contains("UseShenandoahGC")
            || a.contains("UseParallelGC")
            || a.contains("UseSerialGC")
    });
    if java_major >= 17 && !has_gc_flag {
        for flag in MODERN_G1GC_FLAGS {
            cmd_args.push((*flag).to_string());
        }
    }

    cmd_args.push(format!("-Djava.library.path={}", natives_str));

    // For offline accounts, prevent authlib from querying Mojang/Microsoft privilege
    // endpoints (which return HTTP 401 and disable Multiplayer & Realms in 1.16.4+).
    if is_offline {
        cmd_args.push("-Dminecraft.api.env=custom".to_string());
        cmd_args.push("-Dminecraft.api.auth.host=https://nope.invalid".to_string());
        cmd_args.push("-Dminecraft.api.account.host=https://nope.invalid".to_string());
        cmd_args.push("-Dminecraft.api.session.host=https://nope.invalid".to_string());
        cmd_args.push("-Dminecraft.api.services.host=https://nope.invalid".to_string());
    }

    let loader_kind = detect_loader_kind(&version_id, &cache.main_class);
    if !profile_mods_dir_str.is_empty() {
        match loader_kind {
            LoaderKind::Fabric => {
                cmd_args.push(format!("-Dfabric.modsFolder={}", profile_mods_dir_str));
            }
            LoaderKind::Quilt => {
                cmd_args.push(format!("-Dloader.modsDir={}", profile_mods_dir_str));
            }
            _ => {}
        }
    }

    let mut has_cp = false;
    for arg in &cache.jvm_arg_templates {
        let sub = substitute_vars(arg, &vars);
        if sub == "-cp" || sub == "-classpath" {
            has_cp = true;
        }
        cmd_args.push(sub);
    }
    if !has_cp {
        cmd_args.push("-cp".to_string());
        cmd_args.push(cache.classpath.clone());
    }

    cmd_args.push(cache.main_class.clone());

    let raw_game_args: Vec<String> = cache
        .game_arg_templates
        .iter()
        .map(|arg| substitute_vars(arg, &vars))
        .collect();
    cmd_args.extend(sanitize_game_args(raw_game_args, is_offline));

    if matches!(loader_kind, LoaderKind::Forge | LoaderKind::NeoForge) {
        if let Some(dir) = resolved_profile_mods_dir.as_deref() {
            let active_jars = collect_active_mod_jars(dir);
            if !active_jars.is_empty() {
                let joined = active_jars
                    .into_iter()
                    .map(|p| p.to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .join(",");
                cmd_args.push("--mods".to_string());
                cmd_args.push(joined);
            }
        }
    }

    let mut cmd = Command::new(&java_path);
    if java_major >= 9 {
        if write_args_file(&args_file_path, &cmd_args).is_ok() {
            if let Ok(meta_bytes) = serde_json::to_vec(&expected_meta) {
                let _ = fs::write(&args_meta_path, meta_bytes);
            }
            cmd.arg(format!("@{}", args_file_path.to_string_lossy()));
        } else {
            cmd.args(&cmd_args);
        }
    } else {
        cmd.args(&cmd_args);
    }

    spawn_and_monitor(
        cmd,
        &java_path,
        &effective_game_dir,
        display_instance_name,
        username,
        version_id,
        app_handle,
    )
}
