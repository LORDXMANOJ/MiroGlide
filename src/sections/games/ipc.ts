/**
 * Typed wrappers for the games commands, the same way as src/lib/ipc.ts does it.
 * Preview data in the browser: `?preview=phone`, `?preview=none`, `&games=none`, `&pad=on`.
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { desktopList, isTauri } from "../../lib/ipc";
import type { GameMap } from "./gameMap";

export interface GameApp {
  packageName: string;
  label: string;
  /** Android says so, or the user does. */
  isGame: boolean;
  map: GameMap | null;
  controller: boolean;
  keyboard: boolean;
}

export interface GamesStatus {
  /** The game that is open now. */
  package: string | null;
  keyboard: boolean;
  controller: boolean;
  /** Games whose ban warning was accepted. */
  warned: string[];
}

export function gamesList(serial: string): Promise<GameApp[]> {
  if (!isTauri) return wait(preview.apps.map((a) => ({ ...a, keyboard: preview.keyboard.has(a.packageName) })), 400);
  return invoke<GameApp[]>("games_list", { serial });
}

/** `null` = whatever Android says. */
export function gamesSet(packageName: string, isGame: boolean | null): Promise<void> {
  if (!isTauri) return change(packageName, (a) => ({ ...a, isGame: isGame ?? PREVIEW_GAMES.has(packageName) }));
  return invoke<void>("games_set", { packageName, isGame });
}

export function gamesMapSet(packageName: string, map: GameMap | null): Promise<void> {
  if (!isTauri) return change(packageName, (a) => ({ ...a, map }));
  return invoke<void>("games_map_set", { packageName, map });
}

/** What the game shows right now. Fails while the game isn't open. */
export async function gamesPicture(serial: string, packageName: string): Promise<Blob> {
  if (!isTauri) {
    const open = (await desktopList()).some((w) => w.packageName === packageName);
    if (!open) throw new Error("The game isn't open.");
    return wait(new Blob([PREVIEW_PICTURE], { type: "image/svg+xml" }), 500);
  }
  return new Blob([await invoke<ArrayBuffer>("games_picture", { serial, packageName })]);
}

export function gamesKeyboard(packageName: string, on: boolean): Promise<void> {
  if (!isTauri) {
    if (on) preview.keyboard.add(packageName);
    else preview.keyboard.delete(packageName);
    return told();
  }
  return invoke<void>("games_keyboard", { packageName, on });
}

export async function gamesStatus(): Promise<GamesStatus> {
  if (!isTauri) {
    const open = (await desktopList()).filter((w) => PREVIEW_GAMES.has(w.packageName)).pop()?.packageName ?? null;
    return { package: open, keyboard: !!open && preview.keyboard.has(open), controller: !!open && preview.pad, warned: [...preview.warned] };
  }
  return invoke<GamesStatus>("games_status");
}

export function gamesAcceptRisk(packageName: string): Promise<void> {
  if (!isTauri) {
    preview.warned.add(packageName);
    return told();
  }
  return invoke<void>("games_accept_risk", { packageName });
}

/** Calls back when the games, their controls or the state of keyboard and controller changed. */
export async function onGamesChanged(callback: () => void): Promise<() => void> {
  if (!isTauri) {
    listeners.add(callback);
    return () => void listeners.delete(callback);
  }
  return listen("games://changed", callback);
}

// ---------- browser preview ----------

const query = new URLSearchParams(typeof window === "undefined" ? "" : window.location.search);
const listeners = new Set<() => void>();
const wait = <T,>(value: T, ms: number) => new Promise<T>((r) => setTimeout(() => r(value), ms));
const told = async () => listeners.forEach((l) => l());

const PREVIEW_MAP: GameMap = {
  version: 1,
  look: { speed: 1 },
  controls: [
    { id: "c1", kind: "stick", x: 0.14, y: 0.7, r: 0.17, pad: "leftStick", keys: ["KeyW", "KeyA", "KeyS", "KeyD"] },
    { id: "c2", kind: "look", x: 0.6, y: 0.42, r: 0.27, pad: "rightStick", keys: [] },
    { id: "c3", kind: "button", x: 0.9, y: 0.62, r: 0.085, pad: "rt", keys: ["Mouse0"] },
    { id: "c4", kind: "button", x: 0.93, y: 0.36, r: 0.06, pad: "lt", keys: ["Mouse2"] },
    { id: "c5", kind: "button", x: 0.8, y: 0.84, r: 0.06, pad: "a", keys: ["Space"] },
    { id: "c6", kind: "button", x: 0.9, y: 0.88, r: 0.055, pad: "b", keys: ["KeyC"] },
    { id: "c7", kind: "button", x: 0.69, y: 0.88, r: 0.055, pad: "x", keys: ["KeyR"] },
  ],
};
const PREVIEW_LIST: [string, string, GameMap | null][] = [
  ["BGMI", "com.pubg.imobile", PREVIEW_MAP],
  ["Asphalt Legends Unite", "com.gameloft.android.ANMP.GloftA9HM", null],
  ["Minecraft", "com.mojang.minecraftpe", { ...PREVIEW_MAP, controls: PREVIEW_MAP.controls.slice(0, 5) }],
  ["Alto's Odyssey", "com.noodlecake.altosodyssey", null],
  ["Chess", "com.chess", null],
];
const PREVIEW_GAMES = new Set(query.get("games") === "none" ? [] : PREVIEW_LIST.map(([, pkg]) => pkg));
const other = (label: string, packageName: string) => ({ label, packageName, isGame: false, map: null, controller: false, keyboard: false });
const preview = {
  apps: [
    ...PREVIEW_LIST.map(([label, packageName, map]) => ({ ...other(label, packageName), isGame: PREVIEW_GAMES.has(packageName), map })),
    other("WhatsApp", "com.whatsapp"), other("Gmail", "com.google.android.gm"), other("Spotify", "com.spotify.music"),
    other("Camera", "com.google.android.GoogleCamera"), other("YouTube", "com.google.android.youtube"), other("Chrome", "com.android.chrome"),
    other("Steam Link", "com.valvesoftware.steamlink"), other("Discord", "com.discord"), other("Maps", "com.google.android.apps.maps"),
  ] as GameApp[],
  keyboard: new Set<string>(),
  warned: new Set<string>(),
  pad: query.get("pad") === "on",
};

function change(packageName: string, how: (a: GameApp) => GameApp): Promise<void> {
  preview.apps = preview.apps.map((a) => (a.packageName === packageName ? how(a) : a));
  return told();
}

/** A made-up game scene with its own touch buttons, so the controls have something to sit on. */
const ring = (x: number, y: number, r: number) =>
  `<circle cx="${x * 2000}" cy="${y * 900}" r="${r * 900}" fill="#fff" fill-opacity=".14" stroke="#fff" stroke-opacity=".5" stroke-width="4"/>`;
const PREVIEW_PICTURE = `<svg xmlns="http://www.w3.org/2000/svg" width="2000" height="900" viewBox="0 0 2000 900">
<defs><linearGradient id="s" x2="0" y2="1"><stop stop-color="#7fb2d9"/><stop offset="1" stop-color="#e9dcc0"/></linearGradient></defs>
<rect width="2000" height="900" fill="url(#s)"/><path d="M0 470 340 300l250 150 330-220 380 240 300-150 400 170v440H0z" fill="#7d94a0"/>
<path d="M0 560q500-110 1000-40t1000-10v390H0z" fill="#8a9a5b"/><path d="M0 700q700-120 2000 10v190H0z" fill="#6f7f45"/>
<path d="M1180 520h210v-120l-105-70-105 70z" fill="#c9b28a"/><path d="M1240 520v-70h50v70z" fill="#5d4c36"/>
<rect x="960" y="560" width="60" height="150" rx="24" fill="#3c4438"/><circle cx="990" cy="535" r="30" fill="#50584a"/>
<rect x="1760" y="30" width="200" height="200" rx="14" fill="#20302a" fill-opacity=".7"/>
${ring(0.14, 0.7, 0.17)}${ring(0.9, 0.62, 0.085)}${ring(0.93, 0.36, 0.06)}${ring(0.8, 0.84, 0.06)}${ring(0.9, 0.88, 0.055)}${ring(0.69, 0.88, 0.055)}</svg>`;
