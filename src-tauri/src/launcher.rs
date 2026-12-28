use crate::downloader::{current_os_name, is_rule_allowed, maven_coord_to_path};
use serde_json::Value;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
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

const SHARED_DIRS: &[&str] = &["saves", "resourcepacks", "shaderpacks", "screenshots"];
const SHARED_FILES: &[&str] = &["options.txt", "servers.dat"];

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

fn create_dir_link(link_path: &Path, target_path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let output = std::process::Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &link_path.to_string_lossy(),
                &target_path.to_string_lossy(),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| {
                format!(
                    "Ошибка создания Junction {:?} -> {:?}: {}",
                    link_path, target_path, e
                )
            })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(format!(
                "Команда mklink /J завершилась с ошибкой: {} {}",
                stdout.trim(),
                stderr.trim()
            ));
        }
        Ok(())
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target_path, link_path).map_err(|e| {
            format!(
                "Ошибка создания symlink {:?} -> {:?}: {}",
                link_path, target_path, e
            )
        })
    }
}

fn move_dir_contents_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Ошибка создания папки {:?}: {}", dst, e))?;
    let entries = fs::read_dir(src).map_err(|e| format!("Ошибка чтения папки {:?}: {}", src, e))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Ошибка чтения элемента {:?}: {}", src, e))?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() && !is_link_or_junction(&from) {
            if to.is_dir() {
                move_dir_contents_recursive(&from, &to)?;
                let _ = fs::remove_dir(&from);
            } else if !to.exists() {
                if fs::rename(&from, &to).is_err() {
                    move_dir_contents_recursive(&from, &to)?;
                    let _ = fs::remove_dir_all(&from);
                }
            }
        } else if !to.exists() && fs::rename(&from, &to).is_err() {
            fs::copy(&from, &to)
                .map_err(|e| format!("Ошибка копирования {:?} -> {:?}: {}", from, to, e))?;
            let _ = fs::remove_file(&from);
        }
    }
    Ok(())
}

fn sync_shared_file(src: &Path, dst: &Path) -> Result<(), String> {
    let src_exists = src.is_file();
    let dst_exists = dst.is_file();

    if !src_exists && !dst_exists {
        return Ok(());
    }

    if !src_exists && dst_exists {
        if fs::hard_link(dst, src).is_err() {
            fs::copy(dst, src)
                .map_err(|e| format!("Ошибка переноса {:?} -> {:?}: {}", dst, src, e))?;
        }
        return Ok(());
    }

    if src_exists && !dst_exists {
        if fs::hard_link(src, dst).is_err() {
            fs::copy(src, dst)
                .map_err(|e| format!("Ошибка копирования {:?} -> {:?}: {}", src, dst, e))?;
        }
        return Ok(());
    }

    // Both exist: keep the newer one in sync across game_dir and instance_dir
    let src_mod = fs::metadata(src).and_then(|m| m.modified()).ok();
    let dst_mod = fs::metadata(dst).and_then(|m| m.modified()).ok();
    if let (Some(sm), Some(dm)) = (src_mod, dst_mod) {
        if dm > sm {
            let _ = fs::copy(dst, src);
        } else if sm > dm {
            let _ = fs::copy(src, dst);
        }
    }
    Ok(())
}

fn sync_shared_instance_data(game_dir: &Path, instance_dir: &Path) -> Result<(), String> {
    let same_dir = match (fs::canonicalize(game_dir), fs::canonicalize(instance_dir)) {
        (Ok(a), Ok(b)) => a == b,
        _ => game_dir == instance_dir,
    };
    if same_dir {
        return Ok(());
    }

    for folder in SHARED_DIRS {
        let target_dir = game_dir.join(folder);
        let link_path = instance_dir.join(folder);

        fs::create_dir_all(&target_dir)
            .map_err(|e| format!("Ошибка создания общей папки {:?}: {}", target_dir, e))?;

        if is_link_or_junction(&link_path) {
            continue;
        }

        if link_path.exists() {
            if link_path.is_dir() {
                move_dir_contents_recursive(&link_path, &target_dir)?;
                fs::remove_dir_all(&link_path)
                    .map_err(|e| format!("Ошибка удаления старой папки {:?}: {}", link_path, e))?;
            } else {
                continue;
            }
        }

        create_dir_link(&link_path, &target_dir)?;
    }

    for file_name in SHARED_FILES {
        let src = game_dir.join(file_name);
        let dst = instance_dir.join(file_name);
        sync_shared_file(&src, &dst)?;
    }

    Ok(())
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
            let mut entry = archive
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
            io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("Ошибка распаковки {:?}: {}", out_path, e))?;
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

fn sanitize_game_args(raw_args: Vec<String>) -> Vec<String> {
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
    "-XX:+ParallelRefProcEnabled",
    "-XX:MaxGCPauseMillis=200",
    "-XX:+UnlockExperimentalVMOptions",
    "-XX:+DisableExplicitGC",
    "-XX:G1NewSizePercent=30",
    "-XX:G1MaxNewSizePercent=40",
    "-XX:G1HeapRegionSize=8M",
    "-XX:G1ReservePercent=20",
    "-XX:InitiatingHeapOccupancyPercent=15",
];

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn launch_minecraft(
    java_path: String,
    version_id: String,
    game_dir: String,
    instance_dir: Option<String>,
    username: String,
    uuid: String,
    access_token: String,
    ram_mb: u32,
    app_handle: AppHandle,
) -> Result<(), String> {
    let game_path = PathBuf::from(&game_dir);
    let effective_game_dir = match instance_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(dir) => {
            let path = PathBuf::from(dir);
            fs::create_dir_all(&path)
                .map_err(|e| format!("Ошибка создания папки сборки {:?}: {}", path, e))?;
            sync_shared_instance_data(&game_path, &path)?;
            path
        }
        None => game_path.clone(),
    };

    let mut visited = HashSet::new();
    let profile = load_and_merge_profile(&version_id, &game_path, &mut visited)?;

    let natives_dir = game_path.join("versions").join(&version_id).join("natives");
    extract_natives(&profile.libraries, &game_path, &natives_dir)?;

    let classpath = build_classpath(&profile.libraries, &game_path, &profile.jar_path);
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
        ("${assets_index_name}", &profile.assets_index_name),
        ("${auth_uuid}", &uuid),
        ("${auth_access_token}", &access_token),
        ("${user_type}", "msa"),
        ("${version_type}", &profile.version_type),
        ("${natives_directory}", &natives_str),
        ("${launcher_name}", "LVLauncher"),
        ("${launcher_version}", "0.1.0"),
        ("${classpath}", &classpath),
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

    let expanded_jvm = expand_argument_values(&profile.jvm_args);
    let java_major = detect_java_major_from_release(&java_path).unwrap_or(0);
    let has_gc_flag = expanded_jvm.iter().any(|a| {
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

    let mut has_cp = false;
    for arg in expanded_jvm {
        let sub = substitute_vars(&arg, &vars);
        if sub == "-cp" || sub == "-classpath" {
            has_cp = true;
        }
        cmd_args.push(sub);
    }
    if !has_cp {
        cmd_args.push("-cp".to_string());
        cmd_args.push(classpath.clone());
    }

    cmd_args.push(profile.main_class);

    let mut raw_game_args: Vec<String> = Vec::new();
    if !profile.game_args.is_empty() {
        for arg in expand_argument_values(&profile.game_args) {
            raw_game_args.push(substitute_vars(&arg, &vars));
        }
    } else if let Some(legacy) = profile.legacy_minecraft_args {
        for arg in legacy.split_whitespace() {
            raw_game_args.push(substitute_vars(arg, &vars));
        }
    }
    cmd_args.extend(sanitize_game_args(raw_game_args));

    let mut cmd = Command::new(&java_path);
    cmd.args(&cmd_args)
        .current_dir(&effective_game_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Ошибка запуска Java ({}): {}", java_path, e))?;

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

    // Keep waiting in background so zombie processes are reaped
    let handle = app_handle.clone();
    tokio::spawn(async move {
        if let Ok(status) = child.wait().await {
            let _ = handle.emit(
                "game-log",
                format!("[LVLauncher] Minecraft exited with status: {}", status),
            );
        }
    });

    Ok(())
}
