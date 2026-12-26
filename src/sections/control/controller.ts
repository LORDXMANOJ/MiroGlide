/**
 * App-level owner of Glide, phone setup and Mirror screen (Control section).
 *
 * One instance for the whole app. It starts on first use (any `useControl()`), then keeps
 * running whichever section is open:
 *  - when a phone connects: checks the companion app, installs it if missing and gets the
 *    "display over other apps" permission (or asks the user to tap Allow on the phone),
 *  - then starts Glide automatically if Glide is switched on (default on),
 *  - restarts Glide when its settings change (edges, speed, push time, clipboard),
 *  - tracks the Mirror screen window.
 *
 * Status calls drain engine events, so nothing else should poll `glide_status`.
 */
import { useEffect, useSyncExternalStore } from "react";
import {
  glideRelease,
  glideSetupPhone,
  glideSetupStatus,
  glideStart,
  glideStatus,
  glideStop,
  listDevices,
  mirrorStart,
  mirrorStatus,
  mirrorStop,
  settingsGetAll,
  settingsSet,
  type Device,
  type GlideEdge,
  type GlideStatus,
  type MirrorOptions,
  type MirrorStatus,
} from "../../lib/ipc";

export const GLIDE_EDGES: GlideEdge[] = ["Top", "Left", "Right", "Bottom"];

export const GLIDE_PREFS_KEY = "control.glide";
export const MIRROR_PREFS_KEY = "control.mirror";

export interface GlidePrefs {
  /** Glide switch. On = starts by itself whenever a phone connects. */
  enabled: boolean;
  edges: GlideEdge[];
  speed: number;
  dwellMs: number;
  syncClipboard: boolean;
}

export const DEFAULT_GLIDE_PREFS: GlidePrefs = {
  enabled: true,
  edges: ["Right"],
  speed: 1,
  dwellMs: 150,
  syncClipboard: true,
};

export const DEFAULT_MIRROR_OPTIONS: MirrorOptions = {
  codec: "h264",
  bitRateMbps: 8,
  maxFps: 60,
  maxSize: 0,
  audio: true,
  stayAwake: true,
  turnScreenOff: false,
};

export const SPEED_RANGE = { min: 0.3, max: 3, step: 0.1 };
export const DWELL_RANGE = { min: 0, max: 600, step: 50 };

/** Where phone setup stands for the connected phone. */
export type SetupState =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "installing" }
  | { kind: "tapAllow" }
  | { kind: "ready" }
  | { kind: "failed"; message: string };

export interface ControlState {
  loaded: boolean;
  prefs: GlidePrefs;
  mirrorOptions: MirrorOptions;
  status: GlideStatus;
  /** A start/stop is in progress. */
  busy: boolean;
  /** Last Glide error in plain words, cleared on success. */
  error: string | null;
  setup: SetupState;
  /** Serial of the phone the app works with (first online). */
  serial: string | null;
  /** Glide just started for the first time this session (drives the "Glide is on" pop-up). */
  startedOnce: boolean;
  mirror: MirrorStatus;
  mirrorBusy: boolean;
  mirrorError: string | null;
}

const IDLE_STATUS: GlideStatus = {
  running: false,
  serial: null,
  captured: false,
  phoneAlive: false,
  cursorMode: null,
  syncClipboard: true,
  events: [],
};

const DEVICE_POLL_MS = 2500;
const FAST_POLL_MS = 500;
const SLOW_POLL_MS = 1500;
const DEAD_GRACE_MS = 3000;
const RETRY_BASE_MS = 10_000;
const RETRY_MAX_MS = 5 * 60_000;
const ALLOW_POLL_MS = 2000;
const ALLOW_WAIT_MS = 3 * 60_000;

/** "right edge", "top, left or right edge", "any edge". */
export function describeEdges(edges: GlideEdge[], listAll = false): string {
  const names = GLIDE_EDGES.filter((e) => edges.includes(e)).map((e) => e.toLowerCase());
  if (names.length === GLIDE_EDGES.length && !listAll) return "any edge";
  if (names.length <= 1) return `${names[0] ?? "right"} edge`;
  return `${names.slice(0, -1).join(", ")} or ${names[names.length - 1]} edge`;
}

function sanitizePrefs(raw: unknown): GlidePrefs {
  const p = (raw && typeof raw === "object" ? raw : {}) as Partial<GlidePrefs>;
  const num = (v: unknown, min: number, max: number, def: number) =>
    typeof v === "number" && Number.isFinite(v) ? Math.min(max, Math.max(min, v)) : def;
  const edges = Array.isArray(p.edges) ? GLIDE_EDGES.filter((e) => p.edges!.includes(e)) : [];
  return {
    enabled: typeof p.enabled === "boolean" ? p.enabled : DEFAULT_GLIDE_PREFS.enabled,
    edges: edges.length ? edges : [...DEFAULT_GLIDE_PREFS.edges],
    speed: num(p.speed, SPEED_RANGE.min, SPEED_RANGE.max, DEFAULT_GLIDE_PREFS.speed),
    dwellMs: num(p.dwellMs, DWELL_RANGE.min, DWELL_RANGE.max, DEFAULT_GLIDE_PREFS.dwellMs),
    syncClipboard: typeof p.syncClipboard === "boolean" ? p.syncClipboard : DEFAULT_GLIDE_PREFS.syncClipboard,
  };
}

function sanitizeMirror(raw: unknown): MirrorOptions {
  const p = (raw && typeof raw === "object" ? raw : {}) as Partial<MirrorOptions>;
  const d = DEFAULT_MIRROR_OPTIONS;
  const pick = <T,>(v: unknown, ok: (x: unknown) => boolean, def: T) => (ok(v) ? (v as T) : def);
  const isNum = (x: unknown) => typeof x === "number" && Number.isFinite(x);
  const isBool = (x: unknown) => typeof x === "boolean";
  return {
    codec: pick(p.codec, (x) => x === "h264" || x === "h265" || x === "av1", d.codec),
    bitRateMbps: pick(p.bitRateMbps, isNum, d.bitRateMbps),
    maxFps: pick(p.maxFps, isNum, d.maxFps),
    maxSize: pick(p.maxSize, isNum, d.maxSize),
    audio: pick(p.audio, isBool, d.audio),
    stayAwake: pick(p.stayAwake, isBool, d.stayAwake),
    turnScreenOff: pick(p.turnScreenOff, isBool, d.turnScreenOff),
  };
}

const errText = (e: unknown) => (e instanceof Error ? e.message : String(e));
const sameEdges = (a: GlideEdge[], b: GlideEdge[]) => a.length === b.length && a.every((x) => b.includes(x));

class ControlController {
  private state: ControlState = {
    loaded: false,
    prefs: DEFAULT_GLIDE_PREFS,
    mirrorOptions: DEFAULT_MIRROR_OPTIONS,
    status: IDLE_STATUS,
    busy: false,
    error: null,
    setup: { kind: "idle" },
    serial: null,
    startedOnce: false,
    mirror: { running: false, serial: null, error: null },
    mirrorBusy: false,
    mirrorError: null,
  };
  private listeners = new Set<() => void>();
  private started = false;
  private viewers = 0;
  private devices: Device[] = [];
  private deadSince: number | null = null;
  private failures = new Map<string, { count: number; retryAt: number }>();
  /** Phones checked for the companion app this session. */
  private setupDone = new Set<string>();
  private setupRunning = false;
  /** Settings used by the running engine, to restart it when they change. */
  private runningWith: GlidePrefs | null = null;
  private saveTimers: Record<string, ReturnType<typeof setTimeout>> = {};
  private restartTimer: ReturnType<typeof setTimeout> | null = null;

  getState = (): ControlState => this.state;

  subscribe = (l: () => void): (() => void) => {
    this.listeners.add(l);
    return () => this.listeners.delete(l);
  };

  /** Start the background loops once. */
  init(): void {
    if (this.started) return;
    this.started = true;
    void this.load();
  }

  /** A visible Control page: poll faster while it is open. */
  watch(): () => void {
    this.viewers++;
    return () => {
      this.viewers = Math.max(0, this.viewers - 1);
    };
  }

  // ----- Glide -----

  setPrefs(partial: Partial<GlidePrefs>): void {
    const before = this.state.prefs;
    const prefs = sanitizePrefs({ ...before, ...partial });
    this.update({ prefs });
    this.save(GLIDE_PREFS_KEY, prefs);
    if (partial.enabled === false) {
      void this.halt();
    } else if (partial.enabled === true) {
      this.failures.clear();
      void this.glideTick();
    } else {
      this.scheduleRestart();
    }
  }

  toggleEdge(edge: GlideEdge): void {
    const cur = this.state.prefs.edges;
    if (cur.includes(edge)) {
      if (cur.length > 1) this.setPrefs({ edges: cur.filter((e) => e !== edge) });
    } else {
      this.setPrefs({ edges: [...cur, edge] });
    }
  }

  release(): Promise<boolean> {
    return glideRelease().catch(() => false);
  }

  /** Try phone setup again (after a failure or for a re-install). */
  retrySetup(): void {
    if (this.state.serial) {
      this.setupDone.delete(this.state.serial);
      void this.runSetup(this.state.serial);
    }
  }

  /** The user closed the "Tap Allow" pop-up; keep waiting quietly. */
  dismissTapAllow(): void {
    this.allowPopupDismissed = true;
    this.emit();
  }
  allowPopupDismissed = false;

  // ----- Mirror -----

  setMirrorOptions(partial: Partial<MirrorOptions>): void {
    const mirrorOptions = sanitizeMirror({ ...this.state.mirrorOptions, ...partial });
    this.update({ mirrorOptions });
    this.save(MIRROR_PREFS_KEY, mirrorOptions);
  }

  async startMirror(title?: string): Promise<void> {
    const serial = this.state.serial;
    if (!serial || this.state.mirrorBusy) return;
    this.update({ mirrorBusy: true, mirrorError: null });
    try {
      const mirror = await mirrorStart(serial, this.state.mirrorOptions, title);
      this.update({ mirror });
      this.pollMirror();
    } catch (e) {
      this.update({ mirrorError: errText(e) });
    } finally {
      this.update({ mirrorBusy: false });
    }
  }

  async stopMirror(): Promise<void> {
    this.update({ mirrorBusy: true });
    try {
      await mirrorStop();
      this.update({ mirror: { running: false, serial: null, error: null } });
    } catch (e) {
      this.update({ mirrorError: errText(e) });
    } finally {
      this.update({ mirrorBusy: false });
    }
  }

  // ---------------------------------------------------------------------------------------

  private mirrorPolling = false;

  /** While the mirror window is open, notice when the user closes it. */
  private pollMirror(): void {
    if (this.mirrorPolling) return;
    this.mirrorPolling = true;
    const tick = async () => {
      try {
        const mirror = await mirrorStatus();
        const m = this.state.mirror;
        if (m.running !== mirror.running || m.error !== mirror.error) this.update({ mirror });
        if (!mirror.running) {
          this.mirrorPolling = false;
          return;
        }
      } catch {
        /* try again */
      }
      setTimeout(() => void tick(), 1000);
    };
    setTimeout(() => void tick(), 1000);
  }

  private update(partial: Partial<ControlState>): void {
    this.state = { ...this.state, ...partial };
    this.emit();
  }

  private emit(): void {
    this.state = { ...this.state };
    this.listeners.forEach((l) => {
      try {
        l();
      } catch (err) {
        console.error("[control] listener error:", err);
      }
    });
  }

  private save(key: string, value: unknown): void {
    clearTimeout(this.saveTimers[key]);
    // Save once the user stops dragging a slider.
    this.saveTimers[key] = setTimeout(() => {
      settingsSet(key, value).catch((e) => console.error("Could not save", key, e));
    }, 400);
  }

  private async load(): Promise<void> {
    try {
      const all = await settingsGetAll();
      this.update({ prefs: sanitizePrefs(all[GLIDE_PREFS_KEY]), mirrorOptions: sanitizeMirror(all[MIRROR_PREFS_KEY]) });
    } catch {
      /* defaults */
    }
    this.update({ loaded: true });
    void this.deviceLoop();
    void this.statusLoop();
    void mirrorStatus()
      .then((mirror) => {
        this.update({ mirror });
        if (mirror.running) this.pollMirror();
      })
      .catch(() => undefined);
  }

  private async deviceLoop(): Promise<void> {
    for (;;) {
      if (document.visibilityState !== "hidden" || this.state.status.running) {
        try {
          this.devices = await listDevices();
          this.onDevices();
        } catch {
          /* adb missing: Home explains it */
        }
      }
      await new Promise((r) => setTimeout(r, DEVICE_POLL_MS));
    }
  }

  private onDevices(): void {
    const online = this.devices.filter((d) => d.state === "online").map((d) => d.serial);
    for (const s of [...this.failures.keys()]) if (!online.includes(s)) this.failures.delete(s);
    for (const s of [...this.setupDone]) if (!online.includes(s)) this.setupDone.delete(s);
    const running = this.state.status.serial;
    const serial = (running && online.includes(running) ? running : online[0]) ?? null;
    if (serial !== this.state.serial) {
      this.update({ serial, setup: serial ? this.state.setup : { kind: "idle" } });
    }
    if (serial && !this.setupDone.has(serial)) void this.runSetup(serial);
  }

  private async statusLoop(): Promise<void> {
    for (;;) {
      await this.glideTick();
      await new Promise((r) => setTimeout(r, this.viewers > 0 ? FAST_POLL_MS : SLOW_POLL_MS));
    }
  }

  private ticking = false;

  private async glideTick(): Promise<void> {
    if (this.ticking || this.state.busy) return;
    this.ticking = true;
    try {
      const status = await glideStatus();
      this.applyStatus(status);
      await this.autoStart();
    } catch (e) {
      console.warn("glide status failed:", e);
    } finally {
      this.ticking = false;
    }
  }

  private applyStatus(status: GlideStatus): void {
    this.deadSince = status.running && !status.phoneAlive ? (this.deadSince ?? Date.now()) : null;
    const s = this.state.status;
    if (
      s.running === status.running &&
      s.serial === status.serial &&
      s.captured === status.captured &&
      s.phoneAlive === status.phoneAlive &&
      s.cursorMode === status.cursorMode &&
      s.syncClipboard === status.syncClipboard
    )
      return;
    if (!status.running) this.runningWith = null;
    this.update({ status });
  }

  private async autoStart(): Promise<void> {
    const { prefs, status, serial, busy } = this.state;
    if (!prefs.enabled || busy || !serial || this.setupRunning) return;
    if (status.running && (status.phoneAlive || Date.now() - (this.deadSince ?? 0) < DEAD_GRACE_MS)) return;
    const failed = this.failures.get(serial);
    if (failed && Date.now() < failed.retryAt) return;
    if (status.running) await this.halt(); // stale session from a dropped connection
    await this.start(serial);
  }

  private async start(serial: string): Promise<void> {
    if (this.state.busy) return;
    const prefs = this.state.prefs;
    this.update({ busy: true });
    try {
      const status = await glideStart({
        serial,
        edges: prefs.edges,
        speed: prefs.speed,
        dwellMs: prefs.dwellMs,
        syncClipboard: prefs.syncClipboard,
      });
      this.runningWith = prefs;
      this.failures.delete(serial);
      this.update({ status, error: null, startedOnce: true });
    } catch (e) {
      const count = (this.failures.get(serial)?.count ?? 0) + 1;
      this.failures.set(serial, { count, retryAt: Date.now() + Math.min(RETRY_BASE_MS * 2 ** (count - 1), RETRY_MAX_MS) });
      this.update({ error: errText(e) });
    } finally {
      this.update({ busy: false });
    }
  }

  private async halt(): Promise<void> {
    if (this.restartTimer) clearTimeout(this.restartTimer);
    this.update({ busy: true });
    try {
      await glideStop();
      this.runningWith = null;
      this.update({ status: IDLE_STATUS });
    } catch (e) {
      this.update({ error: errText(e) });
    } finally {
      this.update({ busy: false });
    }
  }

  /** Settings changed: restart a running engine (not while the mouse is on the phone). */
  private scheduleRestart(): void {
    if (this.restartTimer) clearTimeout(this.restartTimer);
    this.restartTimer = setTimeout(() => {
      this.restartTimer = null;
      const r = this.runningWith;
      const p = this.state.prefs;
      const { status } = this.state;
      if (!status.running || !r || !p.enabled) return;
      const changed =
        !sameEdges(r.edges, p.edges) || r.speed !== p.speed || r.dwellMs !== p.dwellMs || r.syncClipboard !== p.syncClipboard;
      if (!changed) return;
      if (status.captured) {
        this.scheduleRestart();
        return;
      }
      const serial = status.serial;
      void this.halt().then(() => (serial ? this.start(serial) : undefined));
    }, 700);
  }

  // ----- Phone setup (companion app + overlay permission) -----

  private async runSetup(serial: string): Promise<void> {
    if (this.setupRunning) return;
    this.setupRunning = true;
    this.setupDone.add(serial);
    this.allowPopupDismissed = false;
    try {
      this.update({ setup: { kind: "checking" } });
      const st = await glideSetupStatus(serial);
      if (st.companionInstalled && st.overlayAllowed === true) {
        this.update({ setup: { kind: "ready" } });
        return;
      }
      if (!st.companionInstalled) this.update({ setup: { kind: "installing" } });
      const res = await glideSetupPhone(serial);
      if (res.state === "ready") {
        this.update({ setup: { kind: "ready" } });
        return;
      }
      this.update({ setup: { kind: "tapAllow" } });
      // Glide can start meanwhile with Android's own pointer; switch once allowed.
      this.setupRunning = false;
      await this.waitForAllow(serial);
    } catch (e) {
      this.update({ setup: { kind: "failed", message: errText(e) } });
    } finally {
      this.setupRunning = false;
    }
  }

  private async waitForAllow(serial: string): Promise<void> {
    const until = Date.now() + ALLOW_WAIT_MS;
    while (Date.now() < until && this.state.serial === serial) {
      await new Promise((r) => setTimeout(r, ALLOW_POLL_MS));
      try {
        const st = await glideSetupStatus(serial);
        if (st.overlayAllowed === true) {
          this.update({ setup: { kind: "ready" } });
          await this.useCompanionCursor();
          return;
        }
      } catch {
        /* phone busy; try again */
      }
    }
    if (this.state.setup.kind === "tapAllow") {
      this.update({
        setup: { kind: "failed", message: "The phone didn't allow Glide's cursor yet. Glide uses Android's own pointer for now." },
      });
    }
  }

  /** After the permission is granted: restart Glide so it draws our own cursor. */
  private async useCompanionCursor(): Promise<void> {
    for (let i = 0; i < 20; i++) {
      const s = this.state.status;
      if (!s.running || s.cursorMode !== "android-pointer" || !s.serial) return;
      if (!s.captured && !this.state.busy) {
        const serial = s.serial;
        await this.halt();
        await this.start(serial);
        return;
      }
      await new Promise((r) => setTimeout(r, 1000));
    }
  }
}

export const control = new ControlController();

/** Subscribe a component to the Control controller (starts it on first use). */
export function useControl(): ControlState {
  useEffect(() => control.init(), []);
  return useSyncExternalStore(control.subscribe, control.getState, control.getState);
}
