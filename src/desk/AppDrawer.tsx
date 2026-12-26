import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { LoaderCircle, Search } from "lucide-react";
import { AppIcon } from "../sections/apps/AppTile";
import type { LauncherApp } from "../lib/ipc";

interface AppDrawerProps {
  apps: LauncherApp[] | null;
  /** Typed on the desk before the drawer was there. */
  typed: string;
  opening: string[];
  onOpen: (app: LauncherApp) => void;
  onMenu: (app: LauncherApp, at: { x: number; y: number }) => void;
  onClose: () => void;
}

function matches(app: LauncherApp, q: string): number {
  const label = app.label.toLowerCase();
  if (label.startsWith(q)) return 3;
  if (label.split(/[^\p{L}\p{N}]+/u).some((w) => w.startsWith(q))) return 2;
  return label.includes(q) ? 1 : 0;
}

/** All apps of the phone, pulled up over the whole desktop. */
export function AppDrawer({ apps, typed, opening, onOpen, onMenu, onClose }: AppDrawerProps) {
  const [query, setQuery] = useState(typed);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  useEffect(() => input.current?.focus(), []);

  const q = query.trim().toLowerCase();
  const shown = useMemo(() => {
    if (!apps || !q) return apps ?? [];
    return apps
      .map((a) => [a, matches(a, q)] as const)
      .filter(([, s]) => s > 0)
      .sort((a, b) => b[1] - a[1])
      .map(([a]) => a);
  }, [apps, q]);

  const onKey = (e: KeyboardEvent) => {
    const tiles = Array.from(list.current?.querySelectorAll<HTMLElement>("button") ?? []);
    const at = tiles.indexOf(document.activeElement as HTMLElement);
    const cols = list.current ? getComputedStyle(list.current).gridTemplateColumns.split(" ").length : 1;
    const focus = (i: number) => (i < 0 ? input.current?.focus() : tiles[Math.min(i, tiles.length - 1)]?.focus());
    if (at < 0) {
      if (e.key === "ArrowDown") focus(0);
      else if (e.key === "Enter" && shown[0]) onOpen(shown[0]);
      else return;
    } else if (e.key === "ArrowRight") focus(at + 1);
    else if (e.key === "ArrowLeft") focus(Math.max(0, at - 1));
    else if (e.key === "ArrowDown") focus(at + cols);
    else if (e.key === "ArrowUp") focus(at - cols);
    else if (e.key.length === 1 && e.key !== " " && !e.ctrlKey && !e.altKey) {
      setQuery((v) => v + e.key);
      focus(-1);
    } else return;
    e.preventDefault();
  };

  // Pull down from the top of the list: back to the desktop.
  const pull = (e: React.PointerEvent) => {
    if ((e.target as Element).closest("button, input")) return;
    const from = e.clientY;
    const onUp = (u: PointerEvent) => {
      window.removeEventListener("pointerup", onUp);
      if (u.clientY - from > 70 || Math.abs(u.clientY - from) < 4) onClose();
    };
    window.addEventListener("pointerup", onUp);
  };

  return (
    <section className="desk-drawer" role="dialog" aria-label="All apps" onKeyDown={onKey} onPointerDown={pull}>
      <label className="desk-drawer__search">
        <Search size={18} aria-hidden="true" />
        <input ref={input} value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Search your phone's apps" aria-label="Search your phone's apps" spellCheck={false} />
      </label>
      {!apps ? (
        <p className="desk-drawer__empty">
          <LoaderCircle size={18} className="apps-spin" aria-hidden="true" /> Getting your apps…
        </p>
      ) : shown.length === 0 ? (
        <p className="desk-drawer__empty">No app called “{query.trim()}”.</p>
      ) : (
        <ul className="desk-drawer__list" ref={list}>
          {shown.map((app) => (
            <li key={app.packageName}>
              <button
                type="button"
                className="desk-icon"
                aria-busy={opening.includes(app.packageName) || undefined}
                onClick={() => onOpen(app)}
                onContextMenu={(e) => onMenu(app, { x: e.clientX, y: e.clientY })}
              >
                <span className="desk-icon__art">
                  <AppIcon app={app} />
                </span>
                <span className="desk-icon__label">{app.label}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
