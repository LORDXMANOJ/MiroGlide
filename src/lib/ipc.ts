/**
 * Typed wrappers for every Rust command. Components never call `invoke` directly:
 * add a wrapper here (matching the Rust name and camelCase fields) and import it.
 *
 * Outside Tauri (plain `npx vite` in a browser) the wrappers return preview data so the
 * UI can be designed without a phone. Use `?preview=phone` or `?preview=none` in the URL.
 */
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

// ---------- Types (mirror src-tauri/src/**) ----------

export type ConnectionKind = "usb" | "wifi";
export type DeviceState = "online" | "unauthorized" | "offline" | "other";

export interface Device {
  serial: string;
  name: string;
  model: string | null;
  manufacturer: string | null;
  connection: ConnectionKind;
  state: DeviceState;
  hardwareSerial: string | null;
  transports: string[];
  /** Each connection of the phone (USB cable, Wi-Fi addresses) with its own state. */
  links: DeviceLink[];
}

export interface DeviceLink {
  serial: string;
  connection: ConnectionKind;
  state: DeviceState;
}

export interface AdbInfo {
  found: boolean;
  path: string | null;
}

export interface BatteryStatus {
  level: number;
  charging: boolean;
  plugged: boolean;
  full: boolean;
}

export interface StorageStatus {
  usedBytes: number;
  totalBytes: number;
}

export interface PhoneStatus {
  serial: string;
  battery: BatteryStatus | null;
  storage: StorageStatus | null;
}

export type SettingsMap = Record<string, unknown>;

// ---------- Browser preview data ----------

const previewMode = (() => {
  if (isTauri || typeof window === "undefined") return null;
  const p = new URLSearchParams(window.location.search).get("preview");
  return p === "none" ? "none" : "phone";
})();

const PREVIEW_DEVICE: Device = {
  serial: "PREVIEW0001",
  name: "My phone",
  model: "Demo",
  manufacturer: "Android",
  connection: "usb",
  state: "online",
  hardwareSerial: "PREVIEW0001",
  transports: ["PREVIEW0001", "10.20.30.118:5555"],
  links: [
    { serial: "PREVIEW0001", connection: "usb", state: "online" },
    { serial: "10.20.30.118:5555", connection: "wifi", state: "online" },
  ],
};

const PREVIEW_SETTINGS_KEY = "miroglide.preview.settings";

function previewSettings(): SettingsMap {
  try {
    return JSON.parse(localStorage.getItem(PREVIEW_SETTINGS_KEY) ?? "{}") as SettingsMap;
  } catch {
    return {};
  }
}

// ---------- adb ----------

export function adbInfo(): Promise<AdbInfo> {
  if (!isTauri) return Promise.resolve({ found: true, path: "(preview)" });
  return invoke<AdbInfo>("adb_info");
}

export function listDevices(): Promise<Device[]> {
  if (!isTauri) return Promise.resolve(previewMode === "phone" ? [PREVIEW_DEVICE] : []);
  return invoke<Device[]>("list_devices");
}

// ---------- apps + desktop windows (Apps section) ----------

export interface LauncherApp {
  packageName: string;
  label: string;
  isSystem: boolean;
}

export interface DesktopWindow {
  id: string;
  serial: string;
  packageName: string;
  label: string;
  ready: boolean;
  hasAudio: boolean;
  minimized: boolean;
  /** The user is working in it right now. */
  active: boolean;
  startedAt: number;
}

export interface InstallResult {
  ok: boolean;
  message: string;
}

/** Logos and widgets for the pictures in the README: set by the script that takes them, never part of the app. */
interface PreviewDemo {
  /** Package name -> picture as a data URL. */
  icons: Record<string, string>;
  /** Provider -> WebP picture, Base64. */
  widgets: Record<string, string>;
  widgetKinds: WidgetKind[];
}
const previewDemo: PreviewDemo | null =
  isTauri || typeof localStorage === "undefined" ? null : (JSON.parse(localStorage.getItem("miroglide.preview.demo") ?? "null") as PreviewDemo | null);

const PREVIEW_APPS: LauncherApp[] = [
  ["Instagram", "com.instagram.android"], ["WhatsApp", "com.whatsapp"], ["Chrome", "com.android.chrome", 1],
  ["YouTube", "com.google.android.youtube", 1], ["Spotify", "com.spotify.music"], ["Gmail", "com.google.android.gm", 1],
  ["Maps", "com.google.android.apps.maps", 1], ["Photos", "com.google.android.apps.photos", 1], ["Telegram", "org.telegram.messenger"],
  ["Netflix", "com.netflix.mediaclient"], ["Zomato", "com.application.zomato"], ["Calculator", "com.google.android.calculator", 1],
  ["Settings", "com.android.settings", 1], ["Notion", "notion.id"], ["Slack", "com.Slack"], ["Discord", "com.discord"],
  ["Camera", "com.google.android.GoogleCamera", 1], ["Clock", "com.google.android.deskclock", 1], ["Files", "com.google.android.apps.nbu.files", 1],
  ["Booking.com: Hotels & Travel", "com.booking"], ["Reddit", "com.reddit.frontpage"], ["Kindle", "com.amazon.kindle"],
].map(([label, packageName, sys]) => ({ label: String(label), packageName: String(packageName), isSystem: Boolean(sys) }))
  .filter((a) => !previewDemo || a.packageName in previewDemo.icons);

let previewWindows: DesktopWindow[] = [];
const previewShapes: Record<string, WindowShape> = {};

/** A made-up icon, so the preview shows both real icons and letters. */
const previewIcon = (from: string, to: string) =>
  `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><defs><linearGradient id="g" x2="0" y2="1"><stop stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient></defs><circle cx="24" cy="24" r="24" fill="url(#g)"/><circle cx="24" cy="24" r="10" fill="none" stroke="#fff" stroke-width="4"/></svg>`)}`;

/** Package name -> icon as a data URL, for every app whose icon is on this PC. */
export function appsIcons(): Promise<Record<string, string>> {
  if (!isTauri)
    return Promise.resolve(previewDemo?.icons ?? {
      "com.whatsapp": previewIcon("#5be37b", "#1fae4b"),
      "com.google.android.gm": previewIcon("#ff8a80", "#d93025"),
      "com.spotify.music": previewIcon("#4ade80", "#15803d"),
      "com.google.android.GoogleCamera": previewIcon("#94a3b8", "#334155"),
    });
  return invoke<Record<string, string>>("apps_icons");
}

/** Calls back for each icon that is new or changed. */
export async function onAppIcon(callback: (icon: { packageName: string; icon: string }) => void): Promise<() => void> {
  if (!isTauri) return () => undefined;
  return listen<{ packageName: string; icon: string }>("app-icon", (e) => callback(e.payload));
}

export function appsList(serial: string): Promise<LauncherApp[]> {
  if (!isTauri) return new Promise((r) => setTimeout(() => r(previewMode === "phone" ? PREVIEW_APPS : []), 500));
  return invoke<LauncherApp[]>("apps_list", { serial });
}

export function appsUninstall(serial: string, packageName: string): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("apps_uninstall", { serial, packageName });
}

export function appsForceStop(serial: string, packageName: string): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("apps_force_stop", { serial, packageName });
}

export function appsOpenInfo(serial: string, packageName: string): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("apps_open_info", { serial, packageName });
}

/** Saves the app's APK to Downloads and returns the file path. */
export function appsExportApk(serial: string, packageName: string, label: string): Promise<string> {
  if (!isTauri) return new Promise((r) => setTimeout(() => r(`C:\Users\you\Downloads\${label}.apk`), 900));
  return invoke<string>("apps_export_apk", { serial, packageName, label });
}

export function appsShowInFolder(path: string): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("apps_show_in_folder", { path });
}

/** Installs an .apk/.apks/.xapk. `onStage` receives short progress text. */
export async function appsInstall(
  serial: string,
  path: string,
  id: string,
  onStage?: (stage: string) => void,
): Promise<InstallResult> {
  if (!isTauri) {
    onStage?.("Installing on your phone…");
    await new Promise((r) => setTimeout(r, 1600));
    return { ok: true, message: "Installed. You'll find it in your apps." };
  }
  const unlisten = onStage
    ? await listen<{ id: string; stage: string }>("apps://install-stage", (e) => {
        if (e.payload.id === id) onStage(e.payload.stage);
      })
    : null;
  try {
    return await invoke<InstallResult>("apps_install", { serial, path, id });
  } finally {
    unlisten?.();
  }
}

/** Opens a phone app as its own PC window (or brings its window forward). */
export function desktopOpen(serial: string, packageName: string, label: string): Promise<DesktopWindow> {
  if (!isTauri) {
    const existing = previewWindows.find((w) => w.packageName === packageName);
    if (existing) return Promise.resolve(existing);
    const w: DesktopWindow = {
      id: `win-${Date.now()}`, serial, packageName, label, ready: true,
      hasAudio: previewWindows.length === 0, minimized: false, active: true, startedAt: Date.now(),
    };
    previewWindows = [...previewWindows.map((o) => ({ ...o, active: false })), w];
    return new Promise((r) => setTimeout(() => r(w), 700));
  }
  return invoke<DesktopWindow>("desktop_open", { serial, packageName, label });
}

export function desktopList(): Promise<DesktopWindow[]> {
  if (!isTauri) return Promise.resolve(previewWindows);
  return invoke<DesktopWindow[]>("desktop_list");
}

export function desktopClose(id: string): Promise<void> {
  if (!isTauri) {
    previewWindows = previewWindows.filter((w) => w.id !== id);
    return Promise.resolve();
  }
  return invoke<void>("desktop_close", { id });
}

export function desktopCloseAll(): Promise<void> {
  if (!isTauri) {
    previewWindows = [];
    return Promise.resolve();
  }
  return invoke<void>("desktop_close_all");
}

export function desktopFocus(id: string): Promise<void> {
  if (!isTauri) {
    previewWindows = previewWindows.map((w) => ({ ...w, active: w.id === id, minimized: w.id === id ? false : w.minimized }));
    return Promise.resolve();
  }
  return invoke<void>("desktop_focus", { id });
}

export function desktopMinimize(id: string): Promise<void> {
  if (!isTauri) {
    previewWindows = previewWindows.map((w) => (w.id === id ? { ...w, minimized: true, active: false } : w));
    return Promise.resolve();
  }
  return invoke<void>("desktop_minimize", { id });
}

export function desktopSnap(id: string, to: "left" | "right" | "big"): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("desktop_snap", { id, to });
}

/** Calls back when an app window opened or closed. */
export async function onDesktopChanged(callback: () => void): Promise<() => void> {
  if (!isTauri) return () => undefined;
  return listen("desktop://changed", callback);
}

// ---------- the full-screen desktop (src/desk) ----------

export function deskOpen(): Promise<void> {
  if (!isTauri) {
    window.location.href = "/desk.html";
    return Promise.resolve();
  }
  return invoke<void>("desk_open");
}

/** Back to the MiroGlide window. App windows stay open. */
export function deskClose(): Promise<void> {
  if (!isTauri) {
    window.location.href = "/";
    return Promise.resolve();
  }
  return invoke<void>("desk_close");
}

/** The bar's window is cut down to the bar unless it shows a panel or menu (`whole`). */
export function deskShowPanels(whole: boolean): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("desk_show_panels", { whole });
}

/** Gets the live preview of an app window ready; answers how big its content is. */
export function deskPreview(id: string): Promise<{ width: number; height: number }> {
  if (!isTauri) return Promise.resolve({ width: 412, height: 908 });
  return invoke<{ width: number; height: number }>("desk_preview", { id });
}

/** In real pixels of the bar's window. */
export interface PreviewPlace {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Windows draws the preview into `picture`; `card` is what the bar shows around it. */
export function deskPreviewShow(id: string, card: PreviewPlace, picture: PreviewPlace): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("desk_preview_show", { id, card, picture });
}

export function deskPreviewHide(): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("desk_preview_hide");
}

/** A saved picture; empty when there is none. */
export function deskWallpaper(which: "own" | "phone"): Promise<ArrayBuffer> {
  if (!isTauri) return Promise.resolve(new ArrayBuffer(0));
  return invoke<ArrayBuffer>("desk_wallpaper", { which });
}

export function deskSetWallpaper(picture: Uint8Array): Promise<void> {
  if (!isTauri) return Promise.reject(new Error("Pictures can't be saved in the preview."));
  return invoke<void>("desk_set_wallpaper", picture);
}

/** The phone's own home screen; positions and sizes in places of the phone's grid. */
export interface HomeScreen {
  pages: ({ x: number; y: number; w: number; h: number } & ({ kind: "app"; app: string } | { kind: "clock" } | { kind: "widget"; app: string; provider: string }))[][];
  pinned: string[];
  /** Folders and cards that can't be copied. */
  skipped: number;
}
export interface CopiedHomeScreen {
  /** `null` when this phone's home screen can't be read; `problem` says why. */
  home: HomeScreen | null;
  problem: string | null;
  /** Its picture was saved, see `deskWallpaper("phone")`. */
  wallpaper: boolean;
}

/** Reads the home screen without touching the phone; works while it is locked. */
export function deskCopyHomeScreen(serial: string): Promise<CopiedHomeScreen> {
  if (!isTauri) {
    const app = (id: string, x: number, y: number, w = 1, h = 1) => ({ kind: "app" as const, app: id, x, y, w, h });
    const home: HomeScreen = {
      pages: [
        [
          app("com.instagram.android", 0, 0), app("com.whatsapp", 1, 0), app("com.google.android.gm", 2, 0), app("com.google.android.youtube", 3, 0),
          app("com.google.android.apps.maps", 0, 1), app("com.google.android.apps.photos", 1, 1), app("com.discord", 2, 1), app("com.spotify.music", 3, 1),
        ],
        [app("com.google.android.calculator", 2, 0, 2, 1), { kind: "widget", app: "com.spotify.music", provider: "com.spotify.music/.Player", x: 0, y: 1, w: 4, h: 2 }],
        [{ kind: "clock", x: 0, y: 0, w: 4, h: 2 }],
      ],
      pinned: ["com.whatsapp", "com.android.chrome", "com.google.android.GoogleCamera"],
      skipped: 0,
    };
    return new Promise((r) => setTimeout(() => r({ home, problem: null, wallpaper: false }), 600));
  }
  return invoke<CopiedHomeScreen>("desk_copy_home_screen", { serial });
}

/** One widget on the desktop; size in Android's dp. */
export interface DeskWidget {
  key: string;
  provider: string;
  width: number;
  height: number;
}
export interface DeskWidgetPicture {
  key: string;
  /** Base64. */
  webp?: string | null;
  error?: string | null;
}
/** A kind of widget the phone has; its smallest size in dp. */
export interface WidgetKind {
  provider: string;
  package: string;
  app: string;
  label: string;
  width: number;
  height: number;
}

let previewWidget: (picture: DeskWidgetPicture) => void = () => undefined;

/** All widgets on the desktop. Their pictures come through `onDeskWidget`. */
export function deskWidgets(widgets: DeskWidget[]): Promise<void> {
  if (!isTauri) {
    for (const w of widgets) {
      const webp = previewDemo?.widgets[w.provider];
      if (webp) previewWidget({ key: w.key, webp });
    }
    return Promise.resolve();
  }
  return invoke<void>("desk_widgets", { widgets });
}

export async function onDeskWidget(callback: (picture: DeskWidgetPicture) => void): Promise<() => void> {
  if (!isTauri) {
    previewWidget = callback;
    return () => undefined;
  }
  return listen<DeskWidgetPicture>("desk://widget", (e) => callback(e.payload));
}

/** A click on a widget wants this app opened. */
export async function onDeskWidgetOpens(callback: (packageName: string) => void): Promise<() => void> {
  if (!isTauri) return () => undefined;
  return listen<string>("desk://widget-opens", (e) => callback(e.payload));
}

/** x and y as a part (0 to 1) of the widget. */
export function deskWidgetTap(key: string, x: number, y: number): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("desk_widget_tap", { key, x, y });
}

/** The answer comes through `onDeskWidgetKinds`. */
export function deskWidgetKinds(): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("desk_widget_kinds");
}

export async function onDeskWidgetKinds(callback: (kinds: WidgetKind[]) => void): Promise<() => void> {
  if (!isTauri) {
    const kind = (app: string, id: string, label: string, width: number, height: number) => ({ provider: `${id}/.${label}`, package: id, app, label, width, height });
    const id = setTimeout(() => callback(previewDemo?.widgetKinds ?? [kind("Clock", "com.google.android.deskclock", "World clock", 250, 110), kind("Spotify", "com.spotify.music", "Player", 320, 160)]), 500);
    return () => clearTimeout(id);
  }
  return listen<WidgetKind[]>("desk://widget-kinds", (e) => callback(e.payload));
}

export type DeskPanel = "apps" | "inbox" | "sound";
interface ShowPanel {
  panel: DeskPanel;
  typed: string;
}
const PANEL_EVENT = "desk://panel";

/** From the desk to the bar: open a panel there, for the app list with something already typed. */
export function showDeskPanel(panel: DeskPanel, typed = ""): Promise<void> {
  const detail: ShowPanel = { panel, typed };
  if (!isTauri) {
    window.dispatchEvent(new CustomEvent(PANEL_EVENT, { detail }));
    return Promise.resolve();
  }
  return emit(PANEL_EVENT, detail);
}

export async function onDeskPanel(callback: (show: ShowPanel) => void): Promise<() => void> {
  if (!isTauri) {
    const on = (e: Event) => callback((e as CustomEvent<ShowPanel>).detail);
    window.addEventListener(PANEL_EVENT, on);
    return () => window.removeEventListener(PANEL_EVENT, on);
  }
  return listen<ShowPanel>(PANEL_EVENT, (e) => callback(e.payload));
}

export function desktopTile(): Promise<number> {
  if (!isTauri) return Promise.resolve(previewWindows.length);
  return invoke<number>("desktop_tile");
}

export function desktopCascade(): Promise<number> {
  if (!isTauri) return Promise.resolve(previewWindows.length);
  return invoke<number>("desktop_cascade");
}

/** phone = the phone's own screen as a picture; free = any size, the app rearranges itself. */
export type WindowShape = "phone" | "free";

export function desktopShape(packageName: string): Promise<WindowShape> {
  if (!isTauri) return Promise.resolve(previewShapes[packageName] ?? "phone");
  return invoke<WindowShape>("desktop_shape", { packageName });
}

/** Counts from the next time the app is opened. */
export function desktopSetShape(packageName: string, shape: WindowShape): Promise<void> {
  if (!isTauri) {
    previewShapes[packageName] = shape;
    return Promise.resolve();
  }
  return invoke<void>("desktop_set_shape", { packageName, shape });
}

export function desktopForgetSizes(): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("desktop_forget_sizes");
}

/** True when a physical keyboard (Glide's) types on the phone's own screen right now. */
export function desktopKeyboardOnMain(serial: string): Promise<boolean> {
  if (!isTauri) return Promise.resolve(true);
  return invoke<boolean>("desktop_keyboard_on_main", { serial });
}

// ---------- captures + files (Files & Media section) ----------

export interface CaptureItem {
  name: string;
  path: string;
  size: number;
  modifiedMs: number;
  kind: "screenshot" | "recording";
}

export interface RecordingStatus {
  recording: boolean;
  startedMs: number | null;
  path: string | null;
  stoppedReason: string | null;
}

export interface RemoteEntry {
  name: string;
  path: string;
  isDir: boolean;
  size: number;
  /** Unix seconds. */
  modified: number;
  hidden: boolean;
}

export interface FolderSize {
  name: string;
  path: string;
  bytes: number;
  isDir: boolean;
}

export interface Transfer {
  id: number;
  direction: "download" | "upload";
  name: string;
  from: string;
  to: string;
  totalBytes: number;
  doneBytes: number;
  state: "running" | "done" | "failed" | "cancelled";
  error: string | null;
  startedMs: number;
}

export interface PhoneMedia {
  id: number;
  path: string;
  name: string;
  size: number;
  /** Unix seconds. */
  modified: number;
  video: boolean;
  album: "camera" | "screenshots" | "other";
}

const previewWait = <T,>(value: T, ms = 300) => new Promise<T>((r) => setTimeout(() => r(value), ms));
const previewNow = Math.floor(Date.now() / 1000);
let previewRecording: RecordingStatus = { recording: false, startedMs: null, path: null, stoppedReason: null };
const previewCaptures: CaptureItem[] = [
  { name: "Screenshot 2026-11-20 09-12-40.png", path: "C:/preview/s1.png", size: 1.4e6, modifiedMs: Date.now() - 36e5, kind: "screenshot" },
  { name: "Screen recording 2026-11-19 18-02-11.mkv", path: "C:/preview/r1.mkv", size: 48e6, modifiedMs: Date.now() - 9e7, kind: "recording" },
];

function previewEntries(path: string): RemoteEntry[] {
  const dirs = ["Android", "DCIM", "Documents", "Download", "Movies", "Music", "Pictures", ".thumbnails"];
  const files: [string, number][] = [
    ["Holiday plan.pdf", 104968],
    ["Notes.txt", 2300],
    ["Song.mp3", 5.2e6],
    ["Clip.mp4", 84e6],
    ["Photo.jpg", 3.1e6],
  ];
  return [
    ...dirs.map((n, i) => ({ name: n, path: `${path}/${n}`, isDir: true, size: 0, modified: previewNow - i * 86400, hidden: n.startsWith(".") })),
    ...files.map(([n, s], i) => ({ name: n, path: `${path}/${n}`, isDir: false, size: s, modified: previewNow - i * 7200, hidden: false })),
  ];
}

export function capturesScreenshot(serial: string, stamp: string): Promise<CaptureItem> {
  if (!isTauri) {
    const item: CaptureItem = { name: `Screenshot ${stamp}.png`, path: `C:/preview/${stamp}.png`, size: 1.2e6, modifiedMs: Date.now(), kind: "screenshot" };
    previewCaptures.unshift(item);
    return previewWait(item, 700);
  }
  return invoke<CaptureItem>("captures_screenshot", { serial, stamp });
}

export function capturesList(): Promise<CaptureItem[]> {
  if (!isTauri) return previewWait([...previewCaptures]);
  return invoke<CaptureItem[]>("captures_list");
}

/** A saved screenshot's bytes (for previews). */
export function capturesRead(path: string): Promise<ArrayBuffer> {
  if (!isTauri) return Promise.reject(new Error("preview"));
  return invoke<ArrayBuffer>("captures_read", { path });
}

export function capturesOpen(path: string): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("captures_open", { path });
}

export function capturesReveal(path: string): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("captures_reveal", { path });
}

export function capturesOpenFolder(kind: "screenshot" | "recording"): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("captures_open_folder", { kind });
}

export function capturesRecordStart(serial: string, stamp: string): Promise<RecordingStatus> {
  if (!isTauri) {
    previewRecording = { recording: true, startedMs: Date.now(), path: `C:/preview/${stamp}.mkv`, stoppedReason: null };
    return previewWait(previewRecording, 1200);
  }
  return invoke<RecordingStatus>("captures_record_start", { serial, stamp });
}

export function capturesRecordStop(): Promise<CaptureItem | null> {
  if (!isTauri) {
    const was = previewRecording;
    previewRecording = { recording: false, startedMs: null, path: null, stoppedReason: null };
    if (!was.recording) return Promise.resolve(null);
    const item: CaptureItem = { name: was.path!.split("/").pop()!, path: was.path!, size: 12e6, modifiedMs: Date.now(), kind: "recording" };
    previewCaptures.unshift(item);
    return previewWait(item);
  }
  return invoke<CaptureItem | null>("captures_record_stop");
}

export function capturesRecordStatus(): Promise<RecordingStatus> {
  if (!isTauri) return Promise.resolve(previewRecording);
  return invoke<RecordingStatus>("captures_record_status");
}

export function filesList(serial: string, path: string): Promise<RemoteEntry[]> {
  if (!isTauri) return previewWait(previewEntries(path || "/storage/emulated/0"));
  return invoke<RemoteEntry[]>("files_list", { serial, path });
}

export function filesMakeFolder(serial: string, parent: string, name: string): Promise<string> {
  if (!isTauri) return previewWait(`${parent}/${name}`);
  return invoke<string>("files_make_folder", { serial, parent, name });
}

export function filesRename(serial: string, path: string, newName: string): Promise<string> {
  if (!isTauri) return previewWait(path.replace(/[^/]+$/, newName));
  return invoke<string>("files_rename", { serial, path, newName });
}

export function filesDelete(serial: string, path: string): Promise<void> {
  if (!isTauri) return previewWait(undefined);
  return invoke<void>("files_delete", { serial, path });
}

export function filesFolderSizes(serial: string, path: string): Promise<FolderSize[]> {
  if (!isTauri) {
    const sizes: [string, number][] = [["Download", 60e9], ["DCIM", 52e9], ["Android", 20e9], ["Music", 3e9], ["Pictures", 1e9], ["Documents", 2e8]];
    return previewWait(sizes.map(([name, bytes]) => ({ name, bytes, path: `${path}/${name}`, isDir: true })), 900);
  }
  return invoke<FolderSize[]>("files_folder_sizes", { serial, path });
}

export function filesDownload(serial: string, path: string, isDir: boolean, size: number): Promise<Transfer> {
  if (!isTauri) {
    return previewWait({
      id: Date.now(), direction: "download", name: path.split("/").pop() ?? path, from: path, to: "C:/Users/you/Downloads",
      totalBytes: size || 1e6, doneBytes: 0, state: "running", error: null, startedMs: Date.now(),
    } as Transfer);
  }
  return invoke<Transfer>("files_download", { serial, path, isDir, size });
}

export function filesUpload(serial: string, localPaths: string[], remoteDir: string): Promise<Transfer[]> {
  if (!isTauri) return previewWait([]);
  return invoke<Transfer[]>("files_upload", { serial, localPaths, remoteDir });
}

export function filesTransfers(): Promise<Transfer[]> {
  if (!isTauri) return Promise.resolve([]);
  return invoke<Transfer[]>("files_transfers");
}

export function filesCancelTransfer(id: number): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("files_cancel_transfer", { id });
}

export function filesClearTransfers(): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("files_clear_transfers");
}

export function filesRevealDownload(id: number): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("files_reveal_download", { id });
}

export function filesOpenDownloads(): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("files_open_downloads");
}

export function photosList(serial: string): Promise<PhoneMedia[]> {
  if (!isTauri) {
    const albums: PhoneMedia["album"][] = ["camera", "screenshots", "camera", "other"];
    return previewWait(
      Array.from({ length: 90 }, (_, i) => ({
        id: 1000 - i, path: `/storage/emulated/0/DCIM/Camera/IMG_${i}.jpg`, name: `IMG_${i}.jpg`,
        size: 3e6, modified: previewNow - i * 5400, video: i % 7 === 3, album: albums[i % 4],
      })),
      600,
    );
  }
  return invoke<PhoneMedia[]>("photos_list", { serial });
}

/** Small JPEG preview bytes from the phone's own thumbnail cache. */
export function photosThumbnail(serial: string, id: number, modified: number, video: boolean): Promise<ArrayBuffer> {
  if (!isTauri) return Promise.reject(new Error("preview"));
  return invoke<ArrayBuffer>("photos_thumbnail", { serial, id, modified, video });
}

export function photosFull(serial: string, id: number): Promise<ArrayBuffer> {
  if (!isTauri) return Promise.reject(new Error("preview"));
  return invoke<ArrayBuffer>("photos_full", { serial, id });
}

// ---------- glide (Control section) ----------

export type GlideEdge = "Top" | "Left" | "Right" | "Bottom";

export interface GlideStartRequest {
  serial: string;
  edges: GlideEdge[];
  speed: number;
  dwellMs: number;
  syncClipboard: boolean;
}

export interface GlideStatus {
  running: boolean;
  serial: string | null;
  captured: boolean;
  phoneAlive: boolean;
  cursorMode: "overlay" | "android-pointer" | null;
  syncClipboard: boolean;
  events: string[];
}

export interface GlideSetupStatus {
  companionInstalled: boolean;
  overlayAllowed: boolean | null;
}

export interface GlideSetupResult {
  state: "ready" | "tapAllowOnPhone";
  installed: boolean;
}

const IDLE_GLIDE: GlideStatus = {
  running: false,
  serial: null,
  captured: false,
  phoneAlive: false,
  cursorMode: null,
  syncClipboard: true,
  events: [],
};
let previewGlide: GlideStatus = IDLE_GLIDE;

export function glideStart(request: GlideStartRequest): Promise<GlideStatus> {
  if (!isTauri) {
    previewGlide = { ...IDLE_GLIDE, running: true, serial: request.serial, phoneAlive: true, cursorMode: "overlay", syncClipboard: request.syncClipboard };
    return Promise.resolve(previewGlide);
  }
  return invoke<GlideStatus>("glide_start", { request });
}

export function glideStop(): Promise<void> {
  if (!isTauri) {
    previewGlide = IDLE_GLIDE;
    return Promise.resolve();
  }
  return invoke<void>("glide_stop");
}

export function glideRelease(): Promise<boolean> {
  if (!isTauri) return Promise.resolve(false);
  return invoke<boolean>("glide_release");
}

export function glideStatus(): Promise<GlideStatus> {
  if (!isTauri) return Promise.resolve(previewGlide);
  return invoke<GlideStatus>("glide_status");
}

export function glideSetupStatus(serial: string): Promise<GlideSetupStatus> {
  if (!isTauri) return Promise.resolve({ companionInstalled: true, overlayAllowed: true });
  return invoke<GlideSetupStatus>("glide_setup_status", { serial });
}

export function glideSetupPhone(serial: string): Promise<GlideSetupResult> {
  if (!isTauri) return Promise.resolve({ state: "ready", installed: false });
  return invoke<GlideSetupResult>("glide_setup_phone", { serial });
}

// ---------- phone notifications ----------

export interface PhoneNotification {
  id: string;
  packageName: string;
  /** App name, e.g. "WhatsApp". */
  app: string;
  title: string;
  text: string;
  /** Unix ms. */
  time: number;
  /** The app offers a reply box for it. */
  canReply: boolean;
  unread: boolean;
}

/** waiting = connecting; installing = the phone app is on its way; needsAccess / needsApp = the user has to do something on the phone. */
export type NotificationLink = "waiting" | "connected" | "installing" | "needsAccess" | "needsApp";

export interface NotificationsState {
  /** Connected to the phone's notifications right now. */
  available: boolean;
  unread: number;
  /** Newest first. */
  items: PhoneNotification[];
  link: NotificationLink;
  /** What to do, in plain words (needsAccess, needsApp). */
  message: string | null;
  /** Calls that ring or go on right now. */
  calls: PhoneCall[];
}

export interface PhoneCall {
  id: string;
  packageName: string;
  app: string;
  /** Who is calling: a name or a number. */
  name: string;
  text: string;
  /** false = the call is going on. */
  ringing: boolean;
}

const previewNote = (id: string, packageName: string, app: string, title: string, text: string, minutes: number, canReply = false, unread = false) =>
  ({ id, packageName, app, title, text, time: Date.now() - minutes * 60_000, canReply, unread }) satisfies PhoneNotification;

let previewNotes: PhoneNotification[] = [
  previewNote("1", "com.whatsapp", "WhatsApp", "Asha", "Are we still on for 7? I can pick you up from the station if the train is late.", 1, true, true),
  previewNote("2", "com.whatsapp", "WhatsApp", "Weekend trek", "Ravi: I booked the cab, share the cost later", 14, true, true),
  previewNote("3", "com.google.android.gm", "Gmail", "Library", "The book you reserved is ready to collect", 42),
  previewNote("4", "org.telegram.messenger", "Telegram", "Book club", "Mira: Sunday at 5 works for everyone", 95),
];
let previewCalls: PhoneCall[] = !isTauri && new URLSearchParams(window.location.search).has("call")
  ? [{ id: "c1", packageName: "com.whatsapp", app: "WhatsApp", name: "Asha", text: "Incoming voice call", ringing: true }]
  : [];
let previewNotesChanged: () => void = () => undefined;
const previewLink = (): NotificationLink => {
  const l = new URLSearchParams(window.location.search).get("link");
  return l === "needsAccess" || l === "needsApp" || l === "installing" || l === "waiting" ? l : "connected";
};

export function notificationsState(): Promise<NotificationsState> {
  if (!isTauri) {
    const link = previewLink();
    const items = previewMode === "phone" && link === "connected" ? previewNotes : [];
    const message =
      link === "needsAccess"
        ? "On your phone, tap MirrorForge Companion and turn on notification access."
        : link === "needsApp"
          ? "An older phone app is in the way. On your phone, uninstall \"MirrorForge Companion\". The new one is then installed by itself."
          : null;
    return Promise.resolve({ available: link === "connected", unread: items.filter((n) => n.unread).length, items, link, message, calls: link === "connected" ? previewCalls : [] });
  }
  return invoke<NotificationsState>("notifications_state");
}

function previewNotesSet(next: PhoneNotification[]): Promise<void> {
  previewNotes = next;
  previewNotesChanged();
  return Promise.resolve();
}

export function notificationsMarkRead(): Promise<void> {
  if (!isTauri) return previewNotesSet(previewNotes.map((n) => ({ ...n, unread: false })));
  return invoke<void>("notifications_mark_read");
}

/** Removes notifications here and on the phone. */
export function notificationsDismiss(ids: string[]): Promise<void> {
  if (!isTauri) return previewNotesSet(previewNotes.filter((n) => !ids.includes(n.id)));
  return invoke<void>("notifications_dismiss", { ids });
}

/** Answers through the notification's own reply action. Resolves once the phone confirms. */
export function notificationsReply(id: string, text: string): Promise<void> {
  if (!isTauri) return new Promise((r) => setTimeout(r, 500));
  return invoke<void>("notifications_reply", { id, text });
}

/** Opens the notification's app in its own window. */
export function notificationsOpen(id: string): Promise<void> {
  if (!isTauri) return new Promise((r) => setTimeout(r, 600));
  return invoke<void>("notifications_open", { id });
}

/** Answers, declines or ends a call. The voice stays on the phone. */
export function notificationsCall(id: string, action: "answer" | "decline" | "hangUp"): Promise<void> {
  if (!isTauri) {
    previewCalls = action === "answer" ? previewCalls.map((c) => ({ ...c, ringing: false, text: "Ongoing call" })) : [];
    previewNotesChanged();
    return Promise.resolve();
  }
  return invoke<void>("notifications_call", { id, action });
}

/** Tries again to install the phone app or to get notification access. */
export function notificationsRetry(): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("notifications_retry");
}

/** Calls back whenever `notificationsState` has something new. */
export async function onNotificationsChanged(callback: () => void): Promise<() => void> {
  if (!isTauri) {
    previewNotesChanged = callback;
    return () => undefined;
  }
  return listen("notifications-changed", callback);
}

// ---------- sound: music and volumes ----------

export type VolumeId = "media" | "ring" | "notification" | "alarm" | "call";

export interface Volume {
  id: VolumeId;
  level: number;
  min: number;
  max: number;
}

/** What one app on the phone is playing. */
export interface Playing {
  id: number;
  packageName: string;
  app: string;
  title: string;
  artist: string;
  playing: boolean;
  /** 1 = normal, 0 = standing still. */
  speed: number;
  /** Milliseconds; 0 = not known. */
  duration: number;
  position: number;
  /** Unix ms when `position` was right. */
  positionAt: number;
  canNext: boolean;
  canPrevious: boolean;
  canSeek: boolean;
  /** Cover as a data URL. */
  art: string | null;
}

export interface AppVolume {
  packageName: string;
  app: string;
  playing: boolean;
  /** Percent of the phone's music volume. */
  volume: number;
}

export interface SoundState {
  available: boolean;
  /** What is heard right now comes first. */
  playing: Playing[];
  volumes: Volume[];
  /** Own volume of each app; null while the phone can't do that. */
  apps: AppVolume[] | null;
  ringer: "normal" | "vibrate" | "silent";
}

const previewTrack = (id: number, packageName: string, app: string, title: string, artist: string, playing: boolean, position: number, duration: number): Playing =>
  ({ id, packageName, app, title, artist, playing, speed: playing ? 1 : 0, position, duration, positionAt: Date.now(), canNext: true, canPrevious: true, canSeek: true, art: null });
let previewSound: SoundState = {
  available: true,
  playing: [
    previewTrack(1, "com.spotify.music", "Spotify", "Morning Raga", "Anoushka Shankar", true, 74_000, 252_000),
    previewTrack(2, "com.google.android.youtube", "YouTube", "How bridges are built", "Practical Engineering", false, 301_000, 900_000),
  ],
  volumes: ([["media", 62, 160], ["ring", 11, 16], ["notification", 6, 16], ["alarm", 12, 16], ["call", 5, 11]] as const).map(
    ([id, level, max]) => ({ id, level, min: id === "alarm" || id === "call" ? 1 : 0, max }),
  ),
  apps: [
    { packageName: "com.spotify.music", app: "Spotify", playing: true, volume: 100 },
    { packageName: "com.google.android.youtube", app: "YouTube", playing: false, volume: 35 },
  ],
  ringer: "vibrate",
};
let previewSoundChanged: () => void = () => undefined;

export function soundState(): Promise<SoundState> {
  if (!isTauri) return Promise.resolve(previewMode === "phone" ? previewSound : { available: false, playing: [], volumes: [], apps: null, ringer: "normal" });
  return invoke<SoundState>("sound_state");
}

/** `position` in ms, only for "seek". */
export function soundMedia(id: number, action: "play" | "pause" | "next" | "previous" | "seek", position?: number): Promise<void> {
  if (!isTauri) {
    const on = action === "play";
    previewSound = {
      ...previewSound,
      playing: previewSound.playing.map((p) => {
        if (p.id !== id) return p;
        const at = action === "seek" ? (position ?? 0) : p.position + (Date.now() - p.positionAt) * p.speed;
        return { ...p, position: at, positionAt: Date.now(), ...(on || action === "pause" ? { playing: on, speed: on ? 1 : 0 } : {}) };
      }),
    };
    previewSoundChanged();
    return Promise.resolve();
  }
  return invoke<void>("sound_media", { id, action, position });
}

export function soundSetVolume(stream: VolumeId, level: number): Promise<void> {
  if (!isTauri) {
    previewSound = { ...previewSound, volumes: previewSound.volumes.map((v) => (v.id === stream ? { ...v, level } : v)) };
    previewSoundChanged();
    return Promise.resolve();
  }
  return invoke<void>("sound_set_volume", { stream, level });
}

/** Remembered, also after a restart. */
export function soundSetAppVolume(packageName: string, percent: number): Promise<void> {
  if (!isTauri) {
    previewSound = { ...previewSound, apps: (previewSound.apps ?? []).map((a) => (a.packageName === packageName ? { ...a, volume: percent } : a)) };
    previewSoundChanged();
    return Promise.resolve();
  }
  return invoke<void>("sound_set_app_volume", { packageName, percent });
}

/** Calls back whenever `soundState` has something new. */
export async function onSoundChanged(callback: () => void): Promise<() => void> {
  if (!isTauri) {
    previewSoundChanged = callback;
    return () => undefined;
  }
  return listen("sound-changed", callback);
}

// ---------- mirror (Control section) ----------

export interface MirrorOptions {
  codec: "h264" | "h265" | "av1";
  bitRateMbps: number;
  maxFps: number;
  /** Longest side in pixels; 0 = full resolution. */
  maxSize: number;
  audio: boolean;
  stayAwake: boolean;
  turnScreenOff: boolean;
}

export interface MirrorStatus {
  running: boolean;
  serial: string | null;
  error: string | null;
}

let previewMirror: MirrorStatus = { running: false, serial: null, error: null };

export function mirrorStart(serial: string, options?: MirrorOptions, title?: string): Promise<MirrorStatus> {
  if (!isTauri) {
    previewMirror = { running: true, serial, error: null };
    return Promise.resolve(previewMirror);
  }
  return invoke<MirrorStatus>("mirror_start", { serial, options: options ?? null, title: title ?? null });
}

export function mirrorStop(): Promise<void> {
  if (!isTauri) {
    previewMirror = { running: false, serial: null, error: null };
    return Promise.resolve();
  }
  return invoke<void>("mirror_stop");
}

export function mirrorStatus(): Promise<MirrorStatus> {
  if (!isTauri) return Promise.resolve(previewMirror);
  return invoke<MirrorStatus>("mirror_status");
}

// ---------- phone ----------

export function phoneStatus(serial: string): Promise<PhoneStatus> {
  if (!isTauri) {
    return Promise.resolve({
      serial,
      battery: { level: 82, charging: true, plugged: true, full: false },
      storage: { usedBytes: 182e9, totalBytes: 256e9 },
    });
  }
  return invoke<PhoneStatus>("phone_status", { serial });
}

// ---------- settings ----------

export function settingsGetAll(): Promise<SettingsMap> {
  if (!isTauri) return Promise.resolve(previewSettings());
  return invoke<SettingsMap>("settings_get_all");
}

export function settingsSet(key: string, value: unknown): Promise<void> {
  if (!isTauri) {
    try {
      const all = previewSettings();
      if (value === null || value === undefined) delete all[key];
      else all[key] = value;
      localStorage.setItem(PREVIEW_SETTINGS_KEY, JSON.stringify(all));
    } catch {
      /* storage may be unavailable in previews */
    }
    return Promise.resolve();
  }
  return invoke<void>("settings_set", { key, value: value ?? null });
}

/** Calls back when another window of MiroGlide saved a setting. */
export async function onSettingChanged(callback: (change: { key: string; value: unknown }) => void): Promise<() => void> {
  if (!isTauri) return () => undefined;
  const own = getCurrentWindow().label;
  return listen<{ key: string; value: unknown; from: string }>("settings://changed", (e) => e.payload.from !== own && callback(e.payload));
}

// ---------- startup (Settings section) ----------

/** True when MiroGlide starts when Windows starts. */
export function startupGet(): Promise<boolean> {
  if (!isTauri) return Promise.resolve(Boolean(previewSettings()["preview.startup"]));
  return invoke<boolean>("startup_get");
}

export function startupSet(enabled: boolean): Promise<void> {
  if (!isTauri) return settingsSet("preview.startup", enabled);
  return invoke<void>("startup_set", { enabled });
}

// ---------- tools (Tools section) ----------

export type LogLevel = "V" | "D" | "I" | "W" | "E" | "F" | "S";

export interface LogLine {
  id: number;
  time: string;
  level: LogLevel;
  tag: string;
  pid: number;
  message: string;
}

export interface ShellResult {
  command: string;
  stdout: string;
  stderr: string;
  exitCode: number | null;
  durationMs: number;
}

export interface ProcessInfo {
  pid: number;
  user: string;
  memoryKb: number;
  name: string;
}

export interface PackageDetails {
  packageName: string;
  versionName: string | null;
  versionCode: string | null;
  targetSdk: string | null;
  minSdk: string | null;
  installer: string | null;
  firstInstall: string | null;
  lastUpdate: string | null;
  codePath: string | null;
  isSystem: boolean;
  uid: string | null;
  grantedPermissions: string[];
}

export type AutomationStep =
  | { kind: "tap"; x: number; y: number }
  | { kind: "text"; text: string }
  | { kind: "keyevent"; code: string }
  | { kind: "wait"; ms: number }
  | { kind: "shell"; command: string };

export type PhoneAction =
  | "wake"
  | "screenOff"
  | "lock"
  | "volumeUp"
  | "volumeDown"
  | "mute"
  | "powerMenu"
  | "restart"
  | "restartRecovery"
  | "restartBootloader";

export type PhoneToggleId = "autoRotate" | "autoBrightness" | "stayAwake" | "showTouches" | "pointerLocation";

export interface ControlState {
  screenOn: boolean | null;
  toggles: { id: PhoneToggleId; on: boolean }[];
}

const PREVIEW_TAGS = ["ActivityManager", "WindowManager", "MiroGlide", "chromium", "BluetoothAdapter", "NetworkMonitor"];
const PREVIEW_LEVELS: LogLevel[] = ["V", "D", "D", "I", "I", "I", "W", "E"];
let previewLogTimer: number | null = null;
let previewLogId = 1;
const previewLogListeners = new Set<(lines: LogLine[]) => void>();

function previewLogLines(n: number): LogLine[] {
  const now = new Date();
  const pad = (v: number, l = 2) => String(v).padStart(l, "0");
  const time = `${pad(now.getMonth() + 1)}-${pad(now.getDate())} ${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}.${pad(now.getMilliseconds(), 3)}`;
  return Array.from({ length: n }, () => {
    const level = PREVIEW_LEVELS[Math.floor(Math.random() * PREVIEW_LEVELS.length)];
    const tag = PREVIEW_TAGS[Math.floor(Math.random() * PREVIEW_TAGS.length)];
    const id = previewLogId++;
    return {
      id,
      time,
      level,
      tag,
      pid: 1000 + Math.floor(Math.random() * 9000),
      message: level === "E" ? "Failed to resolve host: timeout after 3000 ms" : `Preview log line ${id} from ${tag}`,
    };
  });
}

/** Starts the live log stream. Returns the session id carried by `onLogcat` batches. */
export function toolsLogcatStart(serial: string): Promise<number> {
  if (!isTauri) {
    if (previewLogTimer === null) {
      previewLogTimer = window.setInterval(() => {
        const lines = previewLogLines(1 + Math.floor(Math.random() * 4));
        previewLogListeners.forEach((fn) => fn(lines));
      }, 400);
    }
    return Promise.resolve(0);
  }
  return invoke<number>("tools_logcat_start", { serial });
}

/** Stops the log stream; with `session`, only if that stream is still the running one. */
export function toolsLogcatStop(session?: number): Promise<void> {
  if (!isTauri) {
    if (previewLogTimer !== null) window.clearInterval(previewLogTimer);
    previewLogTimer = null;
    return Promise.resolve();
  }
  return invoke<void>("tools_logcat_stop", { session: session ?? null });
}

export function toolsLogcatClear(serial: string): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("tools_logcat_clear", { serial });
}

/**
 * Subscribes to log batches. `onEnded` fires with the session id when a stream stops.
 * Returns an unsubscribe function.
 */
export function onLogcat(
  onLines: (session: number, lines: LogLine[]) => void,
  onEnded: (session: number) => void,
): () => void {
  if (!isTauri) {
    const fn = (lines: LogLine[]) => onLines(0, lines);
    previewLogListeners.add(fn);
    return () => {
      previewLogListeners.delete(fn);
    };
  }
  const offs: Promise<() => void>[] = [
    listen<{ session: number; lines: LogLine[] }>("tools://logcat", (e) => onLines(e.payload.session, e.payload.lines)),
    listen<number>("tools://logcat-ended", (e) => onEnded(e.payload)),
  ];
  return () => offs.forEach((p) => p.then((off) => off()).catch(() => undefined));
}

/** Saves text into the Downloads folder; returns the saved file's path. */
export function toolsSaveText(name: string, text: string): Promise<string> {
  if (!isTauri) {
    const url = URL.createObjectURL(new Blob([text], { type: "text/plain" }));
    const a = document.createElement("a");
    a.href = url;
    a.download = `${name}.txt`;
    a.click();
    URL.revokeObjectURL(url);
    return Promise.resolve(`Downloads\\${name}.txt`);
  }
  return invoke<string>("tools_save_text", { name, text });
}

export function toolsShell(serial: string, command: string): Promise<ShellResult> {
  if (!isTauri) {
    return new Promise((resolve) =>
      window.setTimeout(
        () =>
          resolve({
            command,
            stdout: command.startsWith("getprop") ? "Demo" : `(preview) ran: ${command}`,
            stderr: "",
            exitCode: 0,
            durationMs: 84,
          }),
        250,
      ),
    );
  }
  return invoke<ShellResult>("tools_shell", { serial, command });
}

export function toolsProcesses(serial: string): Promise<ProcessInfo[]> {
  if (!isTauri) {
    const names = ["system_server", "com.android.systemui", "com.android.chrome", "com.spotify.music", "surfaceflinger", "com.mirrorforge.companion", "init", "logd"];
    return Promise.resolve(
      names.map((name, i) => ({ pid: 100 + i * 211, user: i % 2 ? "u0_a142" : "system", memoryKb: 420000 - i * 48000, name })),
    );
  }
  return invoke<ProcessInfo[]>("tools_processes", { serial });
}

export function toolsPackages(serial: string, includeSystem: boolean): Promise<string[]> {
  if (!isTauri) {
    const user = ["com.spotify.music", "com.whatsapp", "com.instagram.android", "com.mirrorforge.companion"];
    return Promise.resolve(includeSystem ? [...user, "com.android.chrome", "com.android.settings"].sort() : user.sort());
  }
  return invoke<string[]>("tools_packages", { serial, includeSystem });
}

export function toolsPackageDetails(serial: string, packageName: string): Promise<PackageDetails> {
  if (!isTauri) {
    return Promise.resolve({
      packageName,
      versionName: "9.4.2",
      versionCode: "94020",
      targetSdk: "35",
      minSdk: "26",
      installer: "com.android.vending",
      firstInstall: "2026-03-14 09:12:40",
      lastUpdate: "2026-11-02 18:01:12",
      codePath: `/data/app/~~x/${packageName}-1`,
      isSystem: false,
      uid: "10231",
      grantedPermissions: ["android.permission.INTERNET", "android.permission.POST_NOTIFICATIONS"],
    });
  }
  return invoke<PackageDetails>("tools_package_details", { serial, package: packageName });
}

export function toolsRunStep(serial: string, step: AutomationStep): Promise<string> {
  if (!isTauri) return new Promise((r) => window.setTimeout(() => r(""), 200));
  return invoke<string>("tools_run_step", { serial, step });
}

export function toolsPhoneAction(serial: string, action: PhoneAction): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("tools_phone_action", { serial, action });
}

export function toolsControlState(serial: string): Promise<ControlState> {
  if (!isTauri) {
    return Promise.resolve({
      screenOn: true,
      toggles: [
        { id: "autoRotate", on: false },
        { id: "autoBrightness", on: true },
        { id: "stayAwake", on: false },
        { id: "showTouches", on: false },
        { id: "pointerLocation", on: false },
      ],
    });
  }
  return invoke<ControlState>("tools_control_state", { serial });
}

export function toolsSetToggle(serial: string, id: PhoneToggleId, on: boolean): Promise<void> {
  if (!isTauri) return Promise.resolve();
  return invoke<void>("tools_set_toggle", { serial, id, on });
}

// ---------- wireless (Connect section) ----------

export interface RememberedPhone {
  hardwareSerial: string;
  /** `ip:port`. Empty until the phone and this PC first share a network. */
  address: string;
  name: string | null;
}

export interface AutoWifiStatus {
  enabled: boolean;
  phones: RememberedPhone[];
  /** Hardware serial -> what went wrong last time (plain language). */
  problems: Record<string, string>;
}

export interface SavedPhone {
  address: string;
  name: string | null;
  /** Unix ms. */
  lastConnected: number;
}

export interface FoundPhone {
  address: string;
  /** ready = connect now; pairing = needs the 6-digit code. */
  kind: "ready" | "pairing";
  name: string | null;
}

const PREVIEW_WIFI_KEY = "miroglide.preview.autoWifi";
const wifiPreviewWait = <T,>(value: T, ms = 700) => new Promise<T>((r) => setTimeout(() => r(value), ms));

function previewAutoWifi(): AutoWifiStatus {
  let enabled = true;
  try {
    enabled = localStorage.getItem(PREVIEW_WIFI_KEY) !== "off";
  } catch {
    /* storage may be unavailable */
  }
  return {
    enabled,
    phones:
      previewMode === "phone"
        ? [{ hardwareSerial: "PREVIEW0001", address: "10.20.30.118:5555", name: "My phone" }]
        : [],
    problems: {},
  };
}

export function autoWifiStatus(): Promise<AutoWifiStatus> {
  if (!isTauri) return Promise.resolve(previewAutoWifi());
  return invoke<AutoWifiStatus>("auto_wifi_status");
}

export function autoWifiSetEnabled(enabled: boolean): Promise<AutoWifiStatus> {
  if (!isTauri) {
    try {
      localStorage.setItem(PREVIEW_WIFI_KEY, enabled ? "on" : "off");
    } catch {
      /* ignore */
    }
    return Promise.resolve(previewAutoWifi());
  }
  return invoke<AutoWifiStatus>("auto_wifi_set_enabled", { enabled });
}

export function autoWifiTurnOff(hardwareSerial: string): Promise<string> {
  if (!isTauri) return wifiPreviewWait("Wi-Fi access is off. Your phone now works only with the cable.");
  return invoke<string>("auto_wifi_turn_off", { hardwareSerial });
}

export interface PairResult {
  /** False: paired, but the connection has to be made by hand. */
  connected: boolean;
  message: string;
}

export function wirelessPair(address: string, code: string): Promise<PairResult> {
  if (!isTauri) return wifiPreviewWait({ connected: true, message: "Paired and connected to My phone." });
  return invoke<PairResult>("wireless_pair", { address, code });
}

export function wirelessConnect(address: string): Promise<string> {
  if (!isTauri) return wifiPreviewWait("Connected over Wi-Fi.");
  return invoke<string>("wireless_connect", { address });
}

export function wirelessDisconnect(address: string): Promise<string> {
  if (!isTauri) return wifiPreviewWait("Disconnected.", 300);
  return invoke<string>("wireless_disconnect", { address });
}

export function wirelessScan(): Promise<FoundPhone[]> {
  if (!isTauri)
    return wifiPreviewWait(
      [
        { address: "10.20.30.118:5555", kind: "ready", name: null },
        { address: "192.168.1.31:41011", kind: "pairing", name: "adb-R58M-x1" },
      ],
      1800,
    );
  return invoke<FoundPhone[]>("wireless_scan");
}

export function wirelessSaved(): Promise<SavedPhone[]> {
  if (!isTauri) return Promise.resolve([{ address: "192.168.1.31:37103", name: "Pixel 7", lastConnected: Date.now() - 864e5 }]);
  return invoke<SavedPhone[]>("wireless_saved");
}

export function wirelessForget(address: string): Promise<SavedPhone[]> {
  if (!isTauri) return Promise.resolve([]);
  return invoke<SavedPhone[]>("wireless_forget", { address });
}
