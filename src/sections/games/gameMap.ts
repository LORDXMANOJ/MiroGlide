/**
 * The controls of one phone game, and the pure logic of their editor: key names,
 * conflicts, geometry, undo. No React and no Tauri in here (tests: gameMap.test.ts).
 *
 * The phone controller and keyboard + mouse use the same map. Positions are parts of the
 * game's picture: x of its width, y and r (radius) of its height.
 */

export const BUTTON_PADS = ["a", "b", "x", "y", "lb", "rb", "lt", "rt", "l3", "r3", "start", "back", "up", "down", "left", "right"] as const;
export const STICK_PADS = ["leftStick", "rightStick", "dpad"] as const;
export type PadName = (typeof BUTTON_PADS)[number] | (typeof STICK_PADS)[number];
export type ControlKind = "button" | "stick" | "look";

export interface Control {
  id: string;
  kind: ControlKind;
  x: number;
  y: number;
  r: number;
  pad: PadName | null;
  /** button: 0 or 1 key; stick: up, left, down, right ("" = not chosen yet); look: none. */
  keys: string[];
}

export interface GameMap {
  version: 1;
  look: { speed: number };
  controls: Control[];
}

export const EMPTY_MAP: GameMap = { version: 1, look: { speed: 1 }, controls: [] };
export const WASD = ["KeyW", "KeyA", "KeyS", "KeyD"];
export const ARROWS = ["ArrowUp", "ArrowLeft", "ArrowDown", "ArrowRight"];
export const STICK_DIRECTIONS = ["Up", "Left", "Down", "Right"] as const;
export const MOUSE_KEYS = ["Mouse0", "Mouse2", "Mouse1", "WheelUp", "WheelDown"];
export const MIN_RADIUS = 0.03;
/** The PC and the phone refuse a map with more. */
export const MAX_CONTROLS = 48;
export const SPEED = { min: 0.2, max: 3, step: 0.1 };

const DEFAULT_RADIUS: Record<ControlKind, number> = { button: 0.07, stick: 0.17, look: 0.26 };

// ---------- names ----------

const KEY_NAMES: Record<string, string> = {
  Mouse0: "Left click", Mouse1: "Middle click", Mouse2: "Right click", WheelUp: "Wheel up", WheelDown: "Wheel down",
  ArrowUp: "Arrow up", ArrowLeft: "Arrow left", ArrowDown: "Arrow down", ArrowRight: "Arrow right",
  ShiftLeft: "Left Shift", ShiftRight: "Right Shift", ControlLeft: "Left Ctrl", ControlRight: "Right Ctrl",
  AltLeft: "Left Alt", AltRight: "Right Alt", Escape: "Esc", Backquote: "`", Minus: "-", Equal: "=",
  BracketLeft: "[", BracketRight: "]", Backslash: "\\", IntlBackslash: "\\", Semicolon: ";", Quote: "'", Comma: ",",
  Period: ".", Slash: "/", CapsLock: "Caps Lock", PageUp: "Page Up", PageDown: "Page Down",
  NumpadAdd: "Num +", NumpadSubtract: "Num -", NumpadMultiply: "Num *", NumpadDivide: "Num /", NumpadDecimal: "Num .", NumpadEnter: "Num Enter",
};
const KEY_CAPS: Record<string, string> = {
  Mouse0: "L click", Mouse1: "M click", Mouse2: "R click", WheelUp: "Wheel ↑", WheelDown: "Wheel ↓",
  ArrowUp: "↑", ArrowLeft: "←", ArrowDown: "↓", ArrowRight: "→",
  ShiftLeft: "Shift", ControlLeft: "Ctrl", AltLeft: "Alt", ShiftRight: "R Shift", ControlRight: "R Ctrl", AltRight: "R Alt",
  CapsLock: "Caps", PageUp: "PgUp", PageDown: "PgDn", Backspace: "Back", Delete: "Del", Insert: "Ins",
};
const PAD_NAMES: Record<PadName, string> = {
  a: "A", b: "B", x: "X", y: "Y", lb: "LB", rb: "RB", lt: "LT", rt: "RT", l3: "L3", r3: "R3", start: "Start", back: "Back",
  up: "D-pad up", down: "D-pad down", left: "D-pad left", right: "D-pad right",
  leftStick: "Left stick", rightStick: "Right stick", dpad: "D-pad",
};
const PAD_CAPS: Partial<Record<PadName, string>> = { up: "D ↑", down: "D ↓", left: "D ←", right: "D →", leftStick: "L", rightStick: "R" };

/** The name of a key in a sentence: "KeyW" -> "W", "Mouse0" -> "Left click". */
export function keyName(code: string): string {
  if (!code) return "No key";
  if (KEY_NAMES[code]) return KEY_NAMES[code];
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit\d$/.test(code)) return code.slice(5);
  if (/^Numpad\d$/.test(code)) return `Num ${code.slice(6)}`;
  return code;
}

/** The short name that fits on a key cap on the picture. */
export const keyCap = (code: string): string => KEY_CAPS[code] ?? keyName(code);
export const padName = (pad: PadName | null): string => (pad ? PAD_NAMES[pad] : "None");
export const padCap = (pad: PadName): string => PAD_CAPS[pad] ?? PAD_NAMES[pad];

export function padsFor(kind: ControlKind): readonly PadName[] {
  if (kind === "button") return BUTTON_PADS;
  return kind === "stick" ? STICK_PADS : ["rightStick", "leftStick"];
}

/** Why a key can't be used, or null when it can. */
export function keyRefused(code: string): string | null {
  if (code === "F8") return "F8 turns keyboard and mouse on and off. Choose another key.";
  if (/^(Meta|OS)/.test(code)) return "Windows keeps this key for itself. Choose another key.";
  // Keys of media keyboards and the like: the PC side can't follow them (src-tauri/src/games/keys.rs).
  if (!code || /^(Unidentified|Audio|Browser|Launch|Media|Fn|Lang|Kana|Convert|NonConvert|IntlRo|IntlYen|Power|Sleep|WakeUp|Eject|F24)/.test(code)) return "This key can't be used. Choose another key.";
  return null;
}

/** "Button E", "Stick W A S D", "Look area": what a control is called in lists and for screen readers. */
export function controlName(c: Control): string {
  if (c.kind === "look") return "Look area";
  const keys = c.keys.filter(Boolean);
  const by = keys.length ? keys.map(c.kind === "stick" ? keyCap : keyName).join(" ") : c.pad ? padName(c.pad) : "without a key";
  return `${c.kind === "stick" ? "Stick" : "Button"} ${by}`;
}

export const hasKeys = (map: GameMap | null): boolean =>
  !!map?.controls.some((c) => c.kind === "look" || c.keys.some(Boolean));

// ---------- conflicts ----------

export interface Conflict {
  /** Key code or pad name. */
  what: string;
  by: "key" | "pad";
  /** Controls that use it; the same id twice when one stick has a key twice. */
  ids: string[];
}

const DPAD_PARTS: readonly string[] = ["up", "down", "left", "right"];

/** Every key and every controller button that is used more than once. */
export function conflicts(map: GameMap): Conflict[] {
  const keys = new Map<string, string[]>();
  const pads = new Map<string, string[]>();
  const add = (to: Map<string, string[]>, what: string, id: string) => to.set(what, [...(to.get(what) ?? []), id]);
  for (const c of map.controls) {
    for (const k of c.keys) if (k) add(keys, k, c.id);
    if (c.pad) add(pads, c.pad, c.id);
  }
  // A stick on the D-pad uses its four directions too.
  const whole = pads.get("dpad");
  if (whole) for (const part of DPAD_PARTS) if (pads.has(part)) pads.set(part, [...whole, ...pads.get(part)!]);
  const twice = (from: Map<string, string[]>, by: Conflict["by"]) =>
    [...from].filter(([, ids]) => ids.length > 1).map(([what, ids]) => ({ what, by, ids }));
  return [...twice(keys, "key"), ...twice(pads, "pad")];
}

// ---------- geometry ----------

const clamp = (v: number, lo: number, hi: number) => Math.min(Math.max(v, lo), Math.max(lo, hi));
const round = (v: number) => Math.round(v * 10000) / 10000;
export const maxRadius = (aspect: number) => Math.min(1, aspect) / 2;

/** Keeps the whole control on the picture. `aspect` is the picture's width / height. */
export function fit(c: Control, aspect: number): Control {
  const r = clamp(c.r, MIN_RADIUS, maxRadius(aspect));
  const rx = r / aspect;
  return { ...c, r: round(r), x: round(clamp(c.x, rx, 1 - rx)), y: round(clamp(c.y, r, 1 - r)) };
}

// ---------- editor ----------

export interface EditorState {
  map: GameMap;
  /** As it is stored now; "reset" goes back to it. */
  saved: GameMap;
  past: GameMap[];
  future: GameMap[];
  selected: string | null;
  aspect: number;
  /** Changes with the same step (one drag, a row of arrow keys) are undone together. */
  step: string | null;
}

export type EditorAction =
  | { type: "load"; map: GameMap | null }
  | { type: "aspect"; aspect: number }
  | { type: "select"; id: string | null }
  | { type: "add"; kind: ControlKind }
  | { type: "place"; id: string; x?: number; y?: number; r?: number; step: string }
  | { type: "nudge"; id: string; dx: number; dy: number }
  | { type: "grow"; id: string; by: number }
  | { type: "key"; id: string; index: number; code: string | null }
  | { type: "stickKeys"; id: string; keys: string[] }
  | { type: "pad"; id: string; pad: PadName | null }
  | { type: "speed"; speed: number }
  | { type: "remove"; id: string }
  | { type: "endStep" }
  | { type: "undo" }
  | { type: "redo" }
  | { type: "reset" }
  | { type: "saved"; map: GameMap };

const MAX_UNDO = 100;

export function openEditor(map: GameMap | null, aspect = 20 / 9): EditorState {
  const m = map ?? EMPTY_MAP;
  return { map: m, saved: m, past: [], future: [], selected: null, aspect, step: null };
}

export const sameMap = (a: GameMap | null, b: GameMap | null): boolean =>
  JSON.stringify(plain(a ?? EMPTY_MAP)) === JSON.stringify(plain(b ?? EMPTY_MAP));

/** Fields in a fixed order: another program may have written them in its own. */
const plain = (m: GameMap) => [m.look.speed, m.controls.map((c) => [c.id, c.kind, c.x, c.y, c.r, c.pad ?? null, c.keys])];

export const isDirty = (s: EditorState): boolean => !sameMap(s.map, s.saved);

export function newId(controls: Control[]): string {
  let n = 1;
  while (controls.some((c) => c.id === `c${n}`)) n++;
  return `c${n}`;
}

function newControl(kind: ControlKind, map: GameMap, aspect: number): Control {
  const pads = new Set(map.controls.map((c) => c.pad));
  const keys = new Set(map.controls.flatMap((c) => c.keys));
  const free = padsFor(kind).find((p) => !pads.has(p) && !(pads.has("dpad") && DPAD_PARTS.includes(p)) && !(p === "dpad" && DPAD_PARTS.some((d) => pads.has(d as PadName))));
  const stickKeys = [WASD, ARROWS].find((set) => set.every((k) => !keys.has(k))) ?? ["", "", "", ""];
  const start = { button: [0.5, 0.5], stick: [0.17, 0.68], look: [0.7, 0.45] }[kind];
  // Beside, not on top of, a control that is there already.
  let [x, y] = start;
  const r = DEFAULT_RADIUS[kind] * Math.min(1, aspect); // smaller in upright games, which are narrow
  const wide = (r * 2.1) / aspect;
  while (map.controls.some((c) => c.kind === kind && Math.abs(c.x - x) < wide * 0.9 && Math.abs(c.y - y) < 0.1) && x < 0.9) x += wide;
  return fit({ id: newId(map.controls), kind, x, y, r, pad: free ?? null, keys: kind === "stick" ? [...stickKeys] : [] }, aspect);
}

export function editorReducer(s: EditorState, a: EditorAction): EditorState {
  const change = (map: GameMap, step: string | null = null, selected = s.selected): EditorState => {
    if (sameMap(map, s.map)) return s;
    const together = step !== null && step === s.step;
    return { ...s, map, selected, step, past: together ? s.past : [...s.past, s.map].slice(-MAX_UNDO), future: [] };
  };
  const edit = (id: string, how: (c: Control) => Control, step: string | null = null) =>
    change({ ...s.map, controls: s.map.controls.map((c) => (c.id === id ? how(c) : c)) }, step);
  const still = (map: GameMap) => (map.controls.some((c) => c.id === s.selected) ? s.selected : null);

  switch (a.type) {
    case "load":
      return openEditor(a.map, s.aspect);
    case "aspect":
      return a.aspect > 0 && Number.isFinite(a.aspect) ? { ...s, aspect: a.aspect } : s;
    case "select":
      return a.id === s.selected ? s : { ...s, selected: a.id, step: null };
    case "add": {
      if (s.map.controls.length >= MAX_CONTROLS) return s;
      if (a.kind === "look" && s.map.controls.some((c) => c.kind === "look")) return s; // one mouse, one look area
      const c = newControl(a.kind, s.map, s.aspect);
      return change({ ...s.map, controls: [...s.map.controls, c] }, null, c.id);
    }
    case "place":
      return edit(a.id, (c) => fit({ ...c, x: a.x ?? c.x, y: a.y ?? c.y, r: a.r ?? c.r }, s.aspect), a.step);
    case "nudge":
      return edit(a.id, (c) => fit({ ...c, x: c.x + a.dx, y: c.y + a.dy }, s.aspect), `nudge ${a.id}`);
    case "grow":
      return edit(a.id, (c) => fit({ ...c, r: c.r + a.by }, s.aspect), `grow ${a.id}`);
    case "key":
      return edit(a.id, (c) => {
        if (c.kind === "look") return c;
        if (c.kind === "button") return { ...c, keys: a.code ? [a.code] : [] };
        return { ...c, keys: STICK_DIRECTIONS.map((_, i) => (i === a.index ? (a.code ?? "") : (c.keys[i] ?? ""))) };
      });
    case "stickKeys":
      return edit(a.id, (c) => (c.kind === "stick" ? { ...c, keys: [...a.keys] } : c));
    case "pad":
      return edit(a.id, (c) => ({ ...c, pad: a.pad }));
    case "speed":
      return change({ ...s.map, look: { speed: Math.round(clamp(a.speed, SPEED.min, SPEED.max) * 10) / 10 } }, "speed");
    case "remove":
      return change({ ...s.map, controls: s.map.controls.filter((c) => c.id !== a.id) }, null, s.selected === a.id ? null : s.selected);
    case "endStep":
      return s.step === null ? s : { ...s, step: null };
    case "undo": {
      const map = s.past[s.past.length - 1];
      return map ? { ...s, map, past: s.past.slice(0, -1), future: [s.map, ...s.future], selected: still(map), step: null } : s;
    }
    case "redo": {
      const [map, ...future] = s.future;
      return map ? { ...s, map, past: [...s.past, s.map], future, selected: still(map), step: null } : s;
    }
    case "reset":
      return change(s.saved, null, still(s.saved));
    case "saved":
      return { ...s, saved: a.map, step: null };
  }
}

/** Sticks need all four directions; says which controls can't work with keys yet. */
export const unfinishedSticks = (map: GameMap): Control[] =>
  map.controls.filter((c) => c.kind === "stick" && c.keys.some(Boolean) && c.keys.filter(Boolean).length < 4);
