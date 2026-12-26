/**
 * Real app icons from the phone: `useAppIcon("com.whatsapp")` is a data URL, or undefined
 * while it isn't known. Icons are kept on this PC, so they show at once after the first time.
 */
import { useSyncExternalStore } from "react";
import { appsIcons, onAppIcon } from "./ipc";

let icons: Record<string, string> = {};
let started = false;
const listeners = new Set<() => void>();
const tell = () => listeners.forEach((l) => l());

function subscribe(listener: () => void) {
  listeners.add(listener);
  if (!started) {
    started = true;
    void onAppIcon(({ packageName, icon }) => {
      icons = { ...icons, [packageName]: icon };
      tell();
    })
      .then(appsIcons)
      .then((all) => {
        icons = { ...all, ...icons };
        tell();
      })
      .catch(() => undefined);
  }
  return () => {
    listeners.delete(listener);
  };
}

export function useAppIcon(packageName: string): string | undefined {
  return useSyncExternalStore(subscribe, () => icons[packageName]);
}
