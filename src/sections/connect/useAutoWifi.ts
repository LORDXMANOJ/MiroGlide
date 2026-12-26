/**
 * Automatic Wi-Fi state, shared by the Connect page, the Home "Wireless" tile and the
 * first-run "Wireless is ready" pop-up.
 *
 *   const { status, setEnabled, refresh } = useAutoWifi();
 *
 * All instances share one cached value, so flipping the switch on Home updates Connect too.
 */
import { useCallback, useEffect, useSyncExternalStore } from "react";
import { autoWifiSetEnabled, autoWifiStatus, type AutoWifiStatus } from "../../lib/ipc";

const POLL_MS = 5000;

let current: AutoWifiStatus | null = null;
const listeners = new Set<() => void>();

function publish(next: AutoWifiStatus) {
  if (JSON.stringify(next) === JSON.stringify(current)) return;
  current = next;
  listeners.forEach((l) => l());
}

function subscribe(l: () => void) {
  listeners.add(l);
  return () => listeners.delete(l);
}

async function load() {
  try {
    publish(await autoWifiStatus());
  } catch {
    /* backend not ready yet; next poll retries */
  }
}

export function useAutoWifi() {
  const status = useSyncExternalStore(subscribe, () => current);

  useEffect(() => {
    load();
    const id = window.setInterval(() => {
      if (document.visibilityState !== "hidden") load();
    }, POLL_MS);
    return () => window.clearInterval(id);
  }, []);

  const setEnabled = useCallback(async (enabled: boolean) => {
    // Optimistic: the switch moves at once.
    if (current) publish({ ...current, enabled });
    try {
      publish(await autoWifiSetEnabled(enabled));
    } catch {
      load();
    }
  }, []);

  return { status, setEnabled, refresh: load };
}
