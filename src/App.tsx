import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { CSSProperties, FormEvent, ReactNode } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { check, type DownloadEvent, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  addOfflineAccount,
  closeLauncherWindow,
  deleteMod,
  downloadMinecraftVersion,
  findJavaInstallations,
  ensureProfileModsDir,
  getDefaultGameDir,
  getInstalledCatalogState,
  getInstalledMods,
  getInstalledVersions,
  getLoaderVersions,
  getMinecraftVersions,
  getMinecraftWorlds,
  getModrinthProject,
  getModrinthVersions,
  getProfilesDir,
  getRunningMinecraft,
  installLoader,
  installLocalMod,
  installModrinthMod,
  installModrinthModpack,
  isTauriRuntime,
  killRunningMinecraft,
  launchMinecraft,
  loadConfig,
  migrateLegacyInstances,
  minimizeLauncherWindow,
  onDownloadProgress,
  onGameInstancesChanged,
  onGameLog,
  openGameFolder,
  pickFolder,
  pickJavaFile,
  pickModFiles,
  refreshMicrosoftAccount,
  removeAccount,
  saveConfig,
  searchModrinthMods,
  setActiveAccount,
  startMicrosoftOauth,
  toggleMaximizeLauncherWindow,
  toggleMod as toggleModApi,
  type Account as BackendAccount,
  type DownloadProgress,
  type InstalledCatalogState,
  type InstanceProfile,
  type JavaInfo,
  type LauncherConfig,
  type MinecraftVersion,
  type ModInfo,
  type ModrinthProject,
  type ModrinthProjectDetail,
  type ModrinthVersionInfo,
  type RunningGameInstance,
} from "./api/tauri";
import { AccentLogo } from "./components/AccentLogo";
import { ColorPicker } from "./components/ColorPicker";
import { ModMarkdown } from "./components/ModMarkdown";
import { PlayerAvatar } from "./components/PlayerAvatar";

const glyphs = {
  cube: "m12 2.8 8 4.6v9.2l-8 4.6-8-4.6V7.4z M4 7.4 12 12l8-4.6 M12 12v9.2",
  compass: "M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0z M15.7 8.3 13.8 13.8l-5.5 1.9 1.9-5.5z",
  layers: "m12 3 9 5-9 5-9-5z M3 12l9 5 9-5 M3 16l9 5 9-5",
  gear: "M10 3h4l.5 2.4 2 .9 2.1-1.2 2.3 2.3-1.2 2.1.9 2L23 12v3l-2.4.5-.9 2 1.2 2.1-2.3 2.3-2.1-1.2-2 .9L14 24h-4l-.5-2.4-2-.9-2.1 1.2-2.3-2.3 1.2-2.1-.9-2L1 15v-3l2.4-.5.9-2-1.2-2.1 2.3-2.3 2.1 1.2 2-.9z",
  folder: "M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  minus: "M5 12h14", x: "m6 6 12 12M18 6 6 18", down: "m6 9 6 6 6-6",
  arrow: "M4 12h15m-6-6 6 6-6 6", check: "m5 12 4 4L19 6",
  search: "M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0Zm-2 5 6 6",
  plus: "M12 5v14M5 12h14", trash: "M4 7h16m-10 3v7m4-7v7M6 7l1 13h10l1-13M9 7V4h6v3",
  upload: "M12 16V4m-5 5 5-5 5 5M4 15v5h16v-5",
  chip: "M6 6h12v12H6z M9 9h6v6H9z M9 3v3m6-3v3M9 18v3m6-3v3M3 9h3m-3 6h3m12-6h3m-3 6h3",
  bolt: "m13 2-8 12h6l-1 8 9-12h-6z", user: "M16 8a4 4 0 1 1-8 0 4 4 0 0 1 8 0ZM4 21v-2a5 5 0 0 1 5-5h6a5 5 0 0 1 5 5v2",
  copy: "M8 8h12v12H8z M16 4H4v12",
  download: "M12 4v12m-5-5 5 5 5-5M4 17v3h16v-3",
  external: "M13 5h6v6m0-6-9 9m7-1v6H5V7h6",
  back: "M20 12H4m7-7-7 7 7 7",
  chevron: "m9 6 6 6-6 6",
  star: "m12 3 2.8 5.7 6.2.9-4.5 4.4 1.1 6.2-5.6-2.9-5.6 2.9 1.1-6.2L3 9.6l6.2-.9z",
  terminal: "m4 6 6 6-6 6m9 0h7",
  edit: "M12 20h9M16.5 3.5a2.12 2.12 0 1 1 3 3L7 19l-4 1 1-4Z",
  image: "M4 5h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1Zm4.5 4.5a1.5 1.5 0 1 0 0 .01M21 15l-5-5-6 6-3-3-4 4",
  telegram: "M21.5 4.5 2.5 11.8c-.8.3-.8 1.4 0 1.7l4.6 1.6 1.8 5.4c.2.7 1.1.9 1.6.4l2.7-2.6 4.7 3.4c.6.4 1.5.1 1.7-.6l3-15.4c.2-.9-.7-1.6-1.5-1.2ZM8.8 14.3l9.2-5.8-7.4 7.1-.3 3.2-1.5-4.5Z",
};
type IconName = keyof typeof glyphs | "play";
function Icon({ name, size = 16, filled = false }: { name: IconName; size?: number; filled?: boolean }) {
  return <svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24" fill={filled ? "currentColor" : "none"} stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round" className="shrink-0">
    {name === "play" ? <path d="M8 5.5a.8.8 0 0 0-1.2.7v11.6a.8.8 0 0 0 1.2.7l10-5.8a.8.8 0 0 0 0-1.4Z" fill="currentColor" stroke="none"/> : name === "gear" ? <g transform="translate(2.2 .6) scale(.82)"><path d={glyphs.gear}/><circle cx="12" cy="13.5" r="4"/></g> : <path d={glyphs[name]}/>}
  </svg>;
}

const loaders = ["Vanilla", "Fabric", "Forge", "NeoForge", "Quilt", "OptiFine"] as const;
type Loader = typeof loaders[number];
const instanceIcons: IconName[] = ["cube", "bolt", "layers", "compass", "star", "gear"];
const contentCategories = [
  { id: "mod", label: "Моды" },
  { id: "resourcepack", label: "Ресурспаки" },
  { id: "datapack", label: "Датапаки" },
  { id: "shader", label: "Шейдеры" },
  { id: "modpack", label: "Сборки" },
] as const;
type ContentCategory = (typeof contentCategories)[number]["id"];
const sortOptions = ["По популярности", "По скачиваниям", "По дате обновления", "По дате создания"] as const;
const sortToIndex: Record<(typeof sortOptions)[number], string> = {
  "По популярности": "relevance",
  "По скачиваниям": "downloads",
  "По дате обновления": "updated",
  "По дате создания": "newest",
};

type Screen = "home" | "mods" | "catalog" | "settings";
type ModalName = "delete" | "delete-bulk" | "console" | "pack" | "delete-pack" | "install-mod";
type UpdateUiStatus = "idle" | "checking" | "current" | "available" | "downloading" | "ready" | "error";

const surface = "rounded-xl border border-edge bg-panel";
const control = "inline-flex min-h-[38px] items-center justify-center gap-2 rounded-[9px] border border-edge bg-carbon px-3 text-sm font-medium hover:bg-hover disabled:cursor-default disabled:text-muted";
const compactControl = "inline-flex h-8 items-center justify-center gap-2 rounded-[9px] border border-edge bg-carbon px-2.5 text-sm font-medium hover:bg-hover disabled:text-muted";
const iconButton = "grid size-11 shrink-0 place-items-center rounded-[9px] text-muted hover:bg-hover hover:text-ink";
const inputClass = "h-[38px] min-w-0 w-full rounded-[9px] border border-edge bg-carbon px-3 text-sm text-ink placeholder:text-muted";
const tag = "inline-flex shrink-0 items-center whitespace-nowrap rounded-lg bg-hover px-2 py-1 text-xs font-medium text-muted";
const primary = "inline-flex min-h-11 items-center justify-center gap-2 rounded-[10px] bg-accent px-4 text-sm font-bold text-on-accent hover:underline disabled:opacity-50";
const selectedClass = "bg-accent/14 text-warm";
const workspace = "p-4";
const popoverSurface = "absolute bottom-full z-30 mb-2 flex flex-col rounded-xl border border-popover-edge bg-popover p-2 text-ink shadow-[0_8px_24px_#00000040] animate-[popover-up_150ms_ease-out]";
const accents = [
  ["Янтарный", "#D96B27"], ["Изумрудный", "#28B986"], ["Небесный", "#38A9E5"], ["Фиолетовый", "#9B79E9"], ["Малиновый", "#DF5275"],
] as const;
const fallbackReleases = ["1.21.4", "1.21.3", "1.21.1", "1.20.6", "1.20.4", "1.20.1", "1.19.4", "1.18.2"];
const STORAGE_THEME_KEY = "lvlauncher.theme";
const STORAGE_ACCENT_KEY = "lvlauncher.accent";
const STORAGE_SNOW_KEY = "lvlauncher.snowfall";
const STORAGE_MC_VERSIONS_KEY = "lvlauncher.mc_versions_cache";
const STORAGE_CATALOG_CACHE_KEY = "lvlauncher.catalog_cache_v1";
const LAUNCH_MIN_HOLD_MS = 2500;
const CATALOG_CACHE_MAX_ENTRIES = 30;
const catalogMemoryCache = new Map<string, { items: ModrinthProject[]; ts: number }>();

function makeCatalogCacheKey(type: ContentCategory, query: string, sortIndex: string, offset = 0): string {
  return `${type}:${query.trim().toLowerCase()}:${sortIndex}:${offset}`;
}

function hydrateCatalogCacheFromStorage() {
  if (catalogMemoryCache.size > 0) return;
  try {
    const raw = localStorage.getItem(STORAGE_CATALOG_CACHE_KEY);
    if (!raw) return;
    const parsed = JSON.parse(raw) as Record<string, { items: ModrinthProject[]; ts: number }>;
    if (!parsed || typeof parsed !== "object") return;
    for (const [k, v] of Object.entries(parsed)) {
      if (v && Array.isArray(v.items) && typeof v.ts === "number") {
        catalogMemoryCache.set(k, v);
      }
    }
  } catch {
    // ignore storage errors
  }
}

function readCatalogCache(key: string): ModrinthProject[] | null {
  hydrateCatalogCacheFromStorage();
  const entry = catalogMemoryCache.get(key);
  return entry ? entry.items : null;
}

function writeCatalogCache(key: string, items: ModrinthProject[]) {
  hydrateCatalogCacheFromStorage();
  catalogMemoryCache.set(key, { items, ts: Date.now() });
  if (catalogMemoryCache.size > CATALOG_CACHE_MAX_ENTRIES) {
    const sorted = [...catalogMemoryCache.entries()].sort((a, b) => a[1].ts - b[1].ts);
    for (let i = 0; i < sorted.length - CATALOG_CACHE_MAX_ENTRIES; i++) {
      catalogMemoryCache.delete(sorted[i][0]);
    }
  }
  try {
    const obj: Record<string, { items: ModrinthProject[]; ts: number }> = {};
    for (const [k, v] of catalogMemoryCache.entries()) {
      obj[k] = v;
    }
    localStorage.setItem(STORAGE_CATALOG_CACHE_KEY, JSON.stringify(obj));
  } catch {
    // ignore storage quota errors
  }
}

function installButtonLabel(type: ContentCategory): string {
  switch (type) {
    case "shader": return "Установить шейдер";
    case "resourcepack": return "Установить ресурспак";
    case "datapack": return "Установить датапак";
    case "modpack": return "Установить сборку";
    default: return "Установить";
  }
}

function unsupportedVersionLabel(type: ContentCategory): string {
  switch (type) {
    case "shader": return "Шейдер не поддерживает текущую версию игры";
    case "resourcepack": return "Ресурспак не поддерживает текущую версию игры";
    case "datapack": return "Датапак не поддерживает текущую версию игры";
    case "modpack": return "Сборка не поддерживает текущую версию игры";
    default: return "Мод не поддерживает текущую версию игры";
  }
}

function targetFolderHint(type: ContentCategory, instanceId: string, worldName?: string): string {
  switch (type) {
    case "shader": return "shaderpacks/";
    case "resourcepack": return "resourcepacks/";
    case "datapack": return worldName ? `saves/${worldName}/datapacks/` : "datapacks/";
    case "modpack": return "Новый профиль из .mrpack";
    default: return `profiles/${instanceId}/mods/`;
  }
}

function normalizeMatchToken(value: string): string {
  return value.toLowerCase().replace(/[^a-z0-9а-яё]+/gi, "");
}

function checkProjectInstalledInState(
  project: ModrinthProject,
  type: ContentCategory,
  state: InstalledCatalogState,
  versions?: ModrinthVersionInfo[]
): boolean {
  const trackedKey = `${type}:${project.project_id}`;
  if ((state.tracked_projects[trackedKey]?.length ?? 0) > 0) {
    return true;
  }
  const files =
    type === "mod" ? state.mods_files
      : type === "shader" ? state.shaderpack_files
        : type === "resourcepack" ? state.resourcepack_files
          : type === "datapack" ? state.datapack_files
            : [];
  if (files.length === 0) return false;
  const normalizedFiles = files.map(f => f.toLowerCase().replace(/\.disabled$/, ""));
  if (versions && versions.length > 0) {
    for (const v of versions) {
      if (!v.files) continue;
      for (const vf of v.files) {
        if (normalizedFiles.includes(vf.filename.toLowerCase())) {
          return true;
        }
      }
    }
  }
  const slugTok = normalizeMatchToken(project.slug);
  const titleTok = normalizeMatchToken(project.title);
  if (slugTok.length >= 4 || titleTok.length >= 4) {
    return normalizedFiles.some(f => {
      const base = normalizeMatchToken(f.replace(/\.(jar|zip|mrpack)$/i, ""));
      return (slugTok.length >= 4 && base.includes(slugTok)) || (titleTok.length >= 4 && base.includes(titleTok));
    });
  }
  return false;
}

const EMPTY_CATALOG_INSTALLED: InstalledCatalogState = {
  mods_files: [],
  shaderpack_files: [],
  resourcepack_files: [],
  datapack_files: [],
  tracked_projects: {},
};

function readCachedMcVersions(): MinecraftVersion[] {
  try {
    const raw = localStorage.getItem(STORAGE_MC_VERSIONS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

function readInitialTheme(): "dark" | "light" {
  try {
    return localStorage.getItem(STORAGE_THEME_KEY) === "light" ? "light" : "dark";
  } catch {
    return "dark";
  }
}

function readInitialAccent(): string {
  try {
    const saved = localStorage.getItem(STORAGE_ACCENT_KEY);
    if (saved && /^#[0-9a-f]{6}$/i.test(saved)) return saved.toUpperCase();
  } catch {
    // ignore storage errors
  }
  return accents[0][1];
}

function readInitialSnow(): boolean {
  try {
    const saved = localStorage.getItem(STORAGE_SNOW_KEY);
    if (saved === "false") return false;
  } catch {
    // ignore storage errors
  }
  return true;
}

function accentTokens(hex: string, light: boolean): CSSProperties {
  const rgb = hex.match(/\w{2}/g)!.map(part => parseInt(part, 16));
  const luminance = (color: number[]) => color.map(v => {
    const c = v / 255;
    return c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4;
  }).reduce((sum, c, i) => sum + c * [.2126, .7152, .0722][i], 0);
  const contrast = (a: number, b: number) => (Math.max(a, b) + .05) / (Math.min(a, b) + .05);
  const backgrounds = (light ? [246, 255, 231] : [9, 17, 24, 34]).flatMap(base => [
    luminance([base, base, base]), luminance(rgb.map(v => .14 * v + .86 * base)),
  ]);
  const tone = light ? 0 : 255;
  let text = rgb;
  for (let mix = 0; mix <= 1; mix += .04) {
    text = rgb.map(v => Math.round(v * (1 - mix) + tone * mix));
    if (backgrounds.every(bg => contrast(bg, luminance(text)) >= 4.6)) break;
  }
  return { "--color-accent": hex, "--color-warm": !light && hex === "#D96B27" ? "#EB894E" : `rgb(${text.join(" ")})`, "--color-on-accent": luminance(rgb) >= .179 ? "#000" : "#fff" } as CSSProperties;
}

function formatDownloads(num: number): string {
  if (num >= 1_000_000) return `${(num / 1_000_000).toFixed(1).replace(".", ",")} млн`;
  if (num >= 1_000) return `${(num / 1_000).toFixed(1).replace(".", ",")} тыс.`;
  return String(num);
}

function pickBestJava(list: JavaInfo[]): JavaInfo | undefined {
  return (
    list.find(j => j.major_version === 21) ??
    list.find(j => j.major_version === 17) ??
    list[0]
  );
}

function resolveLaunchVersionId(loader: Loader, mcVersion: string, loaderVersion: string): string {
  switch (loader) {
    case "Fabric": return `fabric-loader-${loaderVersion}-${mcVersion}`;
    case "Quilt": return `quilt-loader-${loaderVersion}-${mcVersion}`;
    case "Forge": return `${mcVersion}-forge-${loaderVersion}`;
    case "NeoForge": return `neoforge-${loaderVersion}`;
    case "OptiFine": return `${mcVersion}-OptiFine_${loaderVersion}`;
    default: return mcVersion;
  }
}

function findInstalledVersionId(
  loader: Loader,
  mcVersion: string,
  loaderVersion: string,
  installed: string[]
): string | null {
  if (loader === "Vanilla") {
    return installed.includes(mcVersion) ? mcVersion : null;
  }
  if (loaderVersion) {
    const exact = resolveLaunchVersionId(loader, mcVersion, loaderVersion);
    if (installed.includes(exact)) return exact;
  }
  const mcLow = mcVersion.toLowerCase();
  const loaderLow = loader.toLowerCase();
  return (
    installed.find(id => {
      const low = id.toLowerCase();
      return low.includes(mcLow) && low.includes(loaderLow);
    }) ?? null
  );
}

function joinPath(base: string, ...parts: string[]): string {
  const sep = base.includes("\\") ? "\\" : "/";
  const cleanBase = base.replace(/[\\/]+$/, "");
  return [cleanBase, ...parts].join(sep);
}

function createDefaultInstance(mcVersion = "1.21.4", loader: Loader = "Fabric"): InstanceProfile {
  return {
    id: "default",
    name: "Основная",
    icon: "cube",
    mc_version: mcVersion,
    loader: loader.toLowerCase(),
    loader_version: "",
  };
}

function Picker({ label, value, options, onChange, face, plain = false, alignEnd = false, compact = false, sortWidth = false }: { label: string; value: string; options: { value: string; label: string; sublabel?: string }[]; onChange: (v: string) => void; face?: ReactNode; plain?: boolean; alignEnd?: boolean; compact?: boolean; sortWidth?: boolean }) {
  const [open, setOpen] = useState(false);
  const base = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!open) return;
    const outside = (event: PointerEvent) => { if (!base.current?.contains(event.target as Node)) setOpen(false); };
    document.addEventListener("pointerdown", outside);
    return () => document.removeEventListener("pointerdown", outside);
  }, [open]);
  return <div ref={base} className="relative min-w-0" onBlur={(event) => { if (!event.currentTarget.contains(event.relatedTarget)) setOpen(false); }} onKeyDown={(event) => {
    if (event.key === "Escape" && open) { event.stopPropagation(); setOpen(false); trigger.current?.focus(); }
  }}>
    <button ref={trigger} type="button" aria-expanded={open} aria-label={`${label}: ${options.find(o => o.value === value)?.label ?? value}`} className={`${compact && (!face || alignEnd) ? compactControl : control} w-full justify-between text-left ${face && !alignEnd ? compact ? "h-[52px] px-3" : "h-16 px-3 py-2" : ""}`} onClick={() => setOpen(!open)}>{face ?? <span className="truncate">{plain ? "" : `${label}: `}{options.find(o => o.value === value)?.label ?? value}</span>}<span className="text-muted"><Icon name="down" size={14}/></span></button>
    {open && <div className={`${surface} absolute ${alignEnd ? "right-0" : "left-0"} top-full z-20 mt-1 max-h-56 min-w-full overflow-x-hidden overflow-y-auto p-1 shadow-[0_8px_24px_#00000060] ${sortWidth ? "w-[195px]" : "w-full"}`} aria-label={label || "Варианты"}>{options.map(option => <button type="button" key={option.value} aria-pressed={value === option.value} onClick={() => { onChange(option.value); setOpen(false); trigger.current?.focus(); }} className={`flex min-h-10 w-full items-center justify-between gap-2 whitespace-nowrap rounded-lg px-2.5 py-1.5 text-left text-sm hover:bg-hover ${value === option.value ? selectedClass : ""}`}><span className="min-w-0 flex-1"><span className={`block truncate ${option.sublabel ? "font-semibold leading-tight" : ""}`}>{option.label}</span>{option.sublabel && <span className="block truncate font-mono text-[11px] font-normal text-muted">{option.sublabel}</span>}</span>{value === option.value && <Icon name="check" size={13}/>}</button>)}</div>}
  </div>;
}

function Search({ value, onChange, placeholder }: { value: string; onChange: (v: string) => void; placeholder: string }) {
  return <label className="relative block min-w-0 flex-1"><span className="pointer-events-none absolute inset-y-0 left-3 flex items-center text-muted"><Icon name="search"/></span><input type="search" className={`${inputClass} h-8! pl-9`} aria-label={placeholder} placeholder={placeholder} value={value} onChange={e => onChange(e.target.value)}/></label>;
}

function Checkbox({ checked, onChange, label, description, text, small = false, disabled = false, compact = false }: { checked: boolean | "mixed"; onChange: () => void; label: string; description?: string; text?: string; small?: boolean; disabled?: boolean; compact?: boolean }) {
  return <button type="button" role="checkbox" aria-checked={checked} aria-label={label} aria-description={description} disabled={disabled} onClick={onChange} className={`inline-flex shrink-0 items-center gap-2 rounded-[9px] text-sm text-muted hover:text-ink disabled:opacity-55 ${compact ? "h-8" : "min-h-11"} ${text ? "px-1" : "justify-center w-11"}`}>
    <span className={`grid shrink-0 place-items-center rounded-[5px] border ${small ? "size-4" : "size-[18px]"} ${checked ? "border-accent bg-accent text-on-accent" : "border-slider bg-carbon"}`}>{checked && <Icon name={checked === "mixed" ? "minus" : "check"} size={13}/>}</span>{text}
  </button>;
}

function Switch({ checked, onChange, label }: { checked: boolean; onChange: () => void; label: string }) {
  return <button type="button" role="switch" aria-label={label} aria-checked={checked} onClick={onChange} className="grid size-11 shrink-0 place-items-center rounded-lg">
    <span className={`relative h-5 w-9 rounded-full border transition-colors ${checked ? "border-accent bg-accent" : "border-slider bg-hover"}`}><span className={`absolute top-0.5 size-3.5 rounded-full transition-[left] ${checked ? "left-[17px] bg-on-accent" : "left-0.5 bg-muted"}`}/></span>
  </button>;
}

function Modal({ title, close, children, consoleMode = false }: { title: string; close: () => void; children: ReactNode; consoleMode?: boolean }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const element = dialog.current;
    const previous = document.activeElement as HTMLElement | null;
    element?.showModal();
    element?.querySelector<HTMLElement>("[data-initial]")?.focus();
    return () => { element?.close(); previous?.focus(); };
  }, []);
  return <dialog ref={dialog} aria-labelledby="dialog-title" onCancel={e => { e.preventDefault(); close(); }} onClick={e => { if (e.target === e.currentTarget) { const r = e.currentTarget.getBoundingClientRect(); if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom) close(); } }} className={`${surface} fixed inset-0 m-auto max-h-[calc(100dvh-24px)] w-[calc(100%-32px)] ${consoleMode ? "max-w-[660px] bg-[#09090b]! text-[#f4f4f6]!" : "max-w-[440px]"} overflow-visible p-0 text-ink backdrop:bg-black/65`}>
    <div className={`flex h-full max-h-[calc(100dvh-26px)] flex-col rounded-[14px] p-4 ${consoleMode ? "scheme-dark" : ""}`}>
      <div className="mb-4 flex shrink-0 items-center justify-between gap-4"><h2 id="dialog-title" className="text-lg font-medium tracking-tight">{title}</h2><button className={iconButton} onClick={close} aria-label="Закрыть окно"><Icon name="x"/></button></div>
      {children}
    </div>
  </dialog>;
}

function CompatibilityBadge({ warning }: { warning: string }) {
  const [visible, setVisible] = useState(false);
  const [position, setPosition] = useState<{ top: number; left: number; below: boolean }>({
    top: 0,
    left: 0,
    below: false,
  });
  const triggerRef = useRef<HTMLSpanElement>(null);

  const updatePosition = useCallback(() => {
    const el = triggerRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const below = rect.top < 56;
    const clampedLeft = Math.max(128, Math.min(window.innerWidth - 128, rect.left + rect.width / 2));
    setPosition({
      top: below ? rect.bottom + 8 : rect.top - 8,
      left: clampedLeft,
      below,
    });
  }, []);

  useEffect(() => {
    if (!visible || !warning) return;
    updatePosition();
    window.addEventListener("scroll", updatePosition, true);
    window.addEventListener("resize", updatePosition);
    return () => {
      window.removeEventListener("scroll", updatePosition, true);
      window.removeEventListener("resize", updatePosition);
    };
  }, [visible, warning, updatePosition]);

  if (!warning) return null;

  return (
    <>
      <span
        ref={triggerRef}
        className="relative inline-flex shrink-0 items-center"
        onMouseEnter={() => { updatePosition(); setVisible(true); }}
        onMouseLeave={() => setVisible(false)}
        onFocus={() => { updatePosition(); setVisible(true); }}
        onBlur={() => setVisible(false)}
        tabIndex={0}
        aria-label={warning}
      >
        <span className="grid size-4 cursor-help place-items-center rounded-[4px] bg-[#3d2c12] text-xs font-bold text-[#ffd47c]">!</span>
      </span>
      {visible && typeof document !== "undefined" && createPortal(
        <div
          role="tooltip"
          className="pointer-events-none fixed z-[9999] w-max max-w-[240px] -translate-x-1/2 whitespace-normal rounded-lg border border-popover-edge bg-popover px-2.5 py-1.5 text-xs font-normal leading-snug text-ink shadow-[0_8px_24px_#00000080]"
          style={{
            top: position.top,
            left: position.left,
            transform: position.below ? "translate(-50%, 0)" : "translate(-50%, -100%)",
          }}
        >
          {warning}
        </div>,
        document.body
      )}
    </>
  );
}

type LogEntry = { time: string; label: string; message: string };
const makeLog = (label: string, message: string): LogEntry => ({ time: new Date().toLocaleTimeString("ru-RU"), label, message });
const formatLog = ({ time, label, message }: LogEntry) => `${time} [${label}] ${message}`;

function DebugConsole({ logs, clear }: { logs: LogEntry[]; clear: () => void }) {
  const output = useRef<HTMLDivElement>(null);
  const [feedback, setFeedback] = useState("");
  useEffect(() => { const area = output.current; if (area) area.scrollTop = area.scrollHeight; }, [logs]);
  return <>
    <p className="mb-2 text-sm text-[#a1a1aa]">Живой журнал событий LVLauncher и Minecraft</p>
    <div ref={output} tabIndex={0} role="log" aria-label="Журнал событий" className="h-[min(280px,50dvh)] overflow-x-hidden overflow-y-auto rounded-[9px] border border-[#28282e] bg-[#111114] p-3 font-mono text-xs leading-relaxed text-[#e0e0e6]">
      {logs.length ? logs.map((entry, index) => <div key={index} className="break-words"><span className="text-[#a1a1aa]">{entry.time}</span> <span className={entry.label === "ERROR" ? "text-[#f87171]" : entry.label === "WARN" ? "text-[#f3c66e]" : "text-[#dda982]"}>[{entry.label}]</span> {entry.message}</div>) : <p className="text-[#a1a1aa]">Журнал пуст.</p>}
    </div>
    <div className="mt-3 flex flex-wrap items-center gap-2">
      <button className="inline-flex min-h-11 items-center gap-2 rounded-lg border border-[#383840] bg-[#18181c] px-3 text-sm hover:bg-[#222227] disabled:text-[#a1a1aa]" disabled={!logs.length} onClick={async () => { try { await navigator.clipboard.writeText(logs.map(formatLog).join("\n")); setFeedback("Лог скопирован."); } catch { setFeedback("Не удалось скопировать."); } }}><Icon name="copy" size={15}/>Скопировать лог</button>
      <button className="min-h-11 rounded-lg px-3 text-sm text-[#bcbcc5] hover:bg-[#222227]" onClick={() => { clear(); setFeedback("Лог очищен."); }}>Очистить</button>
      <span role="status" className="text-sm text-[#a1a1aa]">{feedback}</span>
    </div>
  </>;
}

const snowflakes = Array.from({ length: 30 }, (_, i) => {
  const duration = 15 + (i * 11 % 17);
  const size = 2 + (i % 5) / 2;
  return { left: `${2 + (i * 37 % 95)}%`, width: size, height: size, opacity: .15 + (i * 7 % 16) / 50, animationDuration: `${duration}s`, animationDelay: `${-duration * ((i * 13 % 31) / 31)}s`, "--snow-sway": `${(i % 2 ? -1 : 1) * (5 + i % 8)}px` } as CSSProperties;
});

function Snowfall() {
  return <div aria-hidden="true" className="pointer-events-none absolute inset-0 z-[5] overflow-hidden [container-type:size] motion-reduce:hidden">
    {snowflakes.map((style, i) => <span key={i} className="absolute -top-1 rounded-full bg-white animate-[snowfall_20s_linear_infinite]" style={style}/>)}
  </div>;
}

function applyAccentCssVars(hex: string, light: boolean) {
  const root = document.documentElement;
  root.style.setProperty("--color-accent", hex);
  const tokens = accentTokens(hex, light) as Record<string, string>;
  if (tokens["--color-warm"]) root.style.setProperty("--color-warm", tokens["--color-warm"]);
  if (tokens["--color-on-accent"]) root.style.setProperty("--color-on-accent", tokens["--color-on-accent"]);
}

function openExternalLink(url: string) {
  const trimmed = url.trim();
  if (!/^https?:\/\//i.test(trimmed)) return;
  if (isTauriRuntime()) {
    void openUrl(trimmed).catch(() => {
      window.open(trimmed, "_blank", "noopener,noreferrer");
    });
    return;
  }
  window.open(trimmed, "_blank", "noopener,noreferrer");
}

function AboutLauncher({
  versionLabel,
  accent,
  status,
  updateInfo,
  updateProgress,
  onCheck,
  onInstall,
}: {
  versionLabel: string;
  accent: string;
  status: UpdateUiStatus;
  updateInfo: { version: string; body: string } | null;
  updateProgress: number;
  onCheck: () => void;
  onInstall: () => void;
}) {
  const busy = status === "checking" || status === "downloading";
  const updateAvailable = status === "available" && !!updateInfo;
  const showCheckButton = !updateAvailable && status !== "downloading";
  return <section className={`${surface} divide-y divide-edge`} aria-labelledby="about-title">
    <h2 id="about-title" className="px-4 py-3 text-[15px]">О лаунчере</h2>
    <div className="flex flex-wrap items-center gap-3 p-4">
      <span className="flex size-11 shrink-0 items-center justify-center">
        <AccentLogo accentColor={accent} className="h-full w-full" />
      </span>
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-2"><h3 className="text-base">LVLauncher</h3><span className={`${tag} font-mono`}>{versionLabel} · Stable</span></div>
        <p className="mt-1 text-sm text-muted">Лаунчер от Eeqzy, в нем сваги передоз.</p>
      </div>
    </div>
    <div className="space-y-2 px-4 py-3">
      <div className="flex flex-wrap items-center gap-2">
        {showCheckButton && (
          <button className={`${control} min-h-10`} disabled={busy} onClick={onCheck}>Проверить обновления</button>
        )}
        {updateAvailable && updateInfo && (
          <button className={`${primary} min-h-10`} disabled={busy} onClick={onInstall}>
            Обновить до v{updateInfo.version}
          </button>
        )}
        <p role="status" className="text-sm text-muted">
          {status === "checking" ? "Проверяем обновления…"
            : status === "downloading" ? `Скачиваем обновление… ${Math.round(updateProgress)}%`
            : updateAvailable && updateInfo ? `Доступна версия v${updateInfo.version}`
            : status === "current" ? "У вас установлена последняя версия."
            : status === "error" ? "Не удалось проверить обновления."
            : `Текущая сборка ${versionLabel}`}
        </p>
      </div>
      {status === "downloading" && (
        <div className="h-2 overflow-hidden rounded-full bg-slider" role="progressbar" aria-valuenow={Math.round(updateProgress)} aria-valuemin={0} aria-valuemax={100}>
          <div className="h-full bg-accent transition-[width] duration-150" style={{ width: `${Math.min(100, Math.max(0, updateProgress))}%` }}/>
        </div>
      )}
    </div>
    <div className="flex flex-wrap items-center gap-x-4 px-4 py-1">
      <button
        type="button"
        onClick={() => openExternalLink("https://github.com/Eeqzy/Lvlauncher")}
        className="inline-flex min-h-10 items-center gap-1.5 rounded-md text-sm text-warm hover:underline"
      >
        GitHub<Icon name="external" size={13}/>
      </button>
      <button
        type="button"
        onClick={() => openExternalLink("https://t.me/lvlaunch")}
        className="inline-flex min-h-10 items-center gap-1.5 rounded-md text-sm text-warm hover:underline"
      >
        Telegram<Icon name="external" size={13}/>
      </button>
    </div>
  </section>;
}

function Appearance({ theme, accent, setTheme, setAccent, snow, toggleSnow }: { theme: "dark" | "light"; accent: string; setTheme: (value: "dark" | "light") => void; setAccent: (value: string) => void; snow: boolean; toggleSnow: () => void }) {
  const [hex, setHex] = useState(accent);
  useEffect(() => { setHex(accent); }, [accent]);
  const validHex = /^#[0-9a-f]{6}$/i.test(hex.trim());
  const previewAccent = useCallback((nextHex: string) => {
    setHex(nextHex);
    applyAccentCssVars(nextHex, theme === "light");
  }, [theme]);
  const commitAccent = useCallback((nextHex: string) => {
    const upper = nextHex.toUpperCase();
    setHex(upper);
    setAccent(upper);
  }, [setAccent]);
  return <section className={`${surface} divide-y divide-edge`} aria-labelledby="appearance-title">
    <h2 id="appearance-title" className="flex items-center gap-2 px-4 py-3 text-[15px]"><span className="text-muted"><Icon name="gear"/></span>Кастомизация</h2>
    <div className="flex flex-wrap items-center justify-between gap-2 px-4 py-2">
      <span className="text-sm text-muted">Тема оформления</span>
      <div aria-label="Тема оформления" className="flex max-w-full flex-wrap gap-1 rounded-[9px] border border-edge bg-carbon p-1">
        {([["dark", "Тёмная тема"], ["light", "Светлая тема"]] as const).map(([value, label]) => <button key={value} aria-pressed={theme === value} onClick={() => setTheme(value)} className={`min-h-10 rounded-[7px] px-3 text-sm font-medium ${theme === value ? selectedClass : "text-muted hover:bg-hover hover:text-ink"}`}>{label}</button>)}
      </div>
    </div>
    <div className="flex flex-wrap items-center justify-between gap-2 px-4 py-2">
      <span className="text-sm text-muted">Цвет акцента</span>
      <div aria-label="Цвет акцента" className="flex flex-wrap items-center">
        {accents.map(([label, color]) => <button key={color} aria-label={label} aria-pressed={accent === color} onClick={() => commitAccent(color)} className="grid size-10 place-items-center rounded-lg hover:bg-hover"><span style={{ backgroundColor: color }} className={`size-6 rounded-full border border-slider ${accent === color ? "ring-2 ring-warm ring-offset-2 ring-offset-panel" : ""}`}/></button>)}
        <ColorPicker value={hex} onPreview={previewAccent} onCommit={commitAccent}>
          <span style={{ backgroundColor: validHex ? hex : accent }} className="grid size-6 place-items-center rounded-full border border-slider text-on-accent"><Icon name="plus" size={14}/></span>
        </ColorPicker>
        <input aria-label="HEX-код цвета акцента" aria-invalid={!validHex} maxLength={7} value={hex} onBlur={() => { if (!validHex) { setHex(accent); applyAccentCssVars(accent, theme === "light"); } }} onChange={e => { const value = e.target.value; setHex(value); if (/^#[0-9a-f]{6}$/i.test(value)) { previewAccent(value.toUpperCase()); commitAccent(value.toUpperCase()); } }} className={`${inputClass} ml-1 w-[96px]! font-mono uppercase`} spellCheck={false}/>
      </div>
    </div>
    <div className="flex items-center justify-between gap-2 px-4 py-1">
      <span className="text-sm text-muted">Снегопад</span>
      <Switch label="Снегопад" checked={snow} onChange={toggleSnow}/>
    </div>
  </section>;
}

// Item 6: Project Detail Page for Modrinth
const projectTabs = ["Описание", "Галерея", "Список изменений", "Версии"] as const;

function modrinthOriginalUrl(projectType: ContentCategory, slug: string): string {
  const pathMap: Record<ContentCategory, string> = {
    mod: "mod",
    resourcepack: "resourcepack",
    datapack: "datapack",
    shader: "shader",
    modpack: "modpack",
  };
  return `https://modrinth.com/${pathMap[projectType] || "project"}/${encodeURIComponent(slug)}`;
}

function ProjectDetailPage({
  project,
  projectType,
  mcVersion,
  loader,
  installing,
  installedState,
  onInstall,
  onPickVersion,
  onBack,
}: {
  project: ModrinthProject;
  projectType: ContentCategory;
  mcVersion: string;
  loader: string;
  installing: boolean;
  installedState: InstalledCatalogState;
  onInstall: (opts?: { versionId?: string; mcVersion?: string; worldName?: string }) => void;
  onPickVersion: () => void;
  onBack: () => void;
}) {
  const [tab, setTab] = useState<(typeof projectTabs)[number]>("Описание");
  const [detail, setDetail] = useState<ModrinthProjectDetail | null>(null);
  const [versions, setVersions] = useState<ModrinthVersionInfo[]>([]);
  const [loading, setLoading] = useState(true);
  const [lightboxIndex, setLightboxIndex] = useState<number | null>(null);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setLightboxIndex(null);
    Promise.all([
      getModrinthProject(project.project_id).catch(() => null),
      // Empty mc filter -> full version list for the detail page; projectType skips loader filter for non-mods
      getModrinthVersions(project.project_id, "", loader, projectType).catch(() => [] as ModrinthVersionInfo[]),
    ]).then(([det, vers]) => {
      if (cancelled) return;
      setDetail(det);
      setVersions(vers);
      setLoading(false);
    });
    return () => { cancelled = true; };
  }, [project.project_id, loader, projectType]);

  const gallery = (detail?.gallery ?? []).slice().sort((a, b) => (a.ordering ?? 0) - (b.ordering ?? 0));
  const originalUrl = modrinthOriginalUrl(projectType, detail?.slug || project.slug || project.project_id);

  useEffect(() => {
    if (lightboxIndex === null || gallery.length === 0) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setLightboxIndex(null);
      else if (e.key === "ArrowRight") setLightboxIndex(i => i === null ? null : (i + 1) % gallery.length);
      else if (e.key === "ArrowLeft") setLightboxIndex(i => i === null ? null : (i - 1 + gallery.length) % gallery.length);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [lightboxIndex, gallery.length]);

  const gameVersions = detail?.game_versions ?? project.versions ?? [];
  const platforms = detail?.loaders ?? project.categories ?? [];
  const supportsCurrent = versions.some(v => v.game_versions.includes(mcVersion));
  const isInstalled = checkProjectInstalledInState(project, projectType, installedState, versions);
  const btnLabel = installButtonLabel(projectType);

  return (
    <section className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto px-4 pb-4" aria-label={`Проект ${project.title}`}>
      <button onClick={onBack} className="inline-flex min-h-10 items-center gap-2 rounded-[9px] px-1 text-sm font-medium text-muted hover:text-ink">
        <Icon name="back" size={15}/>К каталогу
      </button>
      <div className={`${surface} flex flex-wrap items-start gap-3 p-4`}>
        {project.icon_url ? (
          <img src={project.icon_url} alt="" className="size-12 shrink-0 rounded-[9px] object-cover"/>
        ) : (
          <span className="grid size-12 shrink-0 place-items-center rounded-[9px] bg-accent/14 text-warm"><Icon name="cube" size={24}/></span>
        )}
        <div className="min-w-[140px] flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <h1 className="text-xl leading-tight font-bold tracking-tight">{project.title}</h1>
            {isInstalled && <span className={`${tag} text-[#6eac82]`}>Установлено</span>}
          </div>
          <p className="mt-1 text-sm text-muted">{project.description}</p>
          <p className="mt-2 flex flex-wrap gap-x-3 gap-y-1 text-xs text-muted">
            <span><span className="font-mono text-ink">{formatDownloads(detail?.downloads ?? project.downloads)}</span> загрузок</span>
            <span><span className="font-mono text-ink">{formatDownloads(detail?.followers ?? project.follows)}</span> подписчиков</span>
            <span>Автор: <span className="text-ink">{project.author}</span></span>
          </p>
          {!supportsCurrent && !loading && (
            <p className="mt-2 text-xs font-medium text-[#f3c66e]">{unsupportedVersionLabel(projectType)}</p>
          )}
        </div>
        <div className="flex shrink-0 flex-wrap items-center gap-2">
          <button
            type="button"
            className={`${control} min-h-11 text-warm`}
            onClick={() => openExternalLink(originalUrl)}
            title={`Открыть страницу на Modrinth: ${originalUrl}`}
          >
            <Icon name="external" size={15}/>Modrinth
          </button>
          <button className={`${primary} shrink-0`} disabled={installing} onClick={onPickVersion}>
            <Icon name="download" size={15}/>{installing ? "Установка…" : btnLabel}
          </button>
        </div>
      </div>

      <div aria-label="Разделы проекта" className="my-2 flex flex-wrap gap-1 border-b border-divider">
        {projectTabs.map(item => (
          <button key={item} aria-pressed={tab === item} className={`inline-flex min-h-10 items-center gap-1.5 rounded-t-[9px] border-b-2 px-3 text-sm font-medium ${tab === item ? `border-accent ${selectedClass}` : "border-transparent text-muted hover:bg-hover"}`} onClick={() => setTab(item)}>
            {item}
            {item === "Галерея" && gallery.length > 0 && <span className="rounded-md bg-hover px-1.5 py-0.5 font-mono text-[11px] text-muted">{gallery.length}</span>}
          </button>
        ))}
      </div>

      <div className="grid items-start gap-3 min-[760px]:grid-cols-[minmax(0,1fr)_210px]">
        <div className={`${surface} min-w-0 p-4 text-sm`}>
          {loading ? (
            <p className="text-muted">Загрузка сведений о проекте…</p>
          ) : tab === "Описание" ? (
            <ModMarkdown content={detail?.body || project.description} />
          ) : tab === "Галерея" ? (
            gallery.length > 0 ? (
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                {gallery.map((img, idx) => (
                  <button
                    key={img.url + idx}
                    type="button"
                    onClick={() => setLightboxIndex(idx)}
                    className="group flex flex-col overflow-hidden rounded-xl border border-edge bg-carbon text-left transition-colors hover:border-accent/60"
                  >
                    <div className="relative aspect-video w-full overflow-hidden bg-frame">
                      <img
                        src={img.url}
                        alt={img.title || `Скриншот ${idx + 1}`}
                        loading="lazy"
                        className="h-full w-full object-cover transition-transform duration-200 group-hover:scale-[1.03]"
                      />
                      {img.featured && (
                        <span className="absolute left-2 top-2 rounded-md bg-black/70 px-1.5 py-0.5 text-[11px] font-medium text-warm">
                          Обложка
                        </span>
                      )}
                    </div>
                    {(img.title || img.description) && (
                      <div className="space-y-0.5 p-2.5">
                        {img.title && <p className="truncate text-sm font-medium text-ink">{img.title}</p>}
                        {img.description && <p className="line-clamp-2 text-xs text-muted">{img.description}</p>}
                      </div>
                    )}
                  </button>
                ))}
              </div>
            ) : (
              <div className="flex flex-col items-center justify-center gap-2 py-8 text-center text-muted">
                <Icon name="image" size={28}/>
                <p>У этого проекта нет скриншотов в галерее.</p>
                <button
                  type="button"
                  onClick={() => openExternalLink(originalUrl)}
                  className={`${compactControl} mt-1 text-warm`}
                >
                  <Icon name="external" size={13}/>Открыть на Modrinth
                </button>
              </div>
            )
          ) : tab === "Список изменений" ? (
            versions.length ? (
              <div className="space-y-4">
                {versions.slice(0, 6).map(v => (
                  <div key={v.id} className="border-b border-edge pb-3 last:border-b-0 last:pb-0">
                    <div className="mb-1.5 flex flex-wrap items-center justify-between gap-2">
                      <strong className="font-mono text-ink">{v.version_number}</strong>
                      <span className="text-xs text-muted">{v.date_published.slice(0, 10)}</span>
                    </div>
                    <ModMarkdown
                      content={v.changelog?.trim() || "Описание изменений не указано."}
                      className="text-xs"
                    />
                  </div>
                ))}
              </div>
            ) : (
              <p className="text-muted">Список изменений недоступен.</p>
            )
          ) : (
            versions.length ? (
              <div className="divide-y divide-edge">
                {versions.map(v => (
                  <div key={v.id} className="flex flex-wrap items-center justify-between gap-2 py-2">
                    <div className="min-w-0">
                      <p className="truncate font-medium text-ink">{v.name}</p>
                      <p className="font-mono text-xs text-muted">{v.version_number} · {v.game_versions.slice(0, 4).join(", ")}{v.loaders.length ? ` · ${v.loaders.join(", ")}` : ""}</p>
                    </div>
                    <button className={`${compactControl} text-warm`} disabled={installing} onClick={() => onInstall({ versionId: v.id })}>
                      {projectType === "datapack" ? "Выбрать мир" : "Установить"}
                    </button>
                  </div>
                ))}
              </div>
            ) : (
              <p className="text-muted">Версии не найдены.</p>
            )
          )}
        </div>

        <aside className={`${surface} space-y-3 p-3 text-sm`} aria-label="Совместимость">
          <h2 className="font-semibold">Совместимость</h2>
          <div>
            <p className="mb-1 text-xs text-muted">Версии Minecraft</p>
            <div className="flex flex-wrap gap-1">
              {gameVersions.slice(-8).reverse().map(v => <span key={v} className={`${tag} font-mono ${v === mcVersion ? "text-warm" : ""}`}>{v}</span>)}
            </div>
          </div>
          {platforms.length > 0 && (
            <div>
              <p className="mb-1 text-xs text-muted">Платформы</p>
              <div className="flex flex-wrap gap-1">
                {platforms.slice(0, 8).map(p => <span key={p} className={tag}>{p}</span>)}
              </div>
            </div>
          )}
          <div className="border-t border-edge pt-2.5">
            <button
              type="button"
              onClick={() => openExternalLink(originalUrl)}
              className="inline-flex w-full items-center justify-center gap-1.5 rounded-[9px] border border-edge bg-carbon px-2.5 py-2 text-xs font-medium text-warm hover:bg-hover"
            >
              <Icon name="external" size={13}/>Открыть на Modrinth
            </button>
          </div>
        </aside>
      </div>

      {lightboxIndex !== null && gallery[lightboxIndex] && createPortal(
        <div
          role="dialog"
          aria-modal="true"
          aria-label="Просмотр изображения"
          className="fixed inset-0 z-50 flex flex-col items-center justify-center bg-black/85 p-4 backdrop-blur-sm"
          onClick={() => setLightboxIndex(null)}
        >
          <div className="relative flex max-h-[85vh] max-w-[92vw] flex-col items-center" onClick={e => e.stopPropagation()}>
            <img
              src={gallery[lightboxIndex].raw_url || gallery[lightboxIndex].url}
              alt={gallery[lightboxIndex].title || `Скриншот ${lightboxIndex + 1}`}
              className="max-h-[76vh] max-w-[90vw] rounded-xl border border-edge object-contain shadow-[0_12px_40px_#000000aa]"
            />
            {(gallery[lightboxIndex].title || gallery[lightboxIndex].description) && (
              <div className="mt-2.5 max-w-2xl text-center">
                {gallery[lightboxIndex].title && <p className="text-sm font-semibold text-white">{gallery[lightboxIndex].title}</p>}
                {gallery[lightboxIndex].description && <p className="mt-0.5 text-xs text-white/75">{gallery[lightboxIndex].description}</p>}
              </div>
            )}
            <div className="mt-3 flex items-center gap-2">
              {gallery.length > 1 && (
                <>
                  <button
                    type="button"
                    className={`${compactControl} text-ink`}
                    onClick={() => setLightboxIndex(i => i === null ? null : (i - 1 + gallery.length) % gallery.length)}
                  >
                    <Icon name="back" size={14}/>Назад
                  </button>
                  <span className="px-2 font-mono text-xs text-white/80">{lightboxIndex + 1} / {gallery.length}</span>
                  <button
                    type="button"
                    className={`${compactControl} text-ink`}
                    onClick={() => setLightboxIndex(i => i === null ? null : (i + 1) % gallery.length)}
                  >
                    Далее<Icon name="arrow" size={14}/>
                  </button>
                </>
              )}
              <button
                type="button"
                className={`${compactControl} text-warm`}
                onClick={() => openExternalLink(gallery[lightboxIndex].raw_url || gallery[lightboxIndex].url)}
              >
                <Icon name="external" size={13}/>Открыть оригинал
              </button>
              <button type="button" className={compactControl} onClick={() => setLightboxIndex(null)}>
                <Icon name="x" size={14}/>Закрыть
              </button>
            </div>
          </div>
        </div>,
        document.body
      )}
    </section>
  );
}

const navigation = [
  { id: "home", name: "Главная", icon: "play" },
  { id: "mods", name: "Моды", icon: "layers" },
  { id: "catalog", name: "Каталог", icon: "compass" },
  { id: "settings", name: "Настройки", icon: "gear" },
] as const;

export default function App() {
  const [screen, setScreen] = useState<Screen>("home");
  const [theme, setTheme] = useState<"dark" | "light">(readInitialTheme);
  const [accent, setAccent] = useState<string>(readInitialAccent);
  const [snow, setSnow] = useState<boolean>(readInitialSnow);
  const [collapsed, setCollapsed] = useState(() => typeof window !== "undefined" && window.matchMedia("(max-width: 639px)").matches);
  const [starting, setStarting] = useState(true);
  const [hydrated, setHydrated] = useState(false);
  const [modal, setModal] = useState<ModalName | null>(null);
  
  // Update state
  const [appVersion, setAppVersion] = useState("0.1.0");
  const [updateStatus, setUpdateStatus] = useState<UpdateUiStatus>("idle");
  const [updateInfo, setUpdateInfo] = useState<{ version: string; body: string } | null>(null);
  const [updateProgress, setUpdateProgress] = useState(0);
  const pendingUpdateRef = useRef<Update | null>(null);

  const handleMinimize = useCallback(() => { void minimizeLauncherWindow(); }, []);
  const handleToggleMaximize = useCallback(() => { void toggleMaximizeLauncherWindow(); }, []);
  const handleClose = useCallback(() => { void closeLauncherWindow(); }, []);

  // Config & system state
  const [ram, setRam] = useState(4096);
  const [javaPath, setJavaPath] = useState("");
  const [javaList, setJavaList] = useState<JavaInfo[]>([]);
  const [gameDir, setGameDir] = useState("");
  const [closeOnLaunch, setCloseOnLaunch] = useState(false);
  const [flags, setFlags] = useState({ snapshots: false, historical: false });

  // Item 4: Instances / Profiles
  const [instances, setInstances] = useState<InstanceProfile[]>([createDefaultInstance()]);
  const [activeInstanceId, setActiveInstanceId] = useState("default");
  const [editingInstanceId, setEditingInstanceId] = useState<string | null>(null);
  const [instanceDraft, setInstanceDraft] = useState({
    name: "",
    icon: "cube" as IconName,
    mc_version: "1.21.4",
    loader: "Fabric" as Loader,
  });

  // Derived active instance (profiles/<id> lives inside <game_dir>/profiles)
  const [profilesDir, setProfilesDir] = useState("");
  const activeInstance = instances.find(i => i.id === activeInstanceId) ?? instances[0];
  const selectedVersion = activeInstance.mc_version;
  const selectedLoader = (loaders.find(l => l.toLowerCase() === activeInstance.loader.toLowerCase()) ?? "Vanilla") as Loader;
  const activeInstanceDir = profilesDir ? joinPath(profilesDir, activeInstance.id) : "";
  const minecraftGameDir = gameDir;

  // Versions & loaders from backend
  const [mcVersions, setMcVersions] = useState<MinecraftVersion[]>(readCachedMcVersions);
  const [installedVersions, setInstalledVersions] = useState<string[]>([]);
  const [loaderVersion, setLoaderVersion] = useState("");
  const [loaderVersions, setLoaderVersions] = useState<string[]>([]);
  const [loaderFilter, setLoaderFilter] = useState<Loader>("Fabric");
  const [versionSearch, setVersionSearch] = useState("");
  const [versionOpen, setVersionOpen] = useState(false);
  const versionBox = useRef<HTMLDivElement>(null);
  const versionTrigger = useRef<HTMLButtonElement>(null);
  const versionPopover = useRef<HTMLElement>(null);
  const workspaceRef = useRef<HTMLDivElement>(null);

  // Accounts
  const [accounts, setAccounts] = useState<BackendAccount[]>([]);
  const [activeUuid, setActiveUuid] = useState<string | null>(null);
  const [accountOpen, setAccountOpen] = useState(false);
  const [accountView, setAccountView] = useState<"list" | "add" | "offline">("list");
  const accountBox = useRef<HTMLDivElement>(null);
  const accountTrigger = useRef<HTMLButtonElement>(null);
  const accountAdd = useRef<HTMLButtonElement>(null);
  const [nickname, setNickname] = useState("");
  const [msAuthBusy, setMsAuthBusy] = useState(false);

  // Download & launch progress
  const [downloadProgress, setDownloadProgress] = useState<DownloadProgress | null>(null);
  const [isLaunching, setIsLaunching] = useState(false);
  const [runningInstances, setRunningInstances] = useState<RunningGameInstance[]>([]);
  const [playMenuOpen, setPlayMenuOpen] = useState(false);
  const playMenuBox = useRef<HTMLDivElement>(null);
  const isLaunchingRef = useRef(false);
  const launchHoldTimerRef = useRef<number | null>(null);
  const [notice, setNotice] = useState("");
  const [logs, setLogs] = useState<LogEntry[]>(() => [makeLog("INFO", "LVLauncher инициализирован.")]);

  // Installed mods + Item 5 selection
  const [installedMods, setInstalledMods] = useState<ModInfo[]>([]);
  const [modsLoading, setModsLoading] = useState(false);
  const [modSearch, setModSearch] = useState("");
  const [selectedMods, setSelectedMods] = useState<string[]>([]);
  const [pendingDelete, setPendingDelete] = useState<ModInfo | null>(null);
  const [isDraggingFiles, setIsDraggingFiles] = useState(false);

  // Item 6: Modrinth catalog + categories + detail view + SWR cache
  const [category, setCategory] = useState<ContentCategory>("mod");
  const [catalogResults, setCatalogResults] = useState<ModrinthProject[]>(() => readCatalogCache(makeCatalogCacheKey("mod", "", "relevance", 0)) ?? []);
  const [catalogLoading, setCatalogLoading] = useState(false);
  const [catalogRevalidating, setCatalogRevalidating] = useState(false);
  const [catalogError, setCatalogError] = useState<string | null>(null);
  const [catalogSearch, setCatalogSearch] = useState("");
  const [sort, setSort] = useState<(typeof sortOptions)[number]>(sortOptions[0]);
  const [activeProject, setActiveProject] = useState<ModrinthProject | null>(null);
  const [installingIds, setInstallingIds] = useState<Record<string, boolean>>({});
  const [catalogInstalled, setCatalogInstalled] = useState<InstalledCatalogState>(EMPTY_CATALOG_INSTALLED);
  const catalogReqSeqRef = useRef(0);
  const [installPicker, setInstallPicker] = useState<{
    project: ModrinthProject;
    projectType: ContentCategory;
    versions: ModrinthVersionInfo[];
    supportsCurrent: boolean;
    loading: boolean;
    worlds: string[];
    selectedWorld: string;
  } | null>(null);

  const clearLaunchHold = useCallback(() => {
    if (launchHoldTimerRef.current !== null) {
      window.clearTimeout(launchHoldTimerRef.current);
      launchHoldTimerRef.current = null;
    }
    isLaunchingRef.current = false;
    setIsLaunching(false);
    setDownloadProgress(null);
  }, []);

  useEffect(() => {
    return () => {
      if (launchHoldTimerRef.current !== null) {
        window.clearTimeout(launchHoldTimerRef.current);
        launchHoldTimerRef.current = null;
      }
    };
  }, []);

  const writeLog = useCallback((label: string, message: string) => {
    const entry = makeLog(label, message);
    setLogs(items => [...items.slice(-499), entry]);
  }, []);

  const persistConfig = useCallback(async (override?: Partial<LauncherConfig>) => {
    if (!isTauriRuntime()) return;
    const nextInstances = override?.instances ?? instances;
    const nextActiveId = override?.active_instance_id !== undefined ? override.active_instance_id : activeInstanceId;
    const cfg: LauncherConfig = {
      ram_mb: override?.ram_mb ?? ram,
      java_path: override?.java_path ?? javaPath,
      game_dir: override?.game_dir ?? gameDir,
      selected_version: override?.selected_version ?? selectedVersion,
      selected_loader: override?.selected_loader ?? selectedLoader.toLowerCase(),
      accounts: override?.accounts ?? accounts,
      active_account_uuid: override?.active_account_uuid !== undefined ? override.active_account_uuid : activeUuid,
      close_on_launch: override?.close_on_launch ?? closeOnLaunch,
      instances: nextInstances,
      active_instance_id: nextActiveId,
      theme: override?.theme ?? theme,
      accent_color: override?.accent_color ?? accent,
      snowfall: override?.snowfall ?? snow,
    };
    try {
      await saveConfig(cfg);
    } catch (e) {
      writeLog("ERROR", `Ошибка сохранения конфига: ${String(e)}`);
    }
  }, [ram, javaPath, gameDir, selectedVersion, selectedLoader, accounts, activeUuid, closeOnLaunch, instances, activeInstanceId, theme, accent, snow, writeLog]);

  useLayoutEffect(() => {
    const root = document.documentElement;
    root.dataset.theme = theme;
    applyAccentCssVars(accent, theme === "light");
    try {
      localStorage.setItem(STORAGE_THEME_KEY, theme);
      localStorage.setItem(STORAGE_ACCENT_KEY, accent);
      localStorage.setItem(STORAGE_SNOW_KEY, String(snow));
    } catch {
      // ignore storage errors
    }
  }, [theme, accent, snow]);

  const handleSetTheme = useCallback((next: "dark" | "light") => {
    setTheme(next);
    void persistConfig({ theme: next });
  }, [persistConfig]);

  const handleSetAccent = useCallback((next: string) => {
    const normalized = next.toUpperCase();
    setAccent(normalized);
    void persistConfig({ accent_color: normalized });
  }, [persistConfig]);

  const handleToggleSnow = useCallback(() => {
    setSnow(prev => {
      const next = !prev;
      void persistConfig({ snowfall: next });
      return next;
    });
  }, [persistConfig]);

  const updateActiveInstance = useCallback((patch: Partial<InstanceProfile>) => {
    setInstances(prev => prev.map(inst => inst.id === activeInstanceId ? { ...inst, ...patch } : inst));
  }, [activeInstanceId]);

  // Initial event subscriptions & hydration
  useEffect(() => {
    let unlistenProgress: (() => void) | undefined;
    let unlistenLog: (() => void) | undefined;
    let unlistenInstances: (() => void) | undefined;

    async function init() {
      if (isTauriRuntime()) {
        try {
          unlistenProgress = await onDownloadProgress((p) => { setDownloadProgress(p); });
          unlistenInstances = await onGameInstancesChanged((list) => {
            setRunningInstances(Array.isArray(list) ? list : []);
          });
          getRunningMinecraft()
            .then((list) => setRunningInstances(Array.isArray(list) ? list : []))
            .catch(() => {});
          unlistenLog = await onGameLog((line) => {
            const exitMatch = line.match(/\[LVLauncher\] Minecraft exited with status:\s*(.+)/);
            if (exitMatch && !/(?:exit code:\s*0|^0$)\s*$/i.test(exitMatch[1].trim())) {
              clearLaunchHold();
              writeLog("ERROR", line);
              setModal("console");
              return;
            }
            const label = /ERROR|Exception/i.test(line) ? "ERROR" : /WARN/i.test(line) ? "WARN" : "GAME";
            writeLog(label, line);
          });
        } catch (e) {
          writeLog("WARN", `Не удалось подписаться на события Tauri: ${String(e)}`);
        }

        try {
          const [cfg, defaultDir] = await Promise.all([
            loadConfig(),
            getDefaultGameDir(),
          ]);

          const resolvedDir = cfg.game_dir?.trim() || defaultDir;
          const profDir = await getProfilesDir(resolvedDir);
          setProfilesDir(profDir);
          const resolvedLoader = (loaders.find(l => l.toLowerCase() === cfg.selected_loader.toLowerCase()) ?? "Fabric") as Loader;
          const resolvedVersion = cfg.selected_version?.trim() || "1.21.4";

          const loadedInstances = cfg.instances && cfg.instances.length > 0
            ? cfg.instances
            : [createDefaultInstance(resolvedVersion, resolvedLoader)];
          const loadedActiveId = loadedInstances.some(i => i.id === cfg.active_instance_id)
            ? (cfg.active_instance_id as string)
            : loadedInstances[0].id;

          setGameDir(resolvedDir);
          if (cfg.java_path?.trim()) setJavaPath(cfg.java_path.trim());
          setRam(cfg.ram_mb > 0 ? cfg.ram_mb : 4096);
          setInstances(loadedInstances);
          setActiveInstanceId(loadedActiveId);
          setLoaderFilter(resolvedLoader);
          setAccounts(cfg.accounts);
          setActiveUuid(cfg.active_account_uuid);
          setCloseOnLaunch(cfg.close_on_launch);
          if (cfg.theme === "light" || cfg.theme === "dark") {
            setTheme(cfg.theme);
          }
          if (cfg.accent_color && /^#[0-9a-f]{6}$/i.test(cfg.accent_color)) {
            setAccent(cfg.accent_color.toUpperCase());
          }
          if (typeof cfg.snowfall === "boolean") {
            setSnow(cfg.snowfall);
          }

          // Mark UI hydrated immediately from local config — don't block on network/Java scan
          setHydrated(true);
          setStarting(false);

          // Background tasks after UI is already interactive
          void (async () => {
            try {
              await migrateLegacyInstances(resolvedDir);
              await ensureProfileModsDir(resolvedDir, loadedActiveId);
            } catch (e) {
              writeLog("WARN", `Ошибка миграции профилей: ${String(e)}`);
            }
          })();

          getInstalledVersions(resolvedDir).then(setInstalledVersions).catch(() => {});

          getVersion().then(setAppVersion).catch(() => {});

          findJavaInstallations()
            .then(async javas => {
              setJavaList(javas);
              const bestJava = pickBestJava(javas);
              const resolvedJava = cfg.java_path?.trim() || bestJava?.path || "";
              if (!cfg.java_path?.trim() && resolvedJava) {
                setJavaPath(resolvedJava);
              }
              writeLog("INFO", `Найдено установок Java: ${javas.length}.`);
              if (
                resolvedDir !== cfg.game_dir ||
                resolvedJava !== cfg.java_path ||
                !cfg.instances?.length ||
                !cfg.theme ||
                !cfg.accent_color ||
                typeof cfg.snowfall !== "boolean"
              ) {
                await saveConfig({
                  ...cfg,
                  game_dir: resolvedDir,
                  java_path: resolvedJava,
                  selected_version: resolvedVersion,
                  selected_loader: resolvedLoader.toLowerCase(),
                  instances: loadedInstances,
                  active_instance_id: loadedActiveId,
                  theme: cfg.theme === "light" || cfg.theme === "dark" ? cfg.theme : readInitialTheme(),
                  accent_color: cfg.accent_color && /^#[0-9a-f]{6}$/i.test(cfg.accent_color) ? cfg.accent_color.toUpperCase() : readInitialAccent(),
                  snowfall: typeof cfg.snowfall === "boolean" ? cfg.snowfall : readInitialSnow(),
                });
              }
            })
            .catch(() => {});

          getMinecraftVersions()
            .then(versions => {
              setMcVersions(versions);
              try {
                localStorage.setItem(STORAGE_MC_VERSIONS_KEY, JSON.stringify(versions));
              } catch {
                // ignore storage quota errors
              }
              writeLog("INFO", `Загружено версий Minecraft: ${versions.length}.`);
            })
            .catch(e => {
              writeLog("WARN", `Не удалось загрузить список версий Minecraft: ${String(e)}`);
            });

          // Refresh Microsoft tokens in background so relaunches stay signed in
          const msAccounts = cfg.accounts.filter(a => a.account_type === "microsoft" && a.refresh_token);
          for (const acc of msAccounts) {
            void refreshMicrosoftAccount(acc.uuid)
              .then(refreshed => {
                setAccounts(prev => prev.map(a => (a.uuid === refreshed.uuid ? refreshed : a)));
                writeLog("INFO", `Токен Microsoft обновлён: ${refreshed.username}`);
              })
              .catch(e => {
                writeLog("WARN", `Не удалось обновить токен ${acc.username}: ${String(e)}`);
              });
          }
          return;
        } catch (e) {
          writeLog("ERROR", `Ошибка инициализации: ${String(e)}`);
        }
      } else {
        setGameDir("C:\\Users\\Player\\AppData\\Roaming\\.lvlauncher");
        writeLog("WARN", "Запущено вне среды Tauri — активен режим предпросмотра UI.");
      }

      setHydrated(true);
      setStarting(false);
    }

    void init();
    return () => {
      unlistenProgress?.();
      unlistenLog?.();
      unlistenInstances?.();
    };
  }, [writeLog, clearLaunchHold]);

  useEffect(() => {
    if (!playMenuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (playMenuBox.current && !playMenuBox.current.contains(e.target as Node)) {
        setPlayMenuOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setPlayMenuOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [playMenuOpen]);

  const runUpdateCheck = useCallback(async (manual = false) => {
    if (!isTauriRuntime()) {
      if (manual) setNotice("Проверка обновлений доступна только в собранном приложении.");
      return;
    }
    if (manual) setUpdateStatus("checking");
    try {
      const update = await check();
      if (update) {
        pendingUpdateRef.current = update;
        setUpdateInfo({ version: update.version, body: update.body ?? "" });
        setUpdateStatus("available");
        writeLog("INFO", `Доступно обновление: v${update.version}`);
        if (manual) setNotice(`Доступна версия v${update.version}`);
      } else {
        pendingUpdateRef.current = null;
        setUpdateInfo(null);
        if (manual) {
          setUpdateStatus("current");
          setNotice("У вас установлена последняя версия.");
        }
      }
    } catch (e) {
      if (manual) {
        setUpdateStatus("error");
        writeLog("WARN", `Ошибка проверки обновлений: ${String(e)}`);
        setNotice(`Ошибка проверки обновлений: ${String(e)}`);
      }
    }
  }, [writeLog]);

  const runUpdateInstall = useCallback(async () => {
    const update = pendingUpdateRef.current;
    if (!update || !isTauriRuntime()) return;
    setUpdateStatus("downloading");
    setUpdateProgress(0);
    try {
      let downloaded = 0;
      let contentLength: number | undefined;
      await update.downloadAndInstall((event: DownloadEvent) => {
        if (event.event === "Started") {
          contentLength = event.data.contentLength;
          setUpdateProgress(0);
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          if (contentLength && contentLength > 0) {
            setUpdateProgress((downloaded / contentLength) * 100);
          }
        } else if (event.event === "Finished") {
          setUpdateProgress(100);
        }
      });
      setUpdateStatus("ready");
      writeLog("INFO", "Обновление установлено, перезапуск…");
      await relaunch();
    } catch (e) {
      setUpdateStatus("error");
      writeLog("ERROR", `Ошибка установки обновления: ${String(e)}`);
      setNotice(`Ошибка установки обновления: ${String(e)}`);
    }
  }, [writeLog]);

  // Silent background update check on app mount
  useEffect(() => {
    if (!isTauriRuntime()) return;
    const timer = window.setTimeout(() => { void runUpdateCheck(false); }, 1500);
    return () => clearTimeout(timer);
  }, [runUpdateCheck]);

  // Persist settings changes automatically after hydration
  useEffect(() => {
    if (!hydrated || !isTauriRuntime()) return;
    const timer = window.setTimeout(() => { void persistConfig(); }, 350);
    return () => clearTimeout(timer);
  }, [hydrated, ram, javaPath, gameDir, instances, activeInstanceId, closeOnLaunch, persistConfig]);

  // Refresh installed versions whenever version picker opens or gameDir changes
  useEffect(() => {
    if (hydrated && isTauriRuntime() && gameDir && versionOpen) {
      getInstalledVersions(gameDir).then(setInstalledVersions).catch(() => {});
    }
  }, [hydrated, gameDir, versionOpen]);

  // Fetch loader versions when loader or MC version changes
  useEffect(() => {
    if (!isTauriRuntime() || selectedLoader === "Vanilla" || !selectedVersion) {
      setLoaderVersions([]);
      setLoaderVersion("");
      return;
    }
    let cancelled = false;
    getLoaderVersions(selectedLoader.toLowerCase(), selectedVersion)
      .then(list => {
        if (cancelled) return;
        const ids = list.map(item => item.id);
        setLoaderVersions(ids);
        setLoaderVersion(prev => (ids.includes(prev) ? prev : activeInstance.loader_version && ids.includes(activeInstance.loader_version) ? activeInstance.loader_version : ids[0] ?? ""));
      })
      .catch(e => {
        if (!cancelled) {
          writeLog("WARN", `Ошибка получения версий ${selectedLoader}: ${String(e)}`);
          setLoaderVersions([]);
          setLoaderVersion("");
        }
      });
    return () => { cancelled = true; };
  }, [selectedLoader, selectedVersion, activeInstance.loader_version, writeLog]);

  // Refresh installed mods for active instance
  const refreshInstalledMods = useCallback(async () => {
    if (!isTauriRuntime() || !activeInstanceDir) return;
    setModsLoading(true);
    try {
      const list = await getInstalledMods(activeInstanceDir, selectedVersion, selectedLoader.toLowerCase());
      setInstalledMods(list);
      setSelectedMods(prev => prev.filter(f => list.some(m => m.file_name === f)));
    } catch (e) {
      writeLog("ERROR", `Ошибка чтения модов: ${String(e)}`);
    } finally {
      setModsLoading(false);
    }
  }, [activeInstanceDir, selectedVersion, selectedLoader, writeLog]);

  useEffect(() => {
    if (hydrated && (screen === "home" || screen === "mods")) {
      void refreshInstalledMods();
    }
  }, [hydrated, screen, refreshInstalledMods]);

  // Item 4: Tauri native drag-and-drop for .jar files
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;

    getCurrentWindow().onDragDropEvent(async (event) => {
      const payload = event.payload;
      if (payload.type === "enter" || payload.type === "over") {
        setIsDraggingFiles(true);
      } else if (payload.type === "leave") {
        setIsDraggingFiles(false);
      } else if (payload.type === "drop") {
        setIsDraggingFiles(false);
        const jars = payload.paths.filter(p => p.toLowerCase().endsWith(".jar"));
        if (!jars.length) {
          setNotice("Перетащите файлы с расширением .jar.");
          return;
        }
        let added = 0;
        for (const jarPath of jars) {
          try {
            await installLocalMod(activeInstanceDir, jarPath);
            added++;
          } catch (e) {
            writeLog("ERROR", `Ошибка установки ${jarPath}: ${String(e)}`);
          }
        }
        if (added > 0) {
          setNotice(`Добавлено модов в «${activeInstance.name}»: ${added}.`);
          await refreshInstalledMods();
        }
      }
    }).then(fn => {
      if (disposed) {
        fn();
      } else {
        unlisten = fn;
      }
    }).catch(() => {});

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [activeInstanceDir, activeInstance.name, refreshInstalledMods, writeLog]);

  // Refresh installed catalog state across mods/shaderpacks/resourcepacks/datapacks/modpacks
  const refreshCatalogInstalled = useCallback(async () => {
    if (!isTauriRuntime() || !minecraftGameDir) return;
    try {
      const state = await getInstalledCatalogState(minecraftGameDir, activeInstance.id);
      setCatalogInstalled(state);
    } catch {
      // ignore read errors
    }
  }, [minecraftGameDir, activeInstance.id]);

  useEffect(() => {
    if (hydrated && screen === "catalog") {
      void refreshCatalogInstalled();
    }
  }, [hydrated, screen, refreshCatalogInstalled]);

  // Background prefetch first page of popular mods, shaders, and resourcepacks
  useEffect(() => {
    if (!hydrated || !isTauriRuntime()) return;
    const prefetchTypes: ContentCategory[] = ["mod", "shader", "resourcepack"];
    const timer = window.setTimeout(() => {
      for (const ptype of prefetchTypes) {
        const key = makeCatalogCacheKey(ptype, "", "relevance", 0);
        void searchModrinthMods({
          query: "",
          mcVersion: selectedVersion,
          loader: selectedLoader.toLowerCase(),
          sort: "relevance",
          limit: 30,
          offset: 0,
          projectType: ptype,
        })
          .then(hits => {
            writeCatalogCache(key, hits);
          })
          .catch(() => {
            // silent prefetch failure
          });
      }
    }, 600);
    return () => clearTimeout(timer);
  }, [hydrated, selectedVersion, selectedLoader]);

  // Modrinth search with Stale-While-Revalidate cache (memory + localStorage)
  const runModrinthSearch = useCallback(async (opts?: { forceLoading?: boolean }) => {
    if (!isTauriRuntime()) return;
    const query = catalogSearch.trim();
    const sortIdx = sortToIndex[sort];
    const cacheKey = makeCatalogCacheKey(category, query, sortIdx, 0);
    const cached = readCatalogCache(cacheKey);
    const reqSeq = ++catalogReqSeqRef.current;

    if (cached && !opts?.forceLoading) {
      setCatalogResults(cached);
      setCatalogLoading(false);
      setCatalogRevalidating(true);
    } else {
      setCatalogLoading(true);
      setCatalogRevalidating(false);
      if (!cached) {
        setCatalogResults([]);
      }
    }
    setCatalogError(null);

    try {
      const hits = await searchModrinthMods({
        query,
        mcVersion: selectedVersion,
        loader: selectedLoader.toLowerCase(),
        sort: sortIdx,
        limit: 30,
        offset: 0,
        projectType: category,
      });
      writeCatalogCache(cacheKey, hits);
      if (catalogReqSeqRef.current === reqSeq) {
        setCatalogResults(hits);
      }
    } catch (e) {
      if (catalogReqSeqRef.current === reqSeq && !cached) {
        const msg = String(e);
        setCatalogError(msg);
        writeLog("ERROR", `Ошибка поиска Modrinth: ${msg}`);
      } else if (catalogReqSeqRef.current === reqSeq) {
        writeLog("WARN", `Не удалось обновить каталог Modrinth (показан кэш): ${String(e)}`);
      }
    } finally {
      if (catalogReqSeqRef.current === reqSeq) {
        setCatalogLoading(false);
        setCatalogRevalidating(false);
      }
    }
  }, [catalogSearch, selectedVersion, selectedLoader, sort, category, writeLog]);

  useEffect(() => {
    if (!hydrated || screen !== "catalog" || activeProject) return;
    const query = catalogSearch.trim();
    const cacheKey = makeCatalogCacheKey(category, query, sortToIndex[sort], 0);
    const cached = readCatalogCache(cacheKey);
    if (cached) {
      setCatalogResults(cached);
      setCatalogLoading(false);
      setCatalogError(null);
    }
    const delay = query.length > 0 ? 220 : 0;
    const timer = window.setTimeout(() => { void runModrinthSearch(); }, delay);
    return () => clearTimeout(timer);
  }, [hydrated, screen, activeProject, catalogSearch, category, sort, runModrinthSearch]);

  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(""), 4200);
    return () => clearTimeout(timer);
  }, [notice]);

  useEffect(() => {
    if (!accountOpen) return;
    const outside = (event: PointerEvent) => { if (accountBox.current && !event.composedPath().includes(accountBox.current)) setAccountOpen(false); };
    document.addEventListener("pointerdown", outside);
    return () => document.removeEventListener("pointerdown", outside);
  }, [accountOpen]);

  useEffect(() => {
    if (!versionOpen) return;
    versionBox.current?.querySelector<HTMLInputElement>("input")?.focus();
    const outside = (event: PointerEvent) => { if (versionBox.current && !event.composedPath().includes(versionBox.current)) setVersionOpen(false); };
    document.addEventListener("pointerdown", outside);
    return () => document.removeEventListener("pointerdown", outside);
  }, [versionOpen]);

  useLayoutEffect(() => {
    if (!versionOpen) return;
    const anchor = versionBox.current;
    const workspaceEl = workspaceRef.current;
    const panel = versionPopover.current;
    if (!anchor || !workspaceEl || !panel) return;
    const fit = () => {
      const a = anchor.getBoundingClientRect();
      const w = workspaceEl.getBoundingClientRect();
      const width = Math.min(440, w.width - 32);
      const left = Math.max(w.left + 16, Math.min(a.right - width, w.right - 16 - width));
      panel.style.width = `${width}px`;
      panel.style.left = `${left - a.left}px`;
      panel.style.maxHeight = `${Math.max(96, a.top - w.top - 16)}px`;
    };
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(workspaceEl);
    observer.observe(anchor);
    return () => observer.disconnect();
  }, [versionOpen, collapsed]);

  const activeAccount = accounts.find(a => a.uuid === activeUuid) ?? accounts[0] ?? null;
  const activeJavaInfo = javaList.find(j => j.path === javaPath);
  const versionName = `${selectedLoader} ${selectedVersion}`;

  const go = (next: Screen) => {
    if (next !== "catalog") setActiveProject(null);
    setScreen(next);
    setAccountOpen(false);
    setVersionOpen(false);
    if (window.matchMedia("(max-width: 639px)").matches) setCollapsed(true);
  };

  const closeVersion = () => { setVersionOpen(false); versionTrigger.current?.focus(); };

  async function handleOpenGameFolder() {
    if (!isTauriRuntime() || !gameDir) return;
    try { await openGameFolder(gameDir); } catch (e) { setNotice(`Не удалось открыть папку: ${String(e)}`); }
  }

  async function handleOpenInstanceFolder() {
    if (!isTauriRuntime() || !activeInstanceDir) return;
    try { await openGameFolder(joinPath(activeInstanceDir, "mods")); } catch (e) { setNotice(`Не удалось открыть папку сборки: ${String(e)}`); }
  }

  async function syncProfilesDirForGameDir(nextDir: string) {
    const trimmed = nextDir.trim();
    if (!trimmed) return;
    const nextProfilesDir = await getProfilesDir(trimmed);
    setProfilesDir(nextProfilesDir);
    await ensureProfileModsDir(trimmed, activeInstance.id);
  }

  async function handlePickGameDir() {
    if (!isTauriRuntime()) return;
    try {
      const picked = await pickFolder(gameDir || undefined);
      if (picked) {
        setGameDir(picked);
        await syncProfilesDirForGameDir(picked);
        await persistConfig({ game_dir: picked });
        setNotice(`Папка игры изменена: ${picked}`);
      }
    } catch (e) {
      setNotice(`Ошибка выбора папки: ${String(e)}`);
    }
  }

  async function handlePickJavaFile() {
    if (!isTauriRuntime()) return;
    try {
      const picked = await pickJavaFile(javaPath || undefined);
      if (picked) {
        setJavaPath(picked);
        await persistConfig({ java_path: picked });
        setNotice(`Выбрана Java: ${picked}`);
      }
    } catch (e) {
      setNotice(`Ошибка выбора Java: ${String(e)}`);
    }
  }

  function openCreateInstanceModal() {
    setEditingInstanceId(null);
    setInstanceDraft({ name: "", icon: "cube", mc_version: selectedVersion, loader: selectedLoader });
    setModal("pack");
  }

  function openEditInstanceModal(inst: InstanceProfile) {
    const instLoader = (loaders.find(l => l.toLowerCase() === inst.loader.toLowerCase()) ?? "Vanilla") as Loader;
    setEditingInstanceId(inst.id);
    setInstanceDraft({
      name: inst.name,
      icon: (inst.icon as IconName) || "cube",
      mc_version: inst.mc_version,
      loader: instLoader,
    });
    setModal("pack");
  }

  function handleSaveInstance(e: FormEvent) {
    e.preventDefault();
    const name = instanceDraft.name.trim();
    if (!name) return;
    if (editingInstanceId) {
      const nextLoader = instanceDraft.loader.toLowerCase();
      setInstances(prev => {
        const next = prev.map(inst => {
          if (inst.id !== editingInstanceId) return inst;
          const versionChanged = inst.mc_version !== instanceDraft.mc_version || inst.loader.toLowerCase() !== nextLoader;
          return {
            ...inst,
            name,
            icon: instanceDraft.icon,
            mc_version: instanceDraft.mc_version,
            loader: nextLoader,
            loader_version: versionChanged ? "" : inst.loader_version,
          };
        });
        void persistConfig({ instances: next });
        return next;
      });
      setModal(null);
      setEditingInstanceId(null);
      setNotice(`Сборка «${name}» обновлена.`);
      writeLog("INFO", `Обновлена сборка «${name}» (${instanceDraft.loader} ${instanceDraft.mc_version}).`);
      return;
    }
    const newInst: InstanceProfile = {
      id: `${name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "pack"}-${Date.now().toString(36)}`,
      name,
      icon: instanceDraft.icon,
      mc_version: instanceDraft.mc_version,
      loader: instanceDraft.loader.toLowerCase(),
      loader_version: "",
    };
    const nextInstances = [...instances, newInst];
    setInstances(nextInstances);
    setActiveInstanceId(newInst.id);
    setSelectedMods([]);
    void persistConfig({ instances: nextInstances, active_instance_id: newInst.id });
    setModal(null);
    setNotice(`Создана сборка «${name}».`);
    writeLog("INFO", `Создана сборка «${name}» (${instanceDraft.loader} ${instanceDraft.mc_version}).`);
  }

  function handleConfirmDeleteInstance() {
    if (instances.length <= 1) {
      setModal(null);
      return;
    }
    const removed = activeInstance;
    const nextInstances = instances.filter(i => i.id !== removed.id);
    const nextActiveId = nextInstances[0].id;
    setInstances(nextInstances);
    setActiveInstanceId(nextActiveId);
    setSelectedMods([]);
    void persistConfig({ instances: nextInstances, active_instance_id: nextActiveId });
    setModal(null);
    setNotice(`Сборка «${removed.name}» удалена.`);
    writeLog("INFO", `Удалена сборка «${removed.name}» (${removed.id}).`);
  }

  async function handleDownloadOnly() {
    if (isLaunchingRef.current) return;
    if (!isTauriRuntime()) {
      setNotice("Загрузка доступна только в десктопном приложении Tauri.");
      return;
    }

    isLaunchingRef.current = true;
    setAccountOpen(false);
    setVersionOpen(false);
    setIsLaunching(true);
    setDownloadProgress({ stage: "prepare", file: selectedVersion, current: 0, total: 1, percent: 0 });
    writeLog("INFO", `Загрузка ${versionName}...`);

    try {
      await downloadMinecraftVersion(selectedVersion, gameDir);

      if (selectedLoader !== "Vanilla") {
        let resolvedLoaderVer = loaderVersion;
        if (!resolvedLoaderVer) {
          const available = await getLoaderVersions(selectedLoader.toLowerCase(), selectedVersion);
          resolvedLoaderVer = available[0]?.id ?? "";
        }
        if (!resolvedLoaderVer) {
          throw new Error(`Не найдена версия ${selectedLoader} для Minecraft ${selectedVersion}`);
        }
        setLoaderVersion(resolvedLoaderVer);
        updateActiveInstance({ loader_version: resolvedLoaderVer });
        writeLog("INFO", `Установка ${selectedLoader} ${resolvedLoaderVer}...`);
        await installLoader(selectedLoader.toLowerCase(), selectedVersion, resolvedLoaderVer, gameDir);
      }

      const refreshed = await getInstalledVersions(gameDir);
      setInstalledVersions(refreshed);
      setNotice(`Версия ${versionName} загружена и готова к запуску.`);
      writeLog("INFO", `Версия ${versionName} успешно загружена.`);
    } catch (e) {
      const msg = String(e);
      writeLog("ERROR", msg);
      setNotice(`Ошибка загрузки: ${msg}`);
      setModal("console");
    } finally {
      clearLaunchHold();
    }
  }

  async function handleLaunch() {
    if (isLaunchingRef.current) return;
    if (!isTauriRuntime()) {
      setNotice("Запуск доступен только в десктопном приложении Tauri.");
      return;
    }
    if (!activeAccount) {
      setNotice("Добавьте или выберите аккаунт перед запуском.");
      setAccountOpen(true);
      setAccountView("add");
      return;
    }
    if (!javaPath) {
      setNotice("Укажите путь к Java в настройках.");
      go("settings");
      return;
    }

    // Synchronous double-click lock before any async work or state batching
    isLaunchingRef.current = true;
    if (launchHoldTimerRef.current !== null) {
      window.clearTimeout(launchHoldTimerRef.current);
      launchHoldTimerRef.current = null;
    }

    const fastVersionId = findInstalledVersionId(
      selectedLoader,
      selectedVersion,
      loaderVersion,
      installedVersions
    );

    // Instant visual feedback in parallel with JVM process spawn
    setAccountOpen(false);
    setVersionOpen(false);
    setIsLaunching(true);
    setDownloadProgress({
      stage: "Запуск Minecraft...",
      file: fastVersionId ?? versionName,
      current: 1,
      total: 1,
      percent: 100,
    });
    writeLog("INFO", `Запуск ${fastVersionId ?? versionName} (${ram} МБ ОЗУ)...`);

    const launchPromise = fastVersionId
      ? launchMinecraft({
          javaPath,
          versionId: fastVersionId,
          gameDir,
          instanceDir: activeInstanceDir || null,
          instanceId: activeInstance.id,
          instanceName: activeInstance.name,
          username: activeAccount.username,
          uuid: activeAccount.uuid,
          accessToken: activeAccount.access_token,
          accountType: activeAccount.account_type,
          ramMb: ram,
        })
      : null;

    let keepLaunchHold = false;
    try {
      if (launchPromise && fastVersionId) {
        try {
          await launchPromise;
          setNotice(`Minecraft ${fastVersionId} запущен.`);
          keepLaunchHold = true;
          launchHoldTimerRef.current = window.setTimeout(() => {
            clearLaunchHold();
          }, LAUNCH_MIN_HOLD_MS);
          if (closeOnLaunch) {
            await minimizeLauncherWindow();
          }
          return;
        } catch (fastErr) {
          writeLog("WARN", `Быстрый запуск не удался, проверяем файлы: ${String(fastErr)}`);
        }
      }

      setDownloadProgress({ stage: "Подготовка файлов...", file: versionName, current: 0, total: 1, percent: 0 });
      await downloadMinecraftVersion(selectedVersion, gameDir);

      let targetVersionId = selectedVersion;
      if (selectedLoader !== "Vanilla") {
        let resolvedLoaderVer = loaderVersion;
        if (!resolvedLoaderVer) {
          const available = await getLoaderVersions(selectedLoader.toLowerCase(), selectedVersion);
          resolvedLoaderVer = available[0]?.id ?? "";
        }
        if (!resolvedLoaderVer) {
          throw new Error(`Не найдена версия ${selectedLoader} для Minecraft ${selectedVersion}`);
        }
        setLoaderVersion(resolvedLoaderVer);
        updateActiveInstance({ loader_version: resolvedLoaderVer });
        writeLog("INFO", `Установка ${selectedLoader} ${resolvedLoaderVer}...`);
        await installLoader(selectedLoader.toLowerCase(), selectedVersion, resolvedLoaderVer, gameDir);
        targetVersionId = resolveLaunchVersionId(selectedLoader, selectedVersion, resolvedLoaderVer);
      }

      getInstalledVersions(gameDir).then(setInstalledVersions).catch(() => {});

      setDownloadProgress({ stage: "Запуск Minecraft...", file: targetVersionId, current: 1, total: 1, percent: 100 });
      writeLog("INFO", `Запуск Minecraft (${targetVersionId}) от имени ${activeAccount.username}...`);
      await launchMinecraft({
        javaPath,
        versionId: targetVersionId,
        gameDir,
        instanceDir: activeInstanceDir || null,
        instanceId: activeInstance.id,
        instanceName: activeInstance.name,
        username: activeAccount.username,
        uuid: activeAccount.uuid,
        accessToken: activeAccount.access_token,
        accountType: activeAccount.account_type,
        ramMb: ram,
      });

      setNotice(`Minecraft ${targetVersionId} запущен.`);
      keepLaunchHold = true;
      launchHoldTimerRef.current = window.setTimeout(() => {
        clearLaunchHold();
      }, LAUNCH_MIN_HOLD_MS);
      if (closeOnLaunch) {
        await minimizeLauncherWindow();
      }
    } catch (e) {
      const msg = String(e);
      writeLog("ERROR", msg);
      setNotice(`Ошибка запуска: ${msg}`);
      setModal("console");
    } finally {
      if (!keepLaunchHold) {
        clearLaunchHold();
      }
    }
  }

  // Optimistic single-mod toggle
  async function toggleOneMod(mod: ModInfo, forceEnabled?: boolean) {
    if (!isTauriRuntime()) return;
    const nextEnabled = forceEnabled ?? !mod.enabled;
    if (mod.enabled === nextEnabled) return;

    const prevEnabled = mod.enabled;
    const prevFileName = mod.file_name;
    const optimisticFileName = prevEnabled
      ? `${prevFileName}.disabled`
      : prevFileName.replace(/\.disabled$/, "");

    setInstalledMods(list =>
      list.map(m =>
        m.file_name === prevFileName
          ? { ...m, enabled: nextEnabled, file_name: optimisticFileName }
          : m
      )
    );
    setSelectedMods(list =>
      list.map(f => (f === prevFileName ? optimisticFileName : f))
    );

    try {
      await toggleModApi(activeInstanceDir, prevFileName);
    } catch (e) {
      setInstalledMods(list =>
        list.map(m =>
          m.file_name === optimisticFileName
            ? { ...m, enabled: prevEnabled, file_name: prevFileName }
            : m
        )
      );
      setSelectedMods(list =>
        list.map(f => (f === optimisticFileName ? prevFileName : f))
      );
      setNotice(`Ошибка переключения мода: ${String(e)}`);
    }
  }

  // Multi-select: flipping any selected card's switch syncs the whole selection
  async function handleToggleMod(mod: ModInfo) {
    const selected = new Set(selectedMods);
    if (selected.size > 1 && selected.has(mod.file_name)) {
      const nextEnabled = !mod.enabled;
      const snapshot = installedMods.filter(m => selected.has(m.file_name));
      for (const item of snapshot) {
        await toggleOneMod(item, nextEnabled);
      }
      return;
    }
    await toggleOneMod(mod);
  }

  async function handleBulkDelete() {
    if (!isTauriRuntime()) return;
    const targets = [...selectedMods];
    for (const fileName of targets) {
      try {
        await deleteMod(activeInstanceDir, fileName);
      } catch (e) {
        writeLog("ERROR", `Ошибка удаления ${fileName}: ${String(e)}`);
      }
    }
    setSelectedMods([]);
    setModal(null);
    setNotice(`Удалено модов: ${targets.length}.`);
    await refreshInstalledMods();
  }

  async function handleConfirmDelete() {
    if (!pendingDelete || !isTauriRuntime()) return;
    try {
      await deleteMod(activeInstanceDir, pendingDelete.file_name);
      setInstalledMods(list => list.filter(m => m.file_name !== pendingDelete.file_name));
      setSelectedMods(list => list.filter(f => f !== pendingDelete.file_name));
      setNotice(`Мод «${pendingDelete.name}» удалён.`);
      setPendingDelete(null);
      setModal(null);
    } catch (e) {
      setNotice(`Ошибка удаления: ${String(e)}`);
    }
  }

  async function handlePickLocalMods() {
    if (!isTauriRuntime()) return;
    try {
      const files = await pickModFiles();
      if (!files.length) return;
      let added = 0;
      for (const filePath of files) {
        try {
          await installLocalMod(activeInstanceDir, filePath);
          added++;
        } catch (e) {
          writeLog("ERROR", `Ошибка установки ${filePath}: ${String(e)}`);
        }
      }
      if (added > 0) {
        setNotice(`Добавлено модов: ${added}.`);
        await refreshInstalledMods();
      }
    } catch (e) {
      setNotice(`Ошибка выбора файлов: ${String(e)}`);
    }
  }

  async function openInstallPicker(project: ModrinthProject, ptype: ContentCategory = category) {
    if (!isTauriRuntime()) return;
    setInstallPicker({
      project,
      projectType: ptype,
      versions: [],
      supportsCurrent: false,
      loading: true,
      worlds: [],
      selectedWorld: "",
    });
    setModal("install-mod");
    try {
      const [forCurrent, all, worlds] = await Promise.all([
        getModrinthVersions(project.project_id, selectedVersion, selectedLoader.toLowerCase(), ptype).catch(() => [] as ModrinthVersionInfo[]),
        getModrinthVersions(project.project_id, "", selectedLoader.toLowerCase(), ptype).catch(() => [] as ModrinthVersionInfo[]),
        ptype === "datapack" && minecraftGameDir
          ? getMinecraftWorlds(minecraftGameDir).catch(() => [] as string[])
          : Promise.resolve([] as string[]),
      ]);
      setInstallPicker({
        project,
        projectType: ptype,
        versions: all,
        supportsCurrent: forCurrent.length > 0,
        loading: false,
        worlds,
        selectedWorld: worlds[0] ?? "",
      });
    } catch (e) {
      writeLog("ERROR", `Ошибка загрузки версий ${project.title}: ${String(e)}`);
      setInstallPicker(prev => prev ? { ...prev, loading: false } : prev);
    }
  }

  async function handleInstallModrinth(
    project: ModrinthProject,
    opts?: { versionId?: string; mcVersion?: string; worldName?: string; projectType?: ContentCategory }
  ) {
    if (!isTauriRuntime()) return;
    const ptype = opts?.projectType ?? category;
    setInstallingIds(prev => ({ ...prev, [project.project_id]: true }));
    setModal(null);
    setInstallPicker(null);
    try {
      if (ptype === "modpack") {
        const res = await installModrinthModpack({
          projectId: project.project_id,
          versionId: opts?.versionId ?? null,
          mcVersion: opts?.mcVersion ?? selectedVersion,
          gameDir: minecraftGameDir,
        });
        const nextInstances = [...instances, res.instance];
        setInstances(nextInstances);
        setActiveInstanceId(res.instance.id);
        setSelectedMods([]);
        await persistConfig({
          instances: nextInstances,
          active_instance_id: res.instance.id,
        });
        setNotice(`Сборка «${res.instance.name}» создана (${res.installed_files.length} файлов).`);
        writeLog(
          "INFO",
          `Modrinth (modpack): создан профиль «${res.instance.name}» (${res.instance.loader} ${res.instance.mc_version}), файлов: ${res.installed_files.length}`
        );
        await Promise.all([refreshInstalledMods(), refreshCatalogInstalled()]);
        return;
      }

      const files = await installModrinthMod({
        projectId: project.project_id,
        mcVersion: opts?.mcVersion ?? selectedVersion,
        loader: selectedLoader.toLowerCase(),
        gameDir: minecraftGameDir,
        projectType: ptype,
        versionId: opts?.versionId ?? null,
        instanceId: ptype === "mod" ? activeInstance.id : null,
        worldName: ptype === "datapack" ? (opts?.worldName?.trim() || null) : null,
      });
      const destNote = ptype === "datapack" && opts?.worldName
        ? ` → мир «${opts.worldName}»`
        : "";
      setNotice(`Установлено${destNote}: ${files.join(", ")}`);
      writeLog("INFO", `Modrinth (${ptype}): установлено${destNote} ${files.join(", ")}`);
      if (ptype === "mod") {
        await refreshInstalledMods();
      }
      await refreshCatalogInstalled();
    } catch (e) {
      const msg = String(e);
      writeLog("ERROR", `Ошибка установки ${project.title}: ${msg}`);
      setNotice(`Ошибка установки ${project.title}: ${msg}`);
    } finally {
      setInstallingIds(prev => ({ ...prev, [project.project_id]: false }));
      setDownloadProgress(null);
    }
  }

  async function handleAddOffline(event: FormEvent) {
    event.preventDefault();
    const name = nickname.trim();
    if (!/^[A-Za-z0-9_]{3,16}$/.test(name)) return;
    try {
      const account = await addOfflineAccount(name);
      const cfg = await loadConfig();
      setAccounts(cfg.accounts);
      setActiveUuid(account.uuid);
      setNickname("");
      setAccountView("list");
      setNotice(`Аккаунт ${account.username} добавлен.`);
    } catch (e) {
      setNotice(`Ошибка создания аккаунта: ${String(e)}`);
    }
  }

  async function handleSwitchAccount(uuid: string) {
    try {
      const cfg = await setActiveAccount(uuid);
      setAccounts(cfg.accounts);
      setActiveUuid(cfg.active_account_uuid);
    } catch (e) {
      setNotice(`Ошибка выбора аккаунта: ${String(e)}`);
    }
  }

  async function handleRemoveAccount(uuid: string) {
    try {
      const cfg = await removeAccount(uuid);
      setAccounts(cfg.accounts);
      setActiveUuid(cfg.active_account_uuid);
    } catch (e) {
      setNotice(`Ошибка удаления аккаунта: ${String(e)}`);
    }
  }

  const handleOpenMicrosoftOAuth = useCallback(async () => {
    if (!isTauriRuntime()) {
      setNotice("Вход Microsoft доступен только в десктопном приложении.");
      return;
    }
    if (msAuthBusy) return;
    setMsAuthBusy(true);
    setAccountOpen(false);
    writeLog("INFO", "Открыто встроенное окно входа Microsoft...");
    try {
      const account = await startMicrosoftOauth();
      const cfg = await loadConfig();
      setAccounts(cfg.accounts);
      setActiveUuid(account.uuid);
      setAccountView("list");
      setNotice(`Выполнен вход: ${account.username}`);
      writeLog("INFO", `Добавлен Microsoft-аккаунт: ${account.username}`);
    } catch (e) {
      const msg = String(e);
      setNotice(`Ошибка входа Microsoft: ${msg}`);
      writeLog("ERROR", `Ошибка входа Microsoft: ${msg}`);
    } finally {
      setMsAuthBusy(false);
    }
  }, [msAuthBusy, writeLog]);

  async function handleAutoFindJava() {
    if (!isTauriRuntime()) return;
    try {
      const list = await findJavaInstallations();
      setJavaList(list);
      const best = pickBestJava(list);
      if (best) {
        setJavaPath(best.path);
        setNotice(`Выбрана Java ${best.version}: ${best.path}`);
      } else {
        setNotice("Java не найдена на компьютере.");
      }
    } catch (e) {
      setNotice(`Ошибка поиска Java: ${String(e)}`);
    }
  }

  const isVersionInstalled = useCallback((loader: Loader, mcVer: string): boolean => {
    if (loader === "Vanilla") {
      return installedVersions.includes(mcVer);
    }
    const lower = loader.toLowerCase();
    return installedVersions.some(id => {
      const lowId = id.toLowerCase();
      return lowId.includes(mcVer.toLowerCase()) && lowId.includes(lower);
    });
  }, [installedVersions]);

  const versionQuery = versionSearch.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const availableMcList = mcVersions.length > 0
    ? mcVersions.filter(v => {
        if (v.type_ === "release") return true;
        if (v.type_ === "snapshot") return flags.snapshots;
        return flags.historical;
      }).map(v => v.id)
    : fallbackReleases;

  const versionRows = (versionQuery.length ? loaders : [loaderFilter])
    .flatMap(loader =>
      availableMcList
        .filter(version => versionQuery.every(word => `${loader} ${version}`.toLowerCase().includes(word)))
        .slice(0, 60)
        .map(version => ({ loader, version, installed: isVersionInstalled(loader, version) }))
    )
    .sort((a, b) => Number(b.installed) - Number(a.installed));

  const filteredInstalledMods = installedMods.filter(m =>
    m.name.toLowerCase().includes(modSearch.trim().toLowerCase()) ||
    m.file_name.toLowerCase().includes(modSearch.trim().toLowerCase())
  );

  const visibleSelectedCount = filteredInstalledMods.filter(m => selectedMods.includes(m.file_name)).length;
  const allVisibleSelected = filteredInstalledMods.length > 0 && visibleSelectedCount === filteredInstalledMods.length;
  const instanceOptions = instances.map(i => {
    const loaderLabel = loaders.find(l => l.toLowerCase() === i.loader.toLowerCase()) ?? i.loader;
    return {
      value: i.id,
      label: i.name,
      sublabel: `${loaderLabel} • ${i.mc_version}`,
    };
  });

  const sidebarLabel = collapsed ? "Развернуть боковую панель" : "Свернуть боковую панель";
  const pct = Math.min(100, Math.max(0, Math.round(downloadProgress?.percent ?? 0)));
  const isIndeterminateLaunch = isLaunching && (!downloadProgress || downloadProgress.stage.endsWith("...") || downloadProgress.stage === "prepare");
  const launchLabel = isIndeterminateLaunch
    ? (downloadProgress?.stage || "Запуск...")
    : downloadProgress
      ? `${downloadProgress.stage}: ${pct}%`
      : "Запуск...";

  return <main data-theme={theme} style={accentTokens(accent, theme === "light")} className="flex h-screen w-screen overflow-hidden bg-canvas text-ink [&_button]:max-w-full [&_button]:whitespace-nowrap [&_h1]:font-medium [&_h2]:font-medium [&_h3]:font-medium">
    <div className="relative flex h-full w-full overflow-hidden bg-frame">
      {snow && <Snowfall/>}
      {starting && <div className="pointer-events-none absolute inset-x-0 top-0 z-40 h-[2px] overflow-hidden"><div className="h-full w-[32%] animate-[startup_1s_ease-in-out_infinite] bg-accent"/></div>}

      <aside className={`relative z-20 flex shrink-0 flex-col gap-4 border-r border-divider bg-frame py-4 transition-[width,padding] duration-200 ${collapsed ? "w-[60px] px-[7px]" : "w-[215px] px-4 max-sm:absolute max-sm:inset-y-0 max-sm:left-0"}`} aria-label="Боковая панель">
        <div data-tauri-drag-region className={`flex h-8 shrink-0 items-center gap-2 ${collapsed ? "justify-center" : "justify-start"}`}>
          <span data-tauri-drag-region className="flex size-8 shrink-0 items-center justify-center">
            <AccentLogo accentColor={accent} className="h-full w-full" />
          </span>
          {!collapsed && <span data-tauri-drag-region className="overflow-hidden whitespace-nowrap text-[17px] font-bold tracking-[-0.04em]">LVLauncher</span>}
        </div>
        <div className={`-my-2 flex h-11 shrink-0 items-center gap-2 ${collapsed ? "justify-center" : "justify-end"}`}>
          {!collapsed && <span aria-hidden="true" className="h-px flex-1 bg-divider"/>}
          <button className={iconButton} aria-label={sidebarLabel} aria-expanded={!collapsed} onClick={() => setCollapsed(value => !value)}>
            <span className={`grid size-6 place-items-center rounded-md border border-edge bg-frame transition-transform ${collapsed ? "" : "rotate-180"}`}><Icon name="chevron" size={13}/></span>
          </button>
        </div>
        <nav aria-label="Разделы лаунчера" className="min-h-0 flex-1 space-y-1 overflow-x-hidden overflow-y-auto py-0.5">
          {navigation.map(item => {
            const updateDot = item.id === "settings" && updateStatus === "available";
            return <button key={item.id} aria-label={item.name} aria-current={screen === item.id ? "page" : undefined} onClick={() => go(item.id)} className={`relative flex min-h-11 w-full items-center gap-2.5 overflow-hidden rounded-[9px] text-sm font-medium ${collapsed ? "justify-center px-1" : "justify-start px-2.5"} ${screen === item.id ? selectedClass : "text-muted hover:bg-hover hover:text-ink"}`}>
              <Icon name={item.icon} size={17}/>
              {!collapsed && <>
                <span className="whitespace-nowrap">{item.name}</span>
                {item.id === "mods" && <span className={`${tag} ml-auto px-1.5 py-0.5 font-mono`}>{installedMods.length}</span>}
                {updateDot && <span className="ml-auto size-2 shrink-0 rounded-full bg-accent" aria-label="Доступно обновление"/>}
              </>}
              {collapsed && updateDot && <span className="absolute right-1.5 top-1.5 size-2 rounded-full bg-accent" aria-hidden="true"/>}
            </button>;
          })}
        </nav>
        <div className="shrink-0 border-t border-divider pt-2">
          <button className={`flex min-h-11 w-full items-center gap-2.5 rounded-[9px] text-sm font-medium text-muted hover:bg-hover hover:text-ink ${collapsed ? "justify-center px-1" : "justify-start px-2.5"}`} aria-label="Отладка" onClick={() => setModal("console")}><Icon name="terminal" size={17}/>{!collapsed && <span>Отладка</span>}</button>
          <button className={`flex min-h-11 w-full items-center gap-2.5 overflow-hidden rounded-[9px] text-sm font-medium text-muted hover:bg-hover hover:text-ink ${collapsed ? "justify-center px-1" : "justify-start px-2.5"}`} aria-label="Папка игры" onClick={() => void handleOpenGameFolder()}><Icon name="folder" size={17}/>{!collapsed && <span className="whitespace-nowrap">Папка игры</span>}</button>
        </div>
      </aside>

      <div ref={workspaceRef} className={`flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-carbon ${collapsed ? "" : "max-sm:ml-[60px]"}`}>
        <header data-tauri-drag-region className="flex h-12 shrink-0 select-none items-center justify-between gap-2 border-b border-divider pl-4 pr-1">
          <div data-tauri-drag-region className="flex min-w-0 flex-1 items-center gap-2 text-sm">
            <span data-tauri-drag-region className="text-muted"><Icon name={navigation.find(item => item.id === screen)!.icon} size={15}/></span>
            <h1 data-tauri-drag-region className="truncate">{navigation.find(item => item.id === screen)!.name}</h1>
            {screen === "mods" && <p data-tauri-drag-region className="ml-1 hidden truncate text-muted lg:block">{installedMods.filter(m => m.enabled).length} из {installedMods.length} · {versionName}</p>}
          </div>
          <div className="flex h-full shrink-0 items-center">
            <button className={iconButton} aria-label="Свернуть лаунчер" onClick={handleMinimize}><Icon name="minus" size={14}/></button>
            <button className={iconButton} aria-label="Развернуть лаунчер" onClick={handleToggleMaximize}><svg aria-hidden="true" width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.3"><rect x="1.5" y="1.5" width="9" height="9" rx="1"/></svg></button>
            <button className={iconButton} aria-label="Закрыть лаунчер" onClick={handleClose}><Icon name="x" size={14}/></button>
          </div>
        </header>

        {screen === "home" && <section className="flex min-h-0 flex-1 flex-col overflow-x-hidden overflow-y-auto px-4 pt-4" aria-label="Запуск игры">
          <div className="mb-4 grid flex-1 gap-3 min-[780px]:min-h-[310px] min-[780px]:grid-cols-2 min-[780px]:grid-rows-[minmax(0,1fr)]">
            <div className="flex min-w-0 flex-col gap-3">
              {/* Item 4: Active Instance / Profile Card */}
              <article className={`${surface} flex min-w-0 flex-col`}>
                <div className="flex h-12 shrink-0 items-center justify-between gap-2 border-b border-edge px-3.5">
                  <h2 className="flex items-center gap-2 text-sm font-medium"><span className="text-muted"><Icon name="layers" size={17}/></span>Активная сборка</h2>
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      className="grid size-8 place-items-center rounded-[8px] text-muted hover:bg-hover hover:text-ink"
                      aria-label="Изменить активную сборку"
                      title="Изменить сборку"
                      onClick={() => openEditInstanceModal(activeInstance)}
                    >
                      <Icon name="edit" size={15}/>
                    </button>
                    <button
                      type="button"
                      disabled={instances.length <= 1}
                      className="grid size-8 place-items-center rounded-[8px] text-muted hover:bg-hover hover:text-[#f27979] disabled:opacity-40 disabled:hover:bg-transparent disabled:hover:text-muted"
                      aria-label="Удалить активную сборку"
                      title={instances.length <= 1 ? "Нельзя удалить единственную сборку" : "Удалить сборку"}
                      onClick={() => setModal("delete-pack")}
                    >
                      <Icon name="trash" size={15}/>
                    </button>
                  </div>
                </div>
                <div className="flex flex-col gap-2 p-3.5">
                  <div className="grid min-w-0 grid-cols-[minmax(0,1fr)_44px] items-center gap-1">
                    <Picker
                      label="Активная сборка"
                      compact
                      value={activeInstance.id}
                      options={instanceOptions}
                      onChange={id => { setActiveInstanceId(id); setSelectedMods([]); }}
                      face={<>
                        <span className="grid size-10 shrink-0 place-items-center rounded-lg border border-accent/20 bg-accent/14 text-warm"><Icon name={(activeInstance.icon as IconName) || "cube"} size={22}/></span>
                        <span className="min-w-0 flex-1">
                          <strong className="block truncate text-base font-medium tracking-tight">{activeInstance.name}</strong>
                          <span className="block font-mono text-xs text-muted">{selectedLoader} · {selectedVersion}</span>
                        </span>
                      </>}
                    />
                    <button className={iconButton} aria-label="Открыть папку активной сборки" onClick={() => void handleOpenInstanceFolder()}><Icon name="folder" size={17}/></button>
                  </div>
                  {selectedLoader !== "Vanilla" && loaderVersions.length > 0 && (
                    <Picker
                      label={`Версия ${selectedLoader}`}
                      compact
                      value={loaderVersion}
                      options={loaderVersions.map(v => ({ value: v, label: v }))}
                      onChange={v => { setLoaderVersion(v); updateActiveInstance({ loader_version: v }); }}
                    />
                  )}
                  <button
                    onClick={openCreateInstanceModal}
                    className="flex min-h-10 items-center justify-center gap-2 rounded-[9px] border border-dashed border-edge px-2 text-sm font-medium text-warm hover:bg-hover"
                  >
                    <Icon name="plus" size={15}/>Новая сборка
                  </button>
                </div>
              </article>
              <dl aria-label="Состояние системы" className="mt-auto px-3.5 text-sm">
                <div className="flex min-h-8 items-center justify-between gap-2 border-b border-divider"><dt className="text-muted">Статус</dt><dd role="status" className="flex min-w-0 items-center gap-1.5"><span className={`size-1.5 shrink-0 rounded-full ${starting || isLaunching ? "bg-accent" : "bg-[#6eac82]"}`}/><span className="truncate">{starting ? "Загрузка…" : isLaunching ? "Запуск…" : "Готов"}</span></dd></div>
                <div className="flex min-h-8 items-center justify-between gap-2 border-b border-divider"><dt className="text-muted">Java</dt><dd className="whitespace-nowrap font-mono">{activeJavaInfo ? `Java ${activeJavaInfo.major_version}` : javaPath ? "Выбрана" : "Не найдена"}</dd></div>
                <div className="flex min-h-8 items-center justify-between gap-2"><dt className="text-muted">ОЗУ</dt><dd className="whitespace-nowrap font-mono">{ram} МБ</dd></div>
              </dl>
            </div>
            <article className={`${surface} flex h-64 min-h-0 min-w-0 flex-col min-[780px]:h-auto`}>
              <div className="flex h-12 shrink-0 items-center justify-between gap-2 border-b border-edge px-3.5"><h2 className="flex items-center gap-2 text-sm font-medium"><span className="hidden text-muted min-[420px]:inline"><Icon name="layers" size={17}/></span>Моды <span className={`${tag} font-mono`}>{installedMods.length}</span></h2><button onClick={() => go("mods")} className="inline-flex min-h-11 shrink-0 items-center gap-1 rounded text-sm font-medium text-warm hover:underline">Все моды <Icon name="arrow" size={15}/></button></div>
              <div aria-label="Моды активной сборки" className="min-h-0 flex-1 divide-y divide-edge overflow-x-hidden overflow-y-auto overscroll-contain px-3.5">
                {installedMods.length ? installedMods.map(mod => {
                  const warning = !mod.is_compatible ? `Несовместим с ${selectedLoader} ${selectedVersion}` : "";
                  return <div key={mod.file_name} className="flex min-w-0 items-center gap-2 py-2.5">
                    <Checkbox label={`Мод ${mod.name}`} description={warning || undefined} checked={mod.enabled} onChange={() => void handleToggleMod(mod)}/>
                    <div className="min-w-0 flex-1">
                      <div className="flex min-w-0 items-center gap-1.5">
                        <span className="min-w-0 truncate text-sm font-medium">{mod.name}</span>
                        <CompatibilityBadge warning={warning}/>
                      </div>
                      <p className="truncate text-xs text-muted">{mod.version} · {mod.file_name}</p>
                    </div>
                  </div>;
                }) : <p className="py-4 text-sm text-muted">В сборке «{activeInstance.name}» пока нет модов.</p>}
              </div>
            </article>
          </div>
        </section>}

        {(screen === "home" || isLaunching || downloadProgress) && <footer className={`order-last z-10 flex min-h-[68px] shrink-0 flex-row flex-nowrap items-center gap-3 border-t border-divider bg-dock px-4 py-2 ${screen === "home" ? "" : "justify-end"}`}>
          {screen === "home" && <>
            <div ref={accountBox} className="relative min-w-0 flex-1" onKeyDown={e => { if (e.key === "Escape" && accountOpen) { setAccountOpen(false); accountTrigger.current?.focus(); } }}>
              <button ref={accountTrigger} aria-expanded={accountOpen} onClick={() => { setAccountOpen(!accountOpen); setAccountView("list"); }} className={`${control} h-[46px] w-full justify-start bg-panel px-2.5`}>
                <PlayerAvatar account={activeAccount}/>
                <span className="min-w-0 flex-1 text-left">
                  <strong className="block truncate text-sm leading-4">{activeAccount ? activeAccount.username : "Нет аккаунта"}</strong>
                  <span className="block text-xs text-muted">{activeAccount ? (activeAccount.account_type === "microsoft" ? "Microsoft" : "Офлайн") : "Нажмите для входа"}</span>
                </span>
                <span className="text-muted"><Icon name="down" size={14}/></span>
              </button>
              {accountOpen && <div role="region" aria-label="Управление аккаунтами" className={`${popoverSurface} left-0 h-auto max-h-[min(360px,calc(100dvh-158px))] w-[min(320px,calc(100vw-112px))]`}>
                <div className="flex h-9 shrink-0 items-center gap-1 border-b border-edge [&_button]:h-9">
                  {accountView !== "list" && <button type="button" className={iconButton} onClick={() => setAccountView(accountView === "add" ? "list" : "add")}><Icon name="back"/></button>}
                  <h2 className="min-w-0 flex-1 px-1 text-sm font-medium">{accountView === "list" ? "Аккаунты" : accountView === "add" ? "Добавить аккаунт" : "Офлайн-никнейм"}</h2>
                  {accountView === "list" && <button ref={accountAdd} className={`${iconButton} text-warm`} onClick={() => { setNickname(""); setAccountView("add"); }}><Icon name="plus"/></button>}
                  <button className={iconButton} onClick={() => setAccountOpen(false)}><Icon name="x"/></button>
                </div>
                <div className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto p-1">
                  {accountView === "list" && (accounts.length ? accounts.map(acc => (
                    <div key={acc.uuid} className={`flex items-center rounded-[9px] ${acc.uuid === activeUuid ? selectedClass : ""}`}>
                      <button type="button" onClick={() => void handleSwitchAccount(acc.uuid)} className="flex min-h-11 min-w-0 flex-1 items-center gap-2 rounded-lg px-2 text-left text-sm hover:bg-hover">
                        <PlayerAvatar account={acc} className="size-8"/>
                        <span className="min-w-0 flex-1"><strong className="block truncate font-medium">{acc.username}</strong><span className="block text-xs text-muted">{acc.account_type === "microsoft" ? "Microsoft" : "Офлайн"}</span></span>
                        {acc.uuid === activeUuid && <Icon name="check" size={14}/>}
                      </button>
                      <button className={iconButton} aria-label={`Удалить ${acc.username}`} onClick={() => void handleRemoveAccount(acc.uuid)}><Icon name="trash" size={14}/></button>
                    </div>
                  )) : <p className="p-3 text-sm text-muted">Аккаунтов пока нет. Нажмите + чтобы добавить.</p>)}
                  {accountView === "add" && <div className="space-y-1 pt-2">
                    <button className={`${control} min-h-11 w-full justify-start`} onClick={() => setAccountView("offline")}><Icon name="user"/>Офлайн аккаунт<span className="ml-auto"><Icon name="chevron" size={14}/></span></button>
                    <button className={`${control} min-h-11 w-full justify-start`} disabled={msAuthBusy} onClick={() => void handleOpenMicrosoftOAuth()}><Icon name="external"/>{msAuthBusy ? "Открытие окна входа…" : "Microsoft аккаунт"}<span className="ml-auto"><Icon name="chevron" size={14}/></span></button>
                  </div>}
                  {accountView === "offline" && <form onSubmit={e => void handleAddOffline(e)} className="space-y-3 pt-3">
                    <label className="block space-y-1 text-sm"><span>Никнейм</span><input className={inputClass} value={nickname} onChange={e => setNickname(e.target.value)} maxLength={16} pattern="[A-Za-z0-9_]{3,16}" placeholder="Например, Player" required/></label>
                    <p className="text-xs text-muted">От 3 до 16 латинских букв, цифр или _.</p>
                    <button className={primary}>Сохранить</button>
                  </form>}
                </div>
              </div>}
            </div>

            <div ref={versionBox} className="relative min-w-0 flex-1" onKeyDown={event => { if (event.key === "Escape" && versionOpen) { event.stopPropagation(); closeVersion(); } }}>
              <button ref={versionTrigger} aria-expanded={versionOpen} onClick={() => { if (versionOpen) closeVersion(); else { setLoaderFilter(selectedLoader); setVersionSearch(""); setAccountOpen(false); setVersionOpen(true); } }} className={`${control} h-[46px] min-w-0 w-full justify-start bg-panel text-left`}>
                <span className="hidden text-warm min-[850px]:inline"><Icon name="layers" size={17}/></span>
                <span className="min-w-0 flex-1"><strong className="block truncate text-sm leading-4">{selectedLoader} <span className="font-mono">{selectedVersion}</span></strong><span className="block truncate text-xs text-muted">{isVersionInstalled(selectedLoader, selectedVersion) ? "Установлено" : "Не установлено"}</span></span>
                <span className="text-muted"><Icon name="down" size={14}/></span>
              </button>
              {versionOpen && <section ref={versionPopover} id="version-picker" aria-label="Выбор версии игры" onClick={e => e.stopPropagation()} onPointerDown={e => e.stopPropagation()} className={`${popoverSurface} @container h-[380px] w-[440px] overflow-x-hidden overflow-y-auto`}>
                <div className="mb-1 flex h-8 shrink-0 items-center justify-between gap-2 pl-2"><h2 className="text-sm">Выбор версии игры</h2><button className={`${iconButton} h-8!`} onClick={closeVersion}><Icon name="x" size={15}/></button></div>
                <div className="mb-2 flex shrink-0 items-center gap-2"><Search value={versionSearch} onChange={setVersionSearch} placeholder="Поиск версии…"/><Checkbox compact small checked={flags.snapshots} onChange={() => setFlags(f => ({ ...f, snapshots: !f.snapshots }))} label="Снапшоты" text="Снапшоты"/></div>
                <div className="mb-2 grid shrink-0 grid-cols-3 gap-0.5 rounded-[9px] border border-edge bg-carbon p-1 @min-[385px]:grid-cols-[repeat(6,minmax(max-content,1fr))]">{loaders.map(l => <button key={l} aria-pressed={!versionQuery.length && loaderFilter === l} className={`h-7 shrink-0 rounded-[7px] px-1.5 text-[11px] font-medium ${!versionQuery.length && loaderFilter === l ? selectedClass : "text-muted hover:bg-hover"}`} onClick={e => { e.stopPropagation(); setVersionSearch(""); setLoaderFilter(l); }}>{l}</button>)}</div>
                <div className="min-h-11 flex-1 space-y-1 overflow-x-hidden overflow-y-auto overscroll-contain p-1">
                  {versionRows.length === 0 && <p className="px-2 py-3 text-sm text-muted">Версии не найдены.</p>}
                  {versionRows.map(({ loader, version, installed }) => {
                    const active = selectedLoader === loader && selectedVersion === version;
                    return <button key={`${loader}-${version}`} aria-pressed={active} onClick={e => { e.stopPropagation(); updateActiveInstance({ loader: loader.toLowerCase(), mc_version: version, loader_version: "" }); }} className={`flex min-h-10 w-full items-center justify-between gap-2 whitespace-nowrap rounded-lg border px-2 py-1 text-left text-sm hover:bg-hover ${active ? "border-accent/55 bg-accent/14 text-warm" : "border-transparent bg-carbon"}`}>
                      <span className="flex min-w-0 items-center gap-2 font-medium">
                        {installed && <span className="size-1.5 shrink-0 rounded-full bg-[#6eac82]"/>}
                        <span className="truncate">{loader} <span className="font-mono">{version}</span></span>
                        {active && <Icon name="check" size={13}/>}
                      </span>
                      {installed && <span className={`${tag} text-[#6eac82]`}>Установлено</span>}
                    </button>;
                  })}
                </div>
              </section>}
            </div>
          </>}
          <div ref={playMenuBox} className="relative w-[190px] shrink-0">
            {playMenuOpen && runningInstances.length > 0 && (
              <div
                role="menu"
                aria-label="Управление окнами игры"
                className={`${popoverSurface} right-0 min-w-[235px] max-w-[300px] gap-1 p-1.5`}
              >
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setPlayMenuOpen(false);
                    void handleLaunch();
                  }}
                  className="flex min-h-9 w-full items-center gap-2 rounded-[8px] px-2.5 text-left text-sm font-medium text-ink hover:bg-hover"
                >
                  <Icon name="play" size={14}/>
                  <span className="truncate">Запустить ещё окно</span>
                </button>
                {runningInstances.length === 1 ? (
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      setPlayMenuOpen(false);
                      void killRunningMinecraft().catch(e => setNotice(`Ошибка закрытия игры: ${String(e)}`));
                    }}
                    className="flex min-h-9 w-full items-center gap-2 rounded-[8px] px-2.5 text-left text-sm font-medium text-[#f27979] hover:bg-hover"
                  >
                    <Icon name="x" size={14}/>
                    <span className="truncate">Закрыть игру</span>
                  </button>
                ) : (
                  <>
                    <div className="my-0.5 h-px bg-edge"/>
                    <div className="max-h-40 space-y-0.5 overflow-y-auto">
                      {runningInstances.map((inst, idx) => (
                        <button
                          key={inst.pid}
                          type="button"
                          role="menuitem"
                          onClick={() => {
                            setPlayMenuOpen(false);
                            void killRunningMinecraft(inst.pid).catch(e => setNotice(`Ошибка закрытия окна: ${String(e)}`));
                          }}
                          className="flex min-h-8 w-full items-center gap-2 rounded-[8px] px-2.5 text-left text-xs font-medium text-ink hover:bg-hover"
                        >
                          <span className="size-1.5 shrink-0 rounded-full bg-[#6eac82]"/>
                          <span className="min-w-0 flex-1 truncate">
                            Закрыть: {inst.instance_name} / {inst.username} (#{idx + 1})
                          </span>
                        </button>
                      ))}
                    </div>
                    <div className="my-0.5 h-px bg-edge"/>
                    <button
                      type="button"
                      role="menuitem"
                      onClick={() => {
                        setPlayMenuOpen(false);
                        void killRunningMinecraft().catch(e => setNotice(`Ошибка закрытия игры: ${String(e)}`));
                      }}
                      className="flex min-h-9 w-full items-center gap-2 rounded-[8px] px-2.5 text-left text-sm font-medium text-[#f27979] hover:bg-hover"
                    >
                      <Icon name="x" size={14}/>
                      <span className="truncate">Закрыть все окна</span>
                    </button>
                  </>
                )}
              </div>
            )}

            {isLaunching || downloadProgress ? (
              <div className="relative flex h-[46px] w-full min-w-0 items-center gap-2 overflow-hidden rounded-[10px] border border-accent/50 bg-carbon px-3">
                <div
                  className={`absolute inset-y-0 left-0 border-b-2 border-accent bg-accent/25 transition-[width] duration-150 ${isIndeterminateLaunch ? "animate-pulse" : ""}`}
                  style={{ width: isIndeterminateLaunch ? "100%" : `${pct}%` }}
                  role="progressbar"
                  aria-valuenow={isIndeterminateLaunch ? undefined : pct}
                />
                <span className="relative size-4 shrink-0 animate-spin rounded-full border-2 border-accent/30 border-t-accent" aria-hidden="true"/>
                <div className="relative min-w-0 flex-1 font-mono">
                  <div className="truncate text-xs font-semibold text-ink">{launchLabel}</div>
                  <div className="truncate text-[11px] text-muted">{downloadProgress?.file ?? ""}</div>
                </div>
              </div>
            ) : runningInstances.length > 0 ? (
              <div className="flex h-[46px] w-full overflow-hidden rounded-[10px] border border-[#6eac82]/45 bg-[#6eac82]/14">
                <button
                  type="button"
                  onClick={() => setPlayMenuOpen(o => !o)}
                  className="flex min-w-0 flex-1 items-center justify-center gap-2 px-3 text-sm font-bold text-[#6eac82] hover:bg-[#6eac82]/10"
                >
                  <span className="size-2 shrink-0 rounded-full bg-[#6eac82]"/>
                  <span className="truncate">
                    {runningInstances.length > 1 ? `Запущено (${runningInstances.length})` : "Запущено"}
                  </span>
                </button>
                <button
                  type="button"
                  aria-label="Действия с запущенной игрой"
                  aria-expanded={playMenuOpen}
                  aria-haspopup="menu"
                  onClick={() => setPlayMenuOpen(o => !o)}
                  className="grid w-9 shrink-0 place-items-center border-l border-[#6eac82]/35 text-[#6eac82] hover:bg-[#6eac82]/15"
                >
                  <Icon name="down" size={14}/>
                </button>
              </div>
            ) : isVersionInstalled(selectedLoader, selectedVersion) ? (
              <button onClick={() => void handleLaunch()} className={`${primary} h-[46px] w-full gap-2 tracking-[0.07em]`}><Icon name="play" size={19}/>ИГРАТЬ</button>
            ) : (
              <button onClick={() => void handleDownloadOnly()} className={`${primary} h-[46px] w-full gap-2 tracking-[0.07em]`}><Icon name="download" size={18}/>ЗАГРУЗИТЬ</button>
            )}
          </div>
        </footer>}

        {screen === "mods" && <section className="flex min-h-0 flex-1 flex-col gap-2 overflow-x-hidden overflow-y-auto px-4 pb-4 pt-2">
          <div className="flex shrink-0 flex-wrap items-center gap-2">
            <div className="min-w-0 basis-[150px]">
              <Picker label="Сборка" plain compact value={activeInstance.id} options={instanceOptions} onChange={id => { setActiveInstanceId(id); setSelectedMods([]); }}/>
            </div>
            <button className={`${compactControl} text-warm`} onClick={openCreateInstanceModal}><Icon name="plus" size={14}/>Создать</button>
            <button className={compactControl} title="Изменить сборку" aria-label="Изменить сборку" onClick={() => openEditInstanceModal(activeInstance)}><Icon name="edit" size={14}/></button>
            <button className={`${compactControl} hover:text-[#f27979] disabled:opacity-40`} disabled={instances.length <= 1} title={instances.length <= 1 ? "Нельзя удалить единственную сборку" : "Удалить сборку"} aria-label="Удалить сборку" onClick={() => setModal("delete-pack")}><Icon name="trash" size={14}/></button>
            <Search value={modSearch} onChange={setModSearch} placeholder="Поиск установленных модов…"/>
            <button className={compactControl} onClick={() => void refreshInstalledMods()}>Обновить</button>
          </div>

          <div className="flex shrink-0 flex-wrap items-center gap-2">
            <Checkbox
              compact
              label="Выделить всё"
              text="Выделить всё"
              checked={allVisibleSelected ? true : visibleSelectedCount > 0 ? "mixed" : false}
              disabled={!filteredInstalledMods.length}
              onChange={() => {
                const names = filteredInstalledMods.map(m => m.file_name);
                setSelectedMods(prev => allVisibleSelected ? prev.filter(n => !names.includes(n)) : Array.from(new Set([...prev, ...names])));
              }}
            />
            {selectedMods.length > 0 && <span className={`${tag} font-mono`}>Выбрано: {selectedMods.length}</span>}
            <button
              className={`flex h-8 min-w-[160px] flex-1 items-center justify-center gap-2 overflow-hidden rounded-[9px] border border-dashed px-2 text-xs transition-colors hover:bg-hover ${isDraggingFiles ? "border-accent bg-accent/14 text-warm" : "border-[#3d3d45] text-muted"}`}
              onClick={() => void handlePickLocalMods()}
            >
              <Icon name="upload" size={14}/>
              <span className="truncate">Перетащите .jar или <span className="text-warm">выберите .jar</span></span>
            </button>
          </div>

          <div className="min-h-[125px] flex-1 space-y-1 overflow-x-hidden overflow-y-auto overscroll-contain">
            {modsLoading && <p className="p-3 text-sm text-muted">Сканирование папки модов…</p>}
            {!modsLoading && filteredInstalledMods.length === 0 && <div className={`${surface} p-4 text-sm text-muted`}>В сборке «{activeInstance.name}» пока нет модов. Перетащите .jar или установите из вкладки «Каталог».</div>}
            {filteredInstalledMods.map(mod => {
              const isSelected = selectedMods.includes(mod.file_name);
              return (
                <div key={mod.file_name} className={`flex min-h-11 min-w-0 items-center gap-2 rounded-[9px] border px-2 ${isSelected ? "border-accent/60 bg-accent/14" : "border-edge bg-panel"}`}>
                  <Checkbox label={`Мод ${mod.name}`} checked={mod.enabled} onChange={() => void handleToggleMod(mod)}/>
                  <button
                    type="button"
                    className="min-w-0 flex-1 py-1.5 text-left"
                    onClick={() => setSelectedMods(prev => prev.includes(mod.file_name) ? prev.filter(f => f !== mod.file_name) : [...prev, mod.file_name])}
                  >
                    <div className="flex items-center gap-1.5">
                      <strong className="truncate text-sm font-semibold">{mod.name}</strong>
                      {!mod.is_compatible && <CompatibilityBadge warning={`Несовместим с ${selectedLoader} ${selectedVersion}`}/>}
                      <span className={`${tag} py-0.5 font-mono`}>{mod.loader}</span>
                    </div>
                    <p className="truncate text-xs text-muted">{mod.version} · {mod.file_name}</p>
                  </button>
                  <button className={iconButton} aria-label={`Удалить ${mod.name}`} onClick={() => {
                    if (selectedMods.length > 1 && selectedMods.includes(mod.file_name)) {
                      setPendingDelete(null);
                      setModal("delete-bulk");
                      return;
                    }
                    setPendingDelete(mod);
                    setModal("delete");
                  }}><Icon name="trash" size={15}/></button>
                </div>
              );
            })}
          </div>
        </section>}

        {screen === "catalog" && (activeProject ? (
          <ProjectDetailPage
            project={activeProject}
            projectType={category}
            mcVersion={selectedVersion}
            loader={selectedLoader.toLowerCase()}
            installing={!!installingIds[activeProject.project_id]}
            installedState={catalogInstalled}
            onInstall={opts => {
              if (category === "datapack" && !opts?.worldName) {
                void openInstallPicker(activeProject, category);
                return;
              }
              void handleInstallModrinth(activeProject, { ...opts, projectType: category });
            }}
            onPickVersion={() => void openInstallPicker(activeProject, category)}
            onBack={() => setActiveProject(null)}
          />
        ) : (
          <section className="flex min-h-0 flex-1 flex-col gap-2 overflow-x-hidden overflow-y-auto px-4 pb-4 pt-2">
            {/* Item 6: Category tabs */}
            <div aria-label="Тип контента" className="flex shrink-0 flex-wrap gap-2">
              {contentCategories.map(cat => (
                <button
                  key={cat.id}
                  aria-pressed={category === cat.id}
                  onClick={() => {
                    setCategory(cat.id);
                    const cached = readCatalogCache(makeCatalogCacheKey(cat.id, catalogSearch.trim(), sortToIndex[sort], 0));
                    if (cached) {
                      setCatalogResults(cached);
                      setCatalogLoading(false);
                      setCatalogError(null);
                    } else {
                      setCatalogResults([]);
                      setCatalogLoading(true);
                    }
                  }}
                  className={`h-7 whitespace-nowrap rounded-[7px] border px-2.5 text-xs font-medium ${category === cat.id ? `border-accent/35 ${selectedClass}` : "border-edge bg-panel text-muted hover:bg-hover hover:text-ink"}`}
                >
                  {cat.label}
                </button>
              ))}
            </div>
            <div className="flex shrink-0 flex-wrap items-center gap-2">
              <div className="min-w-[min(100%,180px)] flex-1"><Search value={catalogSearch} onChange={setCatalogSearch} placeholder="Поиск в Modrinth…"/></div>
              {catalogRevalidating && <span className="shrink-0 text-[11px] text-muted" role="status">Обновление…</span>}
              <Picker label="Сортировка" compact alignEnd sortWidth value={sort} options={sortOptions.map(v => ({ value: v, label: v }))} onChange={v => setSort(v as typeof sort)} face={<span>Сортировка</span>}/>
            </div>
            <div className="min-h-[125px] flex-1 space-y-1 overflow-x-hidden overflow-y-auto overscroll-contain">
              {catalogLoading && catalogResults.length === 0 && (
                <div aria-label="Загрузка каталога" className="space-y-1">
                  {Array.from({ length: 6 }).map((_, idx) => (
                    <div key={idx} className="flex min-h-[58px] min-w-0 animate-pulse items-center gap-3 rounded-[9px] border border-edge bg-panel px-3 py-2">
                      <span className="size-9 shrink-0 rounded-lg bg-hover"/>
                      <div className="min-w-0 flex-1 space-y-2">
                        <div className="h-3.5 w-1/3 rounded bg-hover"/>
                        <div className="h-3 w-3/4 rounded bg-hover"/>
                      </div>
                      <div className="h-9 w-24 shrink-0 rounded-[9px] bg-hover"/>
                    </div>
                  ))}
                </div>
              )}
              {!catalogLoading && catalogError && (
                <div className={`${surface} flex flex-col items-start gap-2.5 p-4 text-sm`}>
                  <p className="font-medium text-[#f87171]">Не удалось подключиться к Modrinth</p>
                  <p className="break-words text-xs text-muted">
                    Проверьте подключение к интернету или переключите VPN и попробуйте снова. ({catalogError})
                  </p>
                  <button type="button" className={`${control} border-accent/50 text-warm`} onClick={() => void runModrinthSearch({ forceLoading: true })}>
                    Повторить
                  </button>
                </div>
              )}
              {!catalogLoading && !catalogError && catalogResults.length === 0 && <div className={`${surface} p-4 text-sm text-muted`}>Ничего не найдено в Modrinth.</div>}
              {catalogResults.map(proj => {
                const busy = !!installingIds[proj.project_id];
                const installed = checkProjectInstalledInState(proj, category, catalogInstalled);
                return <div key={proj.project_id} className="flex min-h-[58px] min-w-0 items-center gap-3 rounded-[9px] border border-edge bg-panel px-3 py-2">
                  <button type="button" onClick={() => setActiveProject(proj)} className="flex min-w-0 flex-1 items-center gap-3 text-left hover:opacity-90">
                    {proj.icon_url ? <img src={proj.icon_url} alt="" className="size-9 shrink-0 rounded-lg object-cover"/> : <span className="grid size-9 shrink-0 place-items-center rounded-lg bg-hover text-muted"><Icon name="cube" size={18}/></span>}
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <strong className="truncate text-sm font-semibold">{proj.title}</strong>
                        {installed && <span className={`${tag} py-0.5 text-[11px] text-[#6eac82]`}>Установлено</span>}
                        <span className="hidden text-xs text-muted sm:inline">{proj.author}</span>
                      </div>
                      <p className="truncate text-xs text-muted">{proj.description}</p>
                    </div>
                    <span className="hidden shrink-0 font-mono text-xs text-muted min-[800px]:inline">{formatDownloads(proj.downloads)}</span>
                  </button>
                  <button className={`${control} shrink-0 ${installed ? "border-edge text-muted" : "border-accent/50 text-warm"}`} disabled={busy} onClick={() => void openInstallPicker(proj, category)}>
                    <Icon name={installed ? "check" : "download"} size={14}/>{busy ? "Установка…" : installed ? "Установлено" : "Установить"}
                  </button>
                </div>;
              })}
            </div>
          </section>
        ))}

        {screen === "settings" && <section className={`min-h-0 flex-1 space-y-4 overflow-x-hidden overflow-y-auto ${workspace}`}>
          <AboutLauncher
            versionLabel={appVersion ? `v${appVersion}` : "v0.1.0"}
            accent={accent}
            status={updateStatus}
            updateInfo={updateInfo}
            updateProgress={updateProgress}
            onCheck={() => void runUpdateCheck(true)}
            onInstall={() => void runUpdateInstall()}
          />
          <Appearance theme={theme} accent={accent} setTheme={handleSetTheme} setAccent={handleSetAccent} snow={snow} toggleSnow={handleToggleSnow}/>
          <div className={`${surface} space-y-3 p-4`}>
            <h2 className="flex items-center gap-2 text-[15px] font-semibold"><span className="text-muted"><Icon name="chip"/></span>Память</h2>
            <div className="flex flex-wrap items-center justify-between gap-2"><label htmlFor="ram" className="text-sm font-semibold">Выделено ОЗУ: <span className="font-mono text-warm">{ram} МБ</span></label><div className="flex gap-1.5">{[2, 4, 8, 12].map(n => <button key={n} className={`${control} ${ram === n * 1024 ? "border-accent/50 text-warm" : "text-muted"}`} onClick={() => setRam(n * 1024)}>{n} ГБ</button>)}</div></div>
            <div className="relative flex h-11 items-center">
              <div aria-hidden="true" className="pointer-events-none absolute inset-x-[6px] h-1 overflow-hidden rounded-full bg-slider"><div className="h-full bg-accent" style={{ width: `${(ram - 1024) / 15360 * 100}%` }}/></div>
              <input id="ram" className="relative block h-full w-full cursor-pointer appearance-none rounded-lg bg-transparent [&::-webkit-slider-thumb]:size-3 [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:bg-accent" type="range" min={1024} max={16384} step={256} value={ram} onChange={e => setRam(Number(e.target.value))}/>
            </div>
          </div>
          <div className={`${surface} space-y-3 p-4`}>
            <h2 className="flex items-center gap-2 text-[15px] font-semibold"><span className="text-muted"><Icon name="folder"/></span><label htmlFor="game-dir">Папка игры</label></h2>
            <div className="flex flex-wrap gap-2"><input id="game-dir" className={`${inputClass} min-w-[min(100%,225px)] flex-1 font-mono`} value={gameDir} onChange={e => setGameDir(e.target.value)} onBlur={() => { if (isTauriRuntime() && gameDir.trim()) void syncProfilesDirForGameDir(gameDir).catch(e => writeLog("WARN", `Не удалось обновить папку профилей: ${String(e)}`)); }} onKeyDown={e => { if (e.key === "Enter" && isTauriRuntime() && gameDir.trim()) void syncProfilesDirForGameDir(gameDir).catch(err => writeLog("WARN", `Не удалось обновить папку профилей: ${String(err)}`)); }}/><button className={control} onClick={() => void handlePickGameDir()}>Изменить</button></div>
          </div>
          <div className={`${surface} space-y-2 p-4`}>
            <h2 className="mb-3 flex items-center gap-2 text-[15px] font-semibold"><span className="text-muted"><Icon name="cube"/></span>Настройки Java</h2>
            {javaList.length > 0 && <Picker label="Найденная Java" value={javaPath} options={javaList.map(j => ({ value: j.path, label: `Java ${j.version} — ${j.path}` }))} onChange={setJavaPath}/>}
            <div className="flex flex-wrap items-center gap-2"><input id="java" className={`${inputClass} min-w-[min(100%,240px)] flex-1 font-mono`} value={javaPath} onChange={e => setJavaPath(e.target.value)}/><button className={control} onClick={() => void handlePickJavaFile()}>Изменить</button><button className={`${control} text-warm`} onClick={() => void handleAutoFindJava()}>Автопоиск Java</button></div>
          </div>
          <div className={`${surface} divide-y divide-edge px-4`}>
            <div className="flex min-h-[50px] items-center justify-between gap-2 text-sm"><span>Показывать снапшоты</span><Switch checked={flags.snapshots} label="Показывать снапшоты" onChange={() => setFlags(f => ({ ...f, snapshots: !f.snapshots }))}/></div>
            <div className="flex min-h-[50px] items-center justify-between gap-2 text-sm"><span>Показывать альфа- и бета-версии</span><Switch checked={flags.historical} label="Показывать исторические версии" onChange={() => setFlags(f => ({ ...f, historical: !f.historical }))}/></div>
            <div className="flex min-h-[50px] items-center justify-between gap-2 text-sm"><span>Сворачивать лаунчер при запуске игры</span><Switch checked={closeOnLaunch} label="Сворачивать лаунчер" onChange={() => setCloseOnLaunch(v => !v)}/></div>
          </div>
        </section>}
      </div>

      {notice && <div role="status" className={`${surface} pointer-events-none absolute right-3 ${screen === "home" ? "bottom-[82px]" : "bottom-3"} z-30 max-w-[calc(100%-24px)] px-3 py-2 text-sm text-ink shadow-[0_8px_24px_#00000050]`}><span className="mr-2 inline-flex align-middle text-warm"><Icon name="check" size={14}/></span>{notice}</div>}
    </div>

    {modal === "pack" && <Modal title={editingInstanceId ? "Изменить сборку" : "Создать сборку"} close={() => { setModal(null); setEditingInstanceId(null); }}>
      <form className="space-y-3" onSubmit={handleSaveInstance}>
        <label className="block space-y-1 text-sm"><span>Название</span><input data-initial className={inputClass} placeholder="Например, Выживание" value={instanceDraft.name} onChange={e => setInstanceDraft(d => ({ ...d, name: e.target.value }))} maxLength={38} required/></label>
        <div className="space-y-1 text-sm">
          <span>Иконка</span>
          <div className="flex gap-1.5">
            {instanceIcons.map(icon => (
              <button key={icon} type="button" onClick={() => setInstanceDraft(d => ({ ...d, icon }))} className={`grid size-10 place-items-center rounded-lg border ${instanceDraft.icon === icon ? "border-accent bg-accent/14 text-warm" : "border-edge bg-carbon text-muted hover:bg-hover"}`}>
                <Icon name={icon} size={18}/>
              </button>
            ))}
          </div>
        </div>
        <div className="grid grid-cols-2 gap-2">
          <Picker label="Загрузчик" value={instanceDraft.loader} options={loaders.map(l => ({ value: l, label: l }))} onChange={v => setInstanceDraft(d => ({ ...d, loader: v as Loader }))}/>
          <Picker label="Версия" value={instanceDraft.mc_version} options={availableMcList.slice(0, 40).map(v => ({ value: v, label: v }))} onChange={v => setInstanceDraft(d => ({ ...d, mc_version: v }))}/>
        </div>
        <div className="flex justify-end gap-2 pt-1">
          <button type="button" className={control} onClick={() => { setModal(null); setEditingInstanceId(null); }}>Отмена</button>
          <button className={primary} disabled={!instanceDraft.name.trim()}>{editingInstanceId ? "Сохранить" : "Создать"}</button>
        </div>
      </form>
    </Modal>}
    {modal === "delete-pack" && <Modal title="Удалить сборку" close={() => setModal(null)}>
      <p className="break-words text-sm leading-relaxed">Точно удалить сборку <strong>«{activeInstance.name}»</strong> ({selectedLoader} · {selectedVersion}) из списка? Файлы на диске затронуты не будут.</p>
      <div className="mt-4 flex justify-end gap-2">
        <button data-initial className={control} onClick={() => setModal(null)}>Отмена</button>
        <button className="inline-flex min-h-11 items-center justify-center gap-2 rounded-[10px] bg-[#d94b4b] px-4 text-sm font-bold text-white hover:opacity-90" onClick={handleConfirmDeleteInstance}>Удалить</button>
      </div>
    </Modal>}
    {modal === "delete" && pendingDelete && <Modal title="Удалить мод" close={() => setModal(null)}>
      <p className="break-words text-sm leading-relaxed">Точно удалить мод <strong>«{pendingDelete.name}»</strong> ({pendingDelete.file_name})?</p>
      <div className="mt-4 flex justify-end gap-2"><button data-initial className={control} onClick={() => setModal(null)}>Отмена</button><button className={primary} onClick={() => void handleConfirmDelete()}>Удалить</button></div>
    </Modal>}
    {modal === "delete-bulk" && <Modal title="Удалить выбранные моды" close={() => setModal(null)}>
      <p className="text-sm leading-relaxed">Удалить выбранные моды (<strong>{selectedMods.length}</strong>) из сборки «{activeInstance.name}»?</p>
      <div className="mt-4 flex justify-end gap-2"><button data-initial className={control} onClick={() => setModal(null)}>Отмена</button><button className={primary} onClick={() => void handleBulkDelete()}>Удалить</button></div>
    </Modal>}
    {modal === "install-mod" && installPicker && (() => {
      const ptype = installPicker.projectType;
      const modalInstalled = checkProjectInstalledInState(installPicker.project, ptype, catalogInstalled, installPicker.versions);
      const primaryInstallText = ptype === "mod"
        ? `Установить на текущую версию [${selectedVersion}]`
        : `${installButtonLabel(ptype)} [${selectedVersion}]`;
      const destHint = targetFolderHint(ptype, activeInstance.id, ptype === "datapack" ? installPicker.selectedWorld : undefined);
      return (
        <Modal title={`${installButtonLabel(ptype)}: «${installPicker.project.title}»`} close={() => { setModal(null); setInstallPicker(null); }}>
          {installPicker.loading ? (
            <p className="text-sm text-muted">Загрузка доступных версий…</p>
          ) : (
            <div className="space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted">
                <span className="font-mono">{destHint}</span>
                {modalInstalled && <span className={`${tag} text-[#6eac82]`}>Установлено</span>}
              </div>
              {ptype === "datapack" && (
                installPicker.worlds.length > 0 ? (
                  <div className="space-y-1">
                    <p className="text-xs text-muted">Выберите мир для установки датапака:</p>
                    <Picker
                      label="Мир"
                      plain
                      value={installPicker.selectedWorld}
                      options={installPicker.worlds.map(w => ({ value: w, label: w }))}
                      onChange={v => setInstallPicker(prev => prev ? { ...prev, selectedWorld: v } : prev)}
                    />
                  </div>
                ) : (
                  <p className="rounded-lg border border-edge bg-carbon px-3 py-2 text-xs text-muted">
                    Миры в папке saves не найдены — датапак будет сохранён в <span className="font-mono">datapacks/</span>.
                  </p>
                )
              )}
              {!installPicker.supportsCurrent && (
                <p className="rounded-lg border border-[#3d2c12] bg-[#3d2c12]/35 px-3 py-2 text-xs font-medium text-[#f3c66e]">
                  {unsupportedVersionLabel(ptype)}
                </p>
              )}
              <button
                className={`${primary} w-full`}
                disabled={!installPicker.supportsCurrent || !!installingIds[installPicker.project.project_id]}
                onClick={() => void handleInstallModrinth(installPicker.project, {
                  mcVersion: selectedVersion,
                  worldName: ptype === "datapack" ? installPicker.selectedWorld : undefined,
                  projectType: ptype,
                })}
              >
                {primaryInstallText}
              </button>
              <div>
                <p className="mb-1.5 text-sm text-muted">Или выберите конкретную версию:</p>
                <div className="max-h-[240px] space-y-1 overflow-x-hidden overflow-y-auto overscroll-contain">
                  {installPicker.versions.length === 0 && (
                    <p className="px-1 py-2 text-sm text-muted">
                      {ptype === "mod"
                        ? `Версии не найдены для загрузчика ${selectedLoader}.`
                        : "Доступные версии не найдены."}
                    </p>
                  )}
                  {installPicker.versions.map(v => (
                    <button
                      key={v.id}
                      type="button"
                      className={`${control} h-auto min-h-11 w-full justify-between whitespace-normal! py-2 text-left`}
                      disabled={!!installingIds[installPicker.project.project_id]}
                      onClick={() => void handleInstallModrinth(installPicker.project, {
                        versionId: v.id,
                        worldName: ptype === "datapack" ? installPicker.selectedWorld : undefined,
                        projectType: ptype,
                      })}
                    >
                      <span className="min-w-0">
                        <strong className="block truncate text-sm">v{v.version_number}</strong>
                        <span className="block font-mono text-xs text-muted">{v.game_versions.slice(0, 4).join(", ")}</span>
                      </span>
                      <Icon name="download" size={14}/>
                    </button>
                  ))}
                </div>
              </div>
            </div>
          )}
        </Modal>
      );
    })()}
    {modal === "console" && <Modal title="Отладка и логи игры" consoleMode close={() => setModal(null)}><DebugConsole logs={logs} clear={() => setLogs([])}/></Modal>}
  </main>;
}
