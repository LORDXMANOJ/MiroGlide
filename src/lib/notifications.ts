/**
 * Phone notifications, shared by the info bar, the notifications panel and Home.
 *
 *   const { available, unread, items, calls, link, message } = useNotifications();
 *
 * Everything is received in Rust (src-tauri/src/notifications), also while the window is
 * hidden. This only shows the current list and is told when it changes.
 */
import { useSyncExternalStore } from "react";
import { notificationsState, onNotificationsChanged, type NotificationsState } from "./ipc";

export type { NotificationsState, PhoneCall, PhoneNotification } from "./ipc";

let current: NotificationsState = { available: false, unread: 0, items: [], calls: [], link: "waiting", message: null };
let started = false;
const listeners = new Set<() => void>();

async function load() {
  try {
    current = await notificationsState();
    listeners.forEach((l) => l());
  } catch {
    /* backend not ready yet: the next change loads it */
  }
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  if (!started) {
    started = true;
    void onNotificationsChanged(() => void load()).then(load);
  }
  return () => {
    listeners.delete(listener);
  };
}

export function useNotifications(): NotificationsState {
  return useSyncExternalStore(subscribe, () => current);
}
