/** Shared by the desk and the bar: the phone's apps, their open windows and the saved layout. */
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  appsList,
  desktopClose,
  desktopList,
  desktopOpen,
  desktopSetShape,
  onDesktopChanged,
  type DesktopWindow,
  type LauncherApp,
  type WindowShape,
} from "../lib/ipc";
import { usePhone } from "../lib/phone";
import { useSetting } from "../lib/settings";
import { firstLayout, isLayout, type DeskLayout } from "./layout";

export const errorText = (e: unknown) => String(e).replace(/^Error:\s*/, "");

/** `null` until the phone has told. Kept while the phone is away, so the icons stay. */
export function useApps(): LauncherApp[] | null {
  const { phone, online } = usePhone();
  const serial = online && phone ? phone.serial : null;
  const [apps, setApps] = useState<LauncherApp[] | null>(null);
  useEffect(() => {
    if (!serial) return;
    let alive = true;
    appsList(serial)
      .then((list) => alive && setApps(list))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [serial]);
  return apps;
}

/** Layout, how to change it, and whether the user has one of their own already. */
export function useDeskLayout(apps: LauncherApp[] | null): [DeskLayout | null, (change: (l: DeskLayout) => DeskLayout) => void, boolean] {
  const [saved, save] = useSetting<unknown>("desk.layout", null);
  const layout = useMemo(() => (isLayout(saved) ? saved : apps ? firstLayout(apps) : null), [saved, apps]);
  const change = useCallback(
    (f: (l: DeskLayout) => DeskLayout) => {
      if (!layout) return;
      const next = f(layout);
      if (next !== layout) save(next);
    },
    [layout, save],
  );
  return [layout, change, isLayout(saved)];
}

const POLL_MS = 1000;

export function useWindows(): DesktopWindow[] {
  const [windows, setWindows] = useState<DesktopWindow[]>([]);
  useEffect(() => {
    let alive = true;
    const load = () =>
      desktopList()
        .then((list) => alive && setWindows((prev) => (JSON.stringify(prev) === JSON.stringify(list) ? prev : list)))
        .catch(() => undefined);
    void load();
    const id = window.setInterval(load, POLL_MS); // which one is used or minimised
    const stop = onDesktopChanged(() => void load());
    return () => {
      alive = false;
      window.clearInterval(id);
      void stop.then((f) => f());
    };
  }, []);
  return windows;
}

/** Opens apps in windows; `opening` holds the ones on their way. */
export function useOpenApp(onError: (text: string) => void) {
  const { phone, online } = usePhone();
  const serial = online && phone ? phone.serial : null;
  const [opening, setOpening] = useState<string[]>([]);
  const open = useCallback(
    async (app: LauncherApp) => {
      if (!serial) return onError("Your phone isn't connected right now.");
      setOpening((o) => [...o, app.packageName]);
      try {
        await desktopOpen(serial, app.packageName, app.label);
      } catch (e) {
        onError(errorText(e));
      } finally {
        setOpening((o) => o.filter((p) => p !== app.packageName));
      }
    },
    [serial, onError],
  );
  return { open, opening };
}

/** An open window of the app opens again in the new shape. */
export async function switchShape(app: LauncherApp, to: WindowShape, tell: (text: string) => void, reopen: (app: LauncherApp) => Promise<void>) {
  try {
    await desktopSetShape(app.packageName, to);
    const window = (await desktopList()).find((w) => w.packageName === app.packageName);
    if (window) {
      await desktopClose(window.id);
      await reopen(app);
    } else tell(`${app.label} now opens ${to === "phone" ? "in the shape of your phone" : "in a window you can resize freely"}.`);
  } catch (e) {
    tell(errorText(e));
  }
}

/** A short message that goes away by itself. */
export function useNote(): [string | null, (text: string) => void] {
  const [note, setNote] = useState<string | null>(null);
  const show = useCallback((text: string) => setNote(text), []);
  useEffect(() => {
    if (!note) return;
    const id = window.setTimeout(() => setNote(null), 5000);
    return () => window.clearTimeout(id);
  }, [note]);
  return [note, show];
}

export function useClock(): Date {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    let id: number;
    const tick = () => {
      setNow(new Date());
      id = window.setTimeout(tick, 60_000 - (Date.now() % 60_000) + 20);
    };
    id = window.setTimeout(tick, 60_000 - (Date.now() % 60_000) + 20);
    return () => window.clearTimeout(id);
  }, []);
  return now;
}
