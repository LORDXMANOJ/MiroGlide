import { useEffect, useMemo, useRef, useState } from "react";
import { LoaderCircle, Search, X } from "lucide-react";
import { AppIcon } from "../sections/apps/AppTile";
import { deskWidgetKinds, onDeskWidgetKinds, type LauncherApp, type WidgetKind } from "../lib/ipc";
import { errorText } from "./useDesk";

interface WidgetPickerProps {
  apps: Map<string, LauncherApp>;
  onPick: (kind: WidgetKind) => void;
  onClose: () => void;
}

/** All widgets of the phone, by app. */
export function WidgetPicker({ apps, onPick, onClose }: WidgetPickerProps) {
  const [kinds, setKinds] = useState<WidgetKind[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => dialog.current?.showModal(), []);
  useEffect(() => {
    const stop = onDeskWidgetKinds(setKinds);
    void stop.then(deskWidgetKinds).catch((e) => setProblem(errorText(e)));
    const late = window.setTimeout(() => setProblem("Your phone doesn't answer. Check that it is connected, then try again."), 15_000);
    return () => {
      window.clearTimeout(late);
      void stop.then((f) => f());
    };
  }, []);

  const q = query.trim().toLowerCase();
  const groups = useMemo(() => {
    const byApp = new Map<string, WidgetKind[]>();
    for (const k of kinds ?? []) {
      if (q && !`${k.app} ${k.label}`.toLowerCase().includes(q)) continue;
      byApp.set(k.package, [...(byApp.get(k.package) ?? []), k]);
    }
    return [...byApp.values()].sort((a, b) => a[0].app.localeCompare(b[0].app));
  }, [kinds, q]);

  return (
    <dialog
      ref={dialog}
      className="desk-picker"
      aria-label="Add a widget"
      onClose={onClose}
      onKeyDown={(e) => e.stopPropagation()}
      onPointerDown={(e) => {
        e.stopPropagation();
        if (e.target === dialog.current) dialog.current.close();
      }}
      onWheel={(e) => e.stopPropagation()}
      onContextMenu={(e) => {
        e.stopPropagation();
        e.preventDefault();
      }}
    >
      <div className="desk-picker__body">
        <header className="desk-picker__head">
          <h2>Add a widget</h2>
          <button type="button" className="desk-bar__icon" aria-label="Close" onClick={() => dialog.current?.close()}>
            <X size={18} />
          </button>
        </header>
        <label className="desk-drawer__search">
          <Search size={18} aria-hidden="true" />
          <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Search widgets" aria-label="Search widgets" spellCheck={false} />
        </label>
        <div className="desk-picker__list">
          {problem && !kinds ? (
            <p className="desk-drawer__empty">{problem}</p>
          ) : !kinds ? (
            <p className="desk-drawer__empty">
              <LoaderCircle size={18} className="apps-spin" aria-hidden="true" /> Asking your phone…
            </p>
          ) : groups.length === 0 ? (
            <p className="desk-drawer__empty">{q ? `No widget called “${query.trim()}”.` : "Your phone has no widgets."}</p>
          ) : (
            groups.map((group) => {
              const app = apps.get(group[0].package) ?? { packageName: group[0].package, label: group[0].app, isSystem: true };
              return (
                <section key={app.packageName} className="desk-picker__app">
                  <AppIcon app={app} />
                  <div>
                    <h3>{app.label}</h3>
                    <ul>
                      {group.map((k) => (
                        <li key={k.provider}>
                          <button type="button" onClick={() => onPick(k)}>
                            {k.label}
                          </button>
                        </li>
                      ))}
                    </ul>
                  </div>
                </section>
              );
            })
          )}
        </div>
      </div>
    </dialog>
  );
}
