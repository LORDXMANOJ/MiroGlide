/**
 * App settings, loaded once at start and saved through the Rust settings store.
 *
 *   const [seen, setSeen] = useSetting("firstRun.welcomeSeen", false);
 *
 * Keys are dotted, camelCase identifiers. List known keys in SETTING_KEYS so they are
 * easy to find.
 */
import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { onSettingChanged, settingsGetAll, settingsSet, type SettingsMap } from "./ipc";

export const SETTING_KEYS = {
  welcomeSeen: "firstRun.welcomeSeen",
  glidePopupSeen: "firstRun.glidePopupSeen",
  wirelessPopupSeen: "firstRun.wirelessPopupSeen",
  // Also read in Rust (src-tauri/src/notifications/mod.rs).
  doNotDisturb: "notifications.doNotDisturb",
  /** Package name -> app name. */
  mutedApps: "notifications.mutedApps",
  openChat: "notifications.openChat",
} as const;

interface SettingsContextValue {
  ready: boolean;
  values: SettingsMap;
  set: (key: string, value: unknown) => void;
}

const SettingsContext = createContext<SettingsContextValue | null>(null);

export function SettingsProvider({ children }: { children: ReactNode }) {
  const [values, setValues] = useState<SettingsMap>({});
  const [ready, setReady] = useState(false);

  useEffect(() => {
    let alive = true;
    settingsGetAll()
      .then((v) => alive && setValues(v))
      .catch(() => undefined)
      .finally(() => alive && setReady(true));
    return () => {
      alive = false;
    };
  }, []);

  // MiroGlide has more than one window: another one may change a setting.
  useEffect(() => {
    const stop = onSettingChanged(({ key, value }) =>
      setValues((prev) => {
        if (JSON.stringify(prev[key]) === JSON.stringify(value ?? undefined)) return prev;
        const { [key]: _, ...rest } = prev;
        return value === null ? rest : { ...rest, [key]: value };
      }),
    );
    return () => void stop.then((f) => f());
  }, []);

  const set = useCallback((key: string, value: unknown) => {
    setValues((prev) => ({ ...prev, [key]: value }));
    settingsSet(key, value).catch((e) => console.error("Could not save setting", key, e));
  }, []);

  const ctx = useMemo(() => ({ ready, values, set }), [ready, values, set]);
  return <SettingsContext.Provider value={ctx}>{children}</SettingsContext.Provider>;
}

export function useSettings(): SettingsContextValue {
  const ctx = useContext(SettingsContext);
  if (!ctx) throw new Error("useSettings must be used inside <SettingsProvider>");
  return ctx;
}

export function useSetting<T>(key: string, fallback: T): [T, (value: T) => void] {
  const { values, set } = useSettings();
  const value = (key in values ? values[key] : fallback) as T;
  const update = useCallback((v: T) => set(key, v), [key, set]);
  return [value, update];
}
