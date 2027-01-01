import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { appDataDir, join } from "@tauri-apps/api/path";
import { getCurrentWindow } from "@tauri-apps/api/window";

export interface MinecraftVersion {
  id: string;
  type_: string;
  release_time: string;
  url: string;
}

export interface LoaderInfo {
  id: string;
  loader: string;
  minecraft_version: string;
  url: string;
  timestamp: string;
}

export interface DownloadProgress {
  stage: string;
  file: string;
  current: number;
  total: number;
  percent: number;
}

export interface JavaInfo {
  path: string;
  version: string;
  major_version: number;
}

export interface ModInfo {
  file_name: string;
  name: string;
  version: string;
  description: string;
  enabled: boolean;
  loader: string;
  compatible_mc_version: string;
  is_compatible: boolean;
}

export interface ModrinthProject {
  project_id: string;
  slug: string;
  title: string;
  description: string;
  author: string;
  downloads: number;
  follows: number;
  icon_url: string | null;
  categories: string[];
  versions: string[];
  date_modified: string;
}

export interface ModrinthGalleryImage {
  url: string;
  raw_url?: string | null;
  featured: boolean;
  title?: string | null;
  description?: string | null;
  created?: string | null;
  ordering?: number;
}

export interface ModrinthProjectDetail {
  id: string;
  slug: string;
  title: string;
  description: string;
  body: string;
  downloads: number;
  followers: number;
  icon_url: string | null;
  categories: string[];
  game_versions: string[];
  loaders: string[];
  project_type: string;
  gallery?: ModrinthGalleryImage[];
}

export interface ModrinthVersionFileInfo {
  filename: string;
  primary: boolean;
  size: number;
}

export interface ModrinthVersionInfo {
  id: string;
  name: string;
  version_number: string;
  changelog: string | null;
  date_published: string;
  game_versions: string[];
  loaders: string[];
  files?: ModrinthVersionFileInfo[];
}

export interface ModpackInstallResult {
  instance: InstanceProfile;
  installed_files: string[];
}

export interface InstalledCatalogState {
  mods_files: string[];
  shaderpack_files: string[];
  resourcepack_files: string[];
  datapack_files: string[];
  tracked_projects: Record<string, string[]>;
}

export interface InstanceProfile {
  id: string;
  name: string;
  icon: string;
  mc_version: string;
  loader: string;
  loader_version: string;
}

export interface Account {
  username: string;
  uuid: string;
  access_token: string;
  refresh_token: string | null;
  account_type: string;
}

export interface LauncherConfig {
  ram_mb: number;
  java_path: string;
  game_dir: string;
  selected_version: string;
  selected_loader: string;
  accounts: Account[];
  active_account_uuid: string | null;
  close_on_launch: boolean;
  instances?: InstanceProfile[];
  active_instance_id?: string | null;
  theme?: "dark" | "light";
  accent_color?: string;
  snowfall?: boolean;
}

export const DEFAULT_MS_CLIENT_ID = "00000000402b5328";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function getDefaultGameDir(): Promise<string> {
  if (!isTauriRuntime()) {
    return "C:\\Users\\Player\\AppData\\Roaming\\.lvlauncher\\minecraft";
  }
  try {
    return await invoke<string>("get_default_game_dir");
  } catch {
    const base = await appDataDir();
    return join(base, ".lvlauncher", "minecraft");
  }
}

export async function getProfilesDir(gameDir?: string): Promise<string> {
  if (!isTauriRuntime()) {
    const base =
      gameDir?.trim() || "C:\\Users\\Player\\AppData\\Roaming\\.lvlauncher\\minecraft";
    return join(base, "profiles");
  }
  try {
    return await invoke<string>("get_profiles_dir", {
      gameDir: gameDir?.trim() || null,
    });
  } catch {
    const base = gameDir?.trim() || (await getDefaultGameDir());
    return join(base, "profiles");
  }
}

export async function ensureProfileModsDir(
  gameDir: string,
  instanceId: string
): Promise<string> {
  if (!isTauriRuntime()) {
    return join(gameDir, "profiles", instanceId, "mods");
  }
  return invoke<string>("ensure_profile_mods_dir", { gameDir, instanceId });
}

// Versions & Loader listings
export async function getMinecraftVersions(): Promise<MinecraftVersion[]> {
  return invoke<MinecraftVersion[]>("get_minecraft_versions");
}

export async function getLoaderVersions(
  loader: string,
  mcVersion: string
): Promise<LoaderInfo[]> {
  return invoke<LoaderInfo[]>("get_loader_versions", { loader, mcVersion });
}

export async function getInstalledVersions(
  gameDir: string
): Promise<string[]> {
  return invoke<string[]>("get_installed_versions", { gameDir });
}

// Downloader & Loaders
export async function downloadMinecraftVersion(
  versionId: string,
  gameDir: string,
  forceRepair = false
): Promise<void> {
  return invoke<void>("download_minecraft_version", {
    versionId,
    gameDir,
    forceRepair,
  });
}

export async function installLoader(
  loader: string,
  mcVersion: string,
  loaderVersion: string,
  gameDir: string,
  forceRepair = false
): Promise<void> {
  return invoke<void>("install_loader", {
    loader,
    mcVersion,
    loaderVersion,
    gameDir,
    forceRepair,
  });
}

// Java & Launch
export async function findJavaInstallations(): Promise<JavaInfo[]> {
  return invoke<JavaInfo[]>("find_java_installations");
}

export interface RunningGameInstance {
  pid: number;
  seq: number;
  instance_name: string;
  username: string;
  version_id: string;
}

export async function launchMinecraft(params: {
  javaPath: string;
  versionId: string;
  gameDir: string;
  instanceDir?: string | null;
  instanceId?: string | null;
  instanceName?: string | null;
  username: string;
  uuid: string;
  accessToken: string;
  accountType?: string | null;
  ramMb: number;
}): Promise<void> {
  return invoke<void>("launch_minecraft", {
    ...params,
    instanceDir: params.instanceDir?.trim() ? params.instanceDir.trim() : null,
    instanceId: params.instanceId?.trim() ? params.instanceId.trim() : null,
    instanceName: params.instanceName?.trim() ? params.instanceName.trim() : null,
    accountType: params.accountType?.trim() ? params.accountType.trim() : null,
  });
}

export async function getRunningMinecraft(): Promise<RunningGameInstance[]> {
  return invoke<RunningGameInstance[]>("get_running_minecraft");
}

export async function killRunningMinecraft(pid?: number | null): Promise<number> {
  return invoke<number>("kill_running_minecraft", {
    pid: pid ?? null,
  });
}

// Local Mods Manager
export async function getInstalledMods(
  gameDir: string,
  currentMcVersion: string,
  currentLoader: string
): Promise<ModInfo[]> {
  return invoke<ModInfo[]>("get_installed_mods", {
    gameDir,
    currentMcVersion,
    currentLoader,
  });
}

export async function toggleMod(
  gameDir: string,
  fileName: string
): Promise<boolean> {
  return invoke<boolean>("toggle_mod", { gameDir, fileName });
}

export async function deleteMod(
  gameDir: string,
  fileName: string
): Promise<void> {
  return invoke<void>("delete_mod", { gameDir, fileName });
}

export async function installLocalMod(
  gameDir: string,
  sourcePath: string
): Promise<string> {
  return invoke<string>("install_local_mod", { gameDir, sourcePath });
}

export async function migrateLegacyInstances(
  baseDir: string
): Promise<void> {
  return invoke<void>("migrate_legacy_instances", { baseDir });
}

// Modrinth API
export async function searchModrinthMods(params: {
  query: string;
  mcVersion: string;
  loader: string;
  sort: string;
  limit: number;
  offset: number;
  projectType?: string;
}): Promise<ModrinthProject[]> {
  return invoke<ModrinthProject[]>("search_modrinth_mods", params);
}

export async function getModrinthProject(
  projectId: string
): Promise<ModrinthProjectDetail> {
  return invoke<ModrinthProjectDetail>("get_modrinth_project", { projectId });
}

export async function getModrinthVersions(
  projectId: string,
  mcVersion: string,
  loader: string,
  projectType?: string
): Promise<ModrinthVersionInfo[]> {
  return invoke<ModrinthVersionInfo[]>("get_modrinth_versions", {
    projectId,
    mcVersion,
    loader,
    projectType: projectType ?? null,
  });
}

export async function installModrinthMod(params: {
  projectId: string;
  mcVersion: string;
  loader: string;
  gameDir: string;
  projectType?: string;
  versionId?: string | null;
  instanceId?: string | null;
  worldName?: string | null;
}): Promise<string[]> {
  return invoke<string[]>("install_modrinth_mod", {
    ...params,
    versionId: params.versionId ?? null,
    instanceId: params.instanceId ?? null,
    worldName: params.worldName ?? null,
  });
}

export async function installModrinthModpack(params: {
  projectId: string;
  versionId?: string | null;
  mcVersion: string;
  gameDir: string;
}): Promise<ModpackInstallResult> {
  return invoke<ModpackInstallResult>("install_modrinth_modpack", {
    projectId: params.projectId,
    versionId: params.versionId ?? null,
    mcVersion: params.mcVersion,
    gameDir: params.gameDir,
  });
}

export async function getMinecraftWorlds(gameDir: string): Promise<string[]> {
  return invoke<string[]>("get_minecraft_worlds", { gameDir });
}

export async function getInstalledCatalogState(
  gameDir: string,
  instanceId: string
): Promise<InstalledCatalogState> {
  return invoke<InstalledCatalogState>("get_installed_catalog_state", {
    gameDir,
    instanceId,
  });
}

// Config
export async function loadConfig(): Promise<LauncherConfig> {
  return invoke<LauncherConfig>("load_config");
}

export async function saveConfig(config: LauncherConfig): Promise<void> {
  return invoke<void>("save_config", { config });
}

// Auth
export async function addOfflineAccount(username: string): Promise<Account> {
  return invoke<Account>("add_offline_account", { username });
}

export async function startMicrosoftOauth(
  clientId?: string | null
): Promise<Account> {
  return invoke<Account>("start_microsoft_oauth", {
    clientId: clientId?.trim() ? clientId.trim() : null,
  });
}

export async function openMicrosoftOAuthBrowser(
  clientId?: string | null
): Promise<void> {
  return invoke<void>("open_microsoft_oauth_browser", {
    clientId: clientId?.trim() ? clientId.trim() : null,
  });
}

export async function completeMicrosoftOauth(
  code: string,
  clientId?: string | null
): Promise<Account> {
  return invoke<Account>("complete_microsoft_oauth", {
    code,
    clientId: clientId?.trim() ? clientId.trim() : null,
  });
}

export async function refreshMicrosoftAccount(
  uuid: string,
  clientId?: string | null
): Promise<Account> {
  return invoke<Account>("refresh_microsoft_account", {
    uuid,
    clientId: clientId?.trim() ? clientId.trim() : null,
  });
}

export async function removeAccount(uuid: string): Promise<LauncherConfig> {
  return invoke<LauncherConfig>("remove_account", { uuid });
}

export async function setActiveAccount(uuid: string): Promise<LauncherConfig> {
  return invoke<LauncherConfig>("set_active_account", { uuid });
}

// Events
export function onDownloadProgress(
  handler: (progress: DownloadProgress) => void
): Promise<UnlistenFn> {
  return listen<DownloadProgress>("download-progress", (event) => {
    handler(event.payload);
  });
}

export function onGameLog(
  handler: (line: string) => void
): Promise<UnlistenFn> {
  return listen<string>("game-log", (event) => {
    handler(event.payload);
  });
}

export function onGameInstancesChanged(
  handler: (instances: RunningGameInstance[]) => void
): Promise<UnlistenFn> {
  return listen<RunningGameInstance[]>("game-instances-changed", (event) => {
    handler(event.payload);
  });
}

// Window helpers
export async function minimizeLauncherWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await getCurrentWindow().minimize();
  } catch {
    // ignore outside desktop runtime
  }
}

export async function toggleMaximizeLauncherWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await getCurrentWindow().toggleMaximize();
  } catch {
    // ignore outside desktop runtime
  }
}

export async function closeLauncherWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await getCurrentWindow().close();
  } catch {
    // ignore outside desktop runtime
  }
}

// Native Windows Explorer & File Dialogs
export async function openGameFolder(path: string): Promise<void> {
  return invoke<void>("open_game_folder", { path });
}

export async function pickFolder(defaultPath?: string): Promise<string | null> {
  return invoke<string | null>("pick_folder", {
    defaultPath: defaultPath ?? null,
  });
}

export async function pickJavaFile(defaultPath?: string): Promise<string | null> {
  return invoke<string | null>("pick_java_file", {
    defaultPath: defaultPath ?? null,
  });
}

export async function pickModFiles(): Promise<string[]> {
  return invoke<string[]>("pick_mod_files");
}

