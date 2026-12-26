/**
 * Appearance settings (accent colour, reduce motion) applied to the whole window by
 * overriding design tokens on <html>. Applied once when the app loads (this module is
 * imported by the Settings page, which the section list imports at start) and again
 * whenever the user changes a setting.
 */
import { useEffect } from "react";
import { settingsGetAll, type SettingsMap } from "../../lib/ipc";
import { useSetting } from "../../lib/settings";

export const APPEARANCE_KEYS = {
  accent: "appearance.accent",
  reduceMotion: "appearance.reduceMotion",
} as const;

export interface AccentChoice {
  id: string;
  label: string;
  /** r g b */
  rgb: [number, number, number];
}

export const ACCENTS: AccentChoice[] = [
  { id: "sky", label: "Sky", rgb: [90, 200, 250] },
  { id: "blue", label: "Blue", rgb: [10, 132, 255] },
  { id: "teal", label: "Teal", rgb: [64, 220, 190] },
  { id: "green", label: "Green", rgb: [48, 209, 88] },
  { id: "violet", label: "Violet", rgb: [175, 140, 255] },
  { id: "pink", label: "Pink", rgb: [255, 100, 160] },
  { id: "orange", label: "Orange", rgb: [255, 159, 10] },
];

export const DEFAULT_ACCENT = "sky";

export function applyAppearance(accentId: unknown, reduceMotion: unknown) {
  const root = document.documentElement;
  const accent = ACCENTS.find((a) => a.id === accentId) ?? ACCENTS[0];
  const [r, g, b] = accent.rgb;
  if (accent.id === DEFAULT_ACCENT) {
    root.style.removeProperty("--accent");
    root.style.removeProperty("--accent-soft");
    root.style.removeProperty("--accent-line");
  } else {
    root.style.setProperty("--accent", `rgb(${r} ${g} ${b})`);
    root.style.setProperty("--accent-soft", `rgb(${r} ${g} ${b} / 0.16)`);
    root.style.setProperty("--accent-line", `rgb(${r} ${g} ${b} / 0.38)`);
  }
  for (const name of ["--dur-fast", "--dur-base", "--dur-slow"]) {
    if (reduceMotion === true) root.style.setProperty(name, "0ms");
    else root.style.removeProperty(name);
  }
  root.dataset.reduceMotion = reduceMotion === true ? "true" : "false";
}

// Apply saved appearance as soon as the app starts.
if (typeof document !== "undefined") {
  settingsGetAll()
    .then((all: SettingsMap) => applyAppearance(all[APPEARANCE_KEYS.accent], all[APPEARANCE_KEYS.reduceMotion]))
    .catch(() => undefined);
}

/** Appearance values plus setters; keeps <html> in sync. */
export function useAppearance() {
  const [accent, setAccent] = useSetting<string>(APPEARANCE_KEYS.accent, DEFAULT_ACCENT);
  const [reduceMotion, setReduceMotion] = useSetting<boolean>(APPEARANCE_KEYS.reduceMotion, false);
  useEffect(() => applyAppearance(accent, reduceMotion), [accent, reduceMotion]);
  return { accent, setAccent, reduceMotion, setReduceMotion };
}
