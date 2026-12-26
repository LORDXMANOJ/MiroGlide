import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import {
  AppWindow,
  Bell,
  BellOff,
  Camera,
  ClipboardCopy,
  Gamepad2,
  LayoutDashboard,
  LoaderCircle,
  MousePointer2,
  ScreenShare,
  Search,
  SlidersHorizontal,
  Volume2,
  Wifi,
  type LucideIcon,
} from "lucide-react";
import { useNav } from "../app/router";
import { SECTIONS } from "../app/sections";
import { appsList, deskOpen, desktopOpen, notificationsDismiss, type LauncherApp } from "../lib/ipc";
import { useNotifications } from "../lib/notifications";
import { usePhone } from "../lib/phone";
import { SETTING_KEYS, useSetting } from "../lib/settings";
import { AppIcon } from "../sections/apps/AppTile";
import { useAutoWifi } from "../sections/connect/useAutoWifi";
import { control, useControl } from "../sections/control/controller";
import type { InfoPanel } from "./InfoBar";
import "./palette.css";

interface Command {
  id: string;
  group: "Actions" | "Go to" | "Phone apps";
  label: string;
  /** Other words people may type for it. */
  words?: string;
  icon?: LucideIcon;
  app?: LauncherApp;
  keys?: string;
  /** Shown while a slow command runs. */
  busy?: string;
  run: () => void | Promise<unknown>;
}

const MAX_APPS = 6;
const MAX_RECENT = 4;
const NONE: string[] = [];

/** Every typed word must start a word of the label (best) or of its other words. */
function score(c: Command, query: string): number {
  const label = c.label.toLowerCase();
  if (label.startsWith(query)) return 3;
  const inLabel = label.split(/[^\p{L}\p{N}]+/u);
  const all = [...inLabel, ...(c.words ?? "").split(" ")];
  const typed = query.split(/\s+/);
  if (typed.every((t) => inLabel.some((w) => w.startsWith(t)))) return 2;
  if (typed.every((t) => all.some((w) => w.startsWith(t)))) return 1;
  return 0;
}

/** Apps of the phone, kept for the next time the palette opens. */
let appsCache: { serial: string; apps: LauncherApp[] } | null = null;

function usePhoneApps(serial: string | null): LauncherApp[] {
  const [apps, setApps] = useState<LauncherApp[]>(() => (appsCache?.serial === serial ? appsCache.apps : []));
  useEffect(() => {
    if (!serial || appsCache?.serial === serial) return;
    let alive = true;
    appsList(serial)
      .then((list) => {
        appsCache = { serial, apps: list };
        if (alive) setApps(list);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [serial]);
  return apps;
}

function useCommands(onShowPanel: (panel: InfoPanel) => void): Command[] {
  const { go } = useNav();
  const { phone, online } = usePhone();
  const serial = online && phone ? phone.serial : null;
  const name = phone?.name ?? "Your phone";
  const c = useControl();
  const wifi = useAutoWifi();
  const { items } = useNotifications();
  const [quiet, setQuiet] = useSetting(SETTING_KEYS.doNotDisturb, false);
  const apps = usePhoneApps(serial);

  return useMemo(() => {
    const list: Command[] = [];
    if (serial) {
      list.push(
        c.mirror.running
          ? { id: "mirror", group: "Actions", label: "Stop mirroring", words: "screen", icon: ScreenShare, run: () => control.stopMirror() }
          : { id: "mirror", group: "Actions", label: "Mirror screen", words: "show phone display cast", icon: ScreenShare, busy: "Opening…", run: () => control.startMirror(name) },
        { id: "desk", group: "Actions", label: "Open desktop", words: "full screen dex home launcher windows", icon: LayoutDashboard, keys: "Ctrl D", run: () => deskOpen() },
        { id: "screenshot", group: "Actions", label: "Take a screenshot", words: "capture picture", icon: Camera, run: () => go("files", { tab: "captures", action: "screenshot" }) },
        { id: "game-controls", group: "Actions", label: "Set up game controls", words: "games keyboard mouse keys mapper gamepad controller play", icon: Gamepad2, run: () => go("games") },
      );
    }
    list.push({ id: "notifications", group: "Actions", label: "Show notifications", words: "messages inbox reply", icon: Bell, keys: "Ctrl I", run: () => onShowPanel("inbox") });
    list.push({ id: "sound", group: "Actions", label: "Show sound", words: "volume music media ringtone alarm loud", icon: Volume2, keys: "Ctrl M", run: () => onShowPanel("sound") });
    list.push({ id: "quiet", group: "Actions", label: `Turn do not disturb ${quiet ? "off" : "on"}`, words: "mute silent notifications pop-ups", icon: BellOff, run: () => setQuiet(!quiet) });
    if (items.length)
      list.push({ id: "clear", group: "Actions", label: "Clear all notifications", words: "dismiss remove", icon: BellOff, run: () => notificationsDismiss(items.map((n) => n.id)) });
    list.push(
      { id: "glide", group: "Actions", label: `Turn Glide ${c.prefs.enabled ? "off" : "on"}`, words: "mouse cursor keyboard edge", icon: MousePointer2, run: () => control.setPrefs({ enabled: !c.prefs.enabled }) },
      { id: "edges", group: "Actions", label: "Choose Glide edges", words: "side left right top bottom speed", icon: SlidersHorizontal, run: () => go("control", { focus: "glide" }) },
      { id: "clipboard", group: "Actions", label: `Turn clipboard sync ${c.prefs.syncClipboard ? "off" : "on"}`, words: "copy paste", icon: ClipboardCopy, run: () => control.setPrefs({ syncClipboard: !c.prefs.syncClipboard }) },
    );
    if (wifi.status) {
      const on = wifi.status.enabled;
      list.push({ id: "wifi", group: "Actions", label: `Turn wireless ${on ? "off" : "on"}`, words: "wifi wi-fi automatic", icon: Wifi, run: () => wifi.setEnabled(!on) });
    }
    SECTIONS.forEach((s, i) => list.push({ id: `go:${s.id}`, group: "Go to", label: s.label, words: "open page", icon: s.icon, keys: `Ctrl ${i + 1}`, run: () => go(s.id) }));
    if (serial)
      for (const app of apps)
        list.push({ id: `app:${app.packageName}`, group: "Phone apps", label: app.label, words: "open app", app, busy: `Opening ${app.label}…`, run: () => desktopOpen(serial, app.packageName, app.label) });
    return list;
  }, [serial, name, c.mirror.running, c.prefs.enabled, c.prefs.syncClipboard, wifi, items, apps, go, quiet, setQuiet, onShowPanel]);
}

/** Ctrl+K: find a page, an action or a phone app by typing. Opens and closes at once, on purpose. */
export function CommandPalette({ onClose, onShowPanel }: { onClose: () => void; onShowPanel: (panel: InfoPanel) => void }) {
  const commands = useCommands(onShowPanel);
  const [recent, setRecent] = useSetting<string[]>("palette.recent", NONE);
  const [query, setQuery] = useState("");
  const [at, setAt] = useState(0);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const active = useRef<HTMLLIElement>(null);

  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    input.current?.focus();
    return () => {
      if (!document.activeElement || document.activeElement === document.body) opener?.focus?.();
    };
  }, []);

  const groups = useMemo(() => {
    const q = query.trim().toLowerCase();
    const out: { title: string; items: Command[] }[] = [];
    if (!q) {
      const last = recent.flatMap((id) => commands.find((c) => c.id === id) ?? []);
      if (last.length) out.push({ title: "Recent", items: last });
      for (const g of ["Actions", "Go to"] as const) out.push({ title: g, items: commands.filter((c) => c.group === g && !last.includes(c)) });
    } else {
      const hits = commands
        .map((c) => ({ c, s: score(c, q) }))
        .filter((h) => h.s > 0)
        .sort((a, b) => b.s - a.s);
      for (const g of ["Actions", "Go to", "Phone apps"] as const) {
        const own = hits.filter((h) => h.c.group === g);
        const items = own.map((h) => h.c).slice(0, g === "Phone apps" ? MAX_APPS : undefined);
        if (items.length) out.push({ title: g, items });
      }
      // The group with the best match comes first.
      const best = (g: { items: Command[] }) => score(g.items[0], q);
      out.sort((a, b) => best(b) - best(a));
    }
    return out.filter((g) => g.items.length);
  }, [commands, query, recent]);
  const flat = groups.flatMap((g) => g.items);
  const index = Math.min(at, flat.length - 1);

  useEffect(() => {
    void active.current?.scrollIntoView({ block: "nearest" });
  }, [index, query]);

  const run = async (c: Command) => {
    if (busy) return;
    setError(null);
    setRecent([c.id, ...recent.filter((id) => id !== c.id)].slice(0, MAX_RECENT));
    if (!c.busy) onClose();
    else setBusy(c.busy);
    try {
      await c.run();
      if (c.busy) onClose();
    } catch (e) {
      setBusy(null);
      setError(String(e).replace(/^Error:\s*/, ""));
    }
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") onClose();
    else if (e.key === "Enter" && flat[index]) void run(flat[index]);
    else if (e.key === "ArrowDown") setAt((index + 1) % Math.max(1, flat.length));
    else if (e.key === "ArrowUp") setAt((index - 1 + flat.length) % Math.max(1, flat.length));
    else if (e.key !== "Tab") return; // Tab: the search box is the only stop
    e.preventDefault();
  };

  return createPortal(
    <div className="palette-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="palette" role="dialog" aria-modal="true" aria-label="Search and commands" onKeyDown={onKey}>
        <div className="palette__search">
          {busy ? <LoaderCircle className="palette__spin" aria-hidden="true" /> : <Search aria-hidden="true" />}
          <input
            ref={input}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setAt(0);
            }}
            placeholder="Search actions, pages and phone apps"
            aria-label="Search actions, pages and phone apps"
            role="combobox"
            aria-expanded="true"
            aria-controls="palette-list"
            aria-activedescendant={flat[index] ? `palette-${index}` : undefined}
            autoComplete="off"
            spellCheck={false}
          />
          <kbd>Esc</kbd>
        </div>
        {(busy || error) && (
          <p className={error ? "palette__note palette__note--error" : "palette__note"} role={error ? "alert" : "status"}>
            {error ?? busy}
          </p>
        )}
        {flat.length === 0 ? (
          <p className="palette__none">Nothing found for “{query.trim()}”.</p>
        ) : (
          <div id="palette-list" className="palette__list" role="listbox" aria-label="Results">
            {groups.map((g) => (
              <ul key={g.title} role="group" aria-label={g.title}>
                <li className="palette__group" role="presentation">
                  {g.title}
                </li>
                {g.items.map((c) => {
                  const i = flat.indexOf(c);
                  const Icon = c.icon ?? AppWindow;
                  return (
                    <li
                      key={c.id}
                      ref={i === index ? active : undefined}
                      id={`palette-${i}`}
                      role="option"
                      aria-selected={i === index}
                      className="palette__item"
                      onPointerMove={() => i !== index && setAt(i)}
                      onClick={() => void run(c)}
                    >
                      {c.app ? <AppIcon app={c.app} size="xs" /> : <Icon aria-hidden="true" />}
                      <span>{c.label}</span>
                      {c.keys && (
                        <span className="palette__keys">
                          {c.keys.split(" ").map((k) => (
                            <kbd key={k}>{k}</kbd>
                          ))}
                        </span>
                      )}
                    </li>
                  );
                })}
              </ul>
            ))}
          </div>
        )}
      </div>
    </div>,
    document.body,
  );
}
