import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { AppWindow, CircleStop, Scaling, Download, Info, LayoutGrid, RefreshCw, SearchX, Smartphone, Trash2 } from "lucide-react";
import { Button, EmptyState, GlassPanel, Modal, PageHeader, SearchField } from "../../components";
import { useNav } from "../../app/router";
import { usePhone } from "../../lib/phone";
import {
  appsExportApk,
  appsForceStop,
  appsList,
  appsOpenInfo,
  appsShowInFolder,
  appsUninstall,
  desktopCascade,
  desktopClose,
  desktopCloseAll,
  desktopFocus,
  desktopList,
  desktopOpen,
  desktopSetShape,
  desktopShape,
  desktopTile,
  type DesktopWindow,
  type LauncherApp,
  type WindowShape,
} from "../../lib/ipc";
import { AppTile, AppIcon } from "./AppTile";
import { AppMenu, type AppMenuEntry } from "./AppMenu";
import { Taskbar } from "./Taskbar";
import { DropOverlay, InstallTray, useAppDrop, useInstallQueue } from "./InstallTray";
import "./apps.css";

const WINDOW_POLL_MS = 1500;

/** Last app list per phone, so coming back to Apps shows the grid at once. */
let cache: { serial: string; apps: LauncherApp[] } | null = null;

interface Toast {
  text: string;
  tone?: "error";
  action?: { label: string; run: () => void };
}

function useToast() {
  const [toast, setToast] = useState<Toast | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const show = useCallback((t: Toast) => {
    setToast(t);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setToast(null), t.action ? 9000 : 5000);
  }, []);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  return { toast, show, hide: () => setToast(null) };
}

function matches(app: LauncherApp, q: string): number {
  if (!q) return 1;
  const label = app.label.toLowerCase();
  if (label.startsWith(q)) return 3;
  if (label.split(/[\s.:&-]+/).some((w) => w.startsWith(q))) return 2;
  if (label.includes(q) || app.packageName.toLowerCase().includes(q)) return 1;
  return 0;
}

function errorText(e: unknown): string {
  return String(e).replace(/^Error:\s*/, "");
}

export function AppsPage() {
  const { phone, online, loaded } = usePhone();
  const { go } = useNav();
  const serial = online && phone ? phone.serial : null;

  const [apps, setApps] = useState<LauncherApp[] | null>(() => (cache && cache.serial === serial ? cache.apps : null));
  const [loadError, setLoadError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [windows, setWindows] = useState<DesktopWindow[]>([]);
  const [opening, setOpening] = useState<Set<string>>(() => new Set());
  const [focusPkg, setFocusPkg] = useState<string | null>(null);
  const [menu, setMenu] = useState<{ app: LauncherApp; at: { x: number; y: number } } | null>(null);
  const [shape, setShape] = useState<WindowShape | null>(null);
  const [confirm, setConfirm] = useState<LauncherApp | null>(null);
  const [removing, setRemoving] = useState(false);
  const { toast, show: showToast, hide: hideToast } = useToast();

  const searchRef = useRef<HTMLInputElement>(null);
  const gridRef = useRef<HTMLUListElement>(null);

  // ---------- app list ----------
  const load = useCallback(
    async (s: string) => {
      setLoadError(null);
      try {
        const list = await appsList(s);
        cache = { serial: s, apps: list };
        setApps(list);
      } catch (e) {
        setLoadError(errorText(e));
      }
    },
    [],
  );

  useEffect(() => {
    if (!serial) return;
    if (!cache || cache.serial !== serial) setApps(null);
    void load(serial);
  }, [serial, load]);

  // Search is focused on open (after the shell moves focus to the page).
  useEffect(() => {
    const id = window.setTimeout(() => searchRef.current?.focus({ preventScroll: true }), 30);
    return () => window.clearTimeout(id);
  }, []);

  // ---------- open windows ----------
  const refreshWindows = useCallback(() => {
    desktopList()
      .then((list) => setWindows((prev) => (JSON.stringify(prev) === JSON.stringify(list) ? prev : list)))
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    refreshWindows();
    const id = window.setInterval(() => {
      if (document.visibilityState !== "hidden") refreshWindows();
    }, WINDOW_POLL_MS);
    return () => window.clearInterval(id);
  }, [refreshWindows]);

  const openPkgs = useMemo(() => new Set(windows.filter((w) => w.serial === serial).map((w) => w.packageName)), [windows, serial]);

  const openApp = useCallback(
    async (app: LauncherApp) => {
      if (!serial) return;
      setOpening((s) => new Set(s).add(app.packageName));
      try {
        await desktopOpen(serial, app.packageName, app.label);
        refreshWindows();
      } catch (e) {
        showToast({ text: errorText(e), tone: "error" });
      } finally {
        setOpening((s) => {
          const n = new Set(s);
          n.delete(app.packageName);
          return n;
        });
      }
    },
    [serial, refreshWindows, showToast],
  );

  const closeWindowsOf = useCallback(
    async (pkg: string) => {
      await Promise.all(windows.filter((w) => w.packageName === pkg).map((w) => desktopClose(w.id).catch(() => undefined)));
      refreshWindows();
    },
    [windows, refreshWindows],
  );

  // ---------- per-app actions ----------
  const forceStop = async (app: LauncherApp) => {
    if (!serial) return;
    try {
      await closeWindowsOf(app.packageName);
      await appsForceStop(serial, app.packageName);
      showToast({ text: `${app.label} was stopped.` });
    } catch (e) {
      showToast({ text: errorText(e), tone: "error" });
    }
  };

  const openInfo = async (app: LauncherApp) => {
    if (!serial) return;
    try {
      await appsOpenInfo(serial, app.packageName);
      showToast({ text: `${app.label}'s settings are open on your phone.` });
    } catch (e) {
      showToast({ text: errorText(e), tone: "error" });
    }
  };

  const exportApk = async (app: LauncherApp) => {
    if (!serial) return;
    showToast({ text: `Saving ${app.label} to your PC…` });
    try {
      const path = await appsExportApk(serial, app.packageName, app.label);
      const name = path.split(/[\\/]/).pop();
      showToast({ text: `Saved ${name} in Downloads.`, action: { label: "Show in folder", run: () => void appsShowInFolder(path) } });
    } catch (e) {
      showToast({ text: errorText(e), tone: "error" });
    }
  };

  const uninstall = async () => {
    const app = confirm;
    if (!serial || !app) return;
    setRemoving(true);
    try {
      await closeWindowsOf(app.packageName);
      await appsUninstall(serial, app.packageName);
      setApps((list) => {
        const next = list?.filter((a) => a.packageName !== app.packageName) ?? null;
        if (next && cache) cache = { serial, apps: next };
        return next;
      });
      showToast({ text: `${app.label} was removed from your phone.` });
      setConfirm(null);
    } catch (e) {
      setConfirm(null);
      showToast({ text: errorText(e), tone: "error" });
    } finally {
      setRemoving(false);
    }
  };

  const menuFor = menu?.app.packageName;
  useEffect(() => {
    setShape(null);
    if (!menuFor) return;
    let alive = true;
    desktopShape(menuFor)
      .then((s) => alive && setShape(s))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [menuFor]);

  const changeShape = async (app: LauncherApp, to: WindowShape) => {
    try {
      await desktopSetShape(app.packageName, to);
      const open = (await desktopList()).find((w) => w.packageName === app.packageName);
      if (open) {
        await desktopClose(open.id);
        await openApp(app);
      } else showToast({ text: `${app.label} now opens ${to === "phone" ? "in the shape of your phone" : "in a window you can resize freely"}.` });
    } catch (e) {
      showToast({ text: errorText(e), tone: "error" });
    }
  };

  const menuItems = (app: LauncherApp): AppMenuEntry[] => [
    { label: openPkgs.has(app.packageName) ? "Show window" : "Open in a window", icon: <AppWindow size={16} />, onSelect: () => void openApp(app) },
    {
      label: shape === "phone" ? "Make window resizable" : "Use phone shape",
      icon: <Scaling size={16} />,
      disabled: shape === null,
      onSelect: () => void changeShape(app, shape === "phone" ? "free" : "phone"),
    },
    "separator",
    { label: "Force stop", icon: <CircleStop size={16} />, onSelect: () => void forceStop(app) },
    { label: "App info on phone", icon: <Info size={16} />, onSelect: () => void openInfo(app) },
    { label: "Save APK to PC", icon: <Download size={16} />, onSelect: () => void exportApk(app) },
    "separator",
    {
      label: "Uninstall…",
      icon: <Trash2 size={16} />,
      destructive: true,
      disabled: app.isSystem,
      hint: "Came with your phone",
      onSelect: () => setConfirm(app),
    },
  ];

  // ---------- drop to install ----------
  const { jobs, add: addInstalls, clear: clearInstalls } = useInstallQueue(serial, () => serial && void load(serial));
  const dragging = useAppDrop(addInstalls, () =>
    showToast({ text: "Only app files can be installed: .apk, .apks or .xapk.", tone: "error" }),
  );

  // ---------- filtering + keyboard ----------
  const q = query.trim().toLowerCase();
  const shown = useMemo(() => {
    if (!apps) return [];
    if (!q) return apps;
    return apps
      .map((a) => [a, matches(a, q)] as const)
      .filter(([, s]) => s > 0)
      .sort((x, y) => y[1] - x[1])
      .map(([a]) => a);
  }, [apps, q]);

  const tabPkg = shown.some((a) => a.packageName === focusPkg) ? focusPkg : shown[0]?.packageName;

  const focusIndex = (i: number) => {
    const app = shown[Math.max(0, Math.min(shown.length - 1, i))];
    if (!app) return;
    gridRef.current?.querySelector<HTMLButtonElement>(`[data-pkg="${CSS.escape(app.packageName)}"]`)?.focus();
  };

  const columns = () => {
    const el = gridRef.current;
    if (!el) return 1;
    return getComputedStyle(el).gridTemplateColumns.split(" ").filter(Boolean).length || 1;
  };

  const onTileKey = (e: KeyboardEvent<HTMLButtonElement>, app: LauncherApp) => {
    const i = shown.indexOf(app);
    const cols = columns();
    const key = e.key;
    if (key === "ArrowRight") focusIndex(i + 1);
    else if (key === "ArrowLeft") focusIndex(i - 1);
    else if (key === "ArrowDown") focusIndex(i + cols);
    else if (key === "ArrowUp") {
      if (i < cols) searchRef.current?.focus();
      else focusIndex(i - cols);
    } else if (key === "Home") focusIndex(e.ctrlKey ? 0 : i - (i % cols));
    else if (key === "End") focusIndex(e.ctrlKey ? shown.length - 1 : i - (i % cols) + cols - 1);
    else if (key === "ContextMenu" || (key === "F10" && e.shiftKey)) {
      const r = e.currentTarget.getBoundingClientRect();
      setMenu({ app, at: { x: r.left + 8, y: r.bottom - 8 } });
    } else if (key.length === 1 && !e.ctrlKey && !e.altKey && !e.metaKey && key !== " ") {
      // Type to search from anywhere in the grid.
      setQuery((v) => v + key);
      searchRef.current?.focus();
    } else return;
    e.preventDefault();
  };

  const onSearchKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "ArrowDown" && shown.length) {
      e.preventDefault();
      focusIndex(0);
    } else if (e.key === "Enter" && shown[0] && q) {
      e.preventDefault();
      void openApp(shown[0]);
    } else if (e.key === "Escape" && query) {
      e.preventDefault();
      setQuery("");
    }
  };

  // ---------- body ----------
  let body;
  if (!loaded) {
    body = null;
  } else if (!serial) {
    body = (
      <GlassPanel padding="lg" className="apps-empty">
        <EmptyState
          icon={<Smartphone />}
          title="Connect your phone to see its apps"
          description="Plug your phone in with a USB cable, or connect over Wi-Fi."
          action={<Button onClick={() => go("home")}>How to connect</Button>}
        />
      </GlassPanel>
    );
  } else if (loadError && !apps) {
    body = (
      <GlassPanel padding="lg" className="apps-empty">
        <EmptyState
          icon={<LayoutGrid />}
          title="Couldn't read your phone's apps"
          description={loadError}
          action={
            <Button icon={<RefreshCw size={16} />} onClick={() => void load(serial)}>
              Try again
            </Button>
          }
        />
      </GlassPanel>
    );
  } else if (!apps) {
    body = (
      <GlassPanel className="apps-panel" aria-busy="true" aria-label="Loading your apps">
        <ul className="apps-grid" aria-hidden="true">
          {Array.from({ length: 24 }, (_, i) => (
            <li key={i} className="apps-skeleton" style={{ animationDelay: `${(i % 8) * 60}ms` }}>
              <span className="apps-skeleton__icon" />
              <span className="apps-skeleton__label" />
            </li>
          ))}
        </ul>
      </GlassPanel>
    );
  } else if (shown.length === 0) {
    body = (
      <GlassPanel padding="lg" className="apps-empty">
        <EmptyState
          icon={<SearchX />}
          title={q ? `No apps match "${query.trim()}"` : "No apps found"}
          description={q ? "Check the spelling, or try part of the name." : undefined}
          action={q ? <Button onClick={() => setQuery("")}>Clear search</Button> : undefined}
        />
      </GlassPanel>
    );
  } else {
    body = (
      <GlassPanel className="apps-panel">
        <p id="apps-help" className="visually-hidden">
          Press Enter to open an app in its own window. Use the arrow keys to move. Press the Menu key or Shift F10 for more
          options.
        </p>
        <ul ref={gridRef} id="apps-grid" className="apps-grid" aria-label="Your phone's apps" aria-describedby="apps-help">
          {shown.map((app) => (
            <AppTile
              key={app.packageName}
              app={app}
              tabbable={app.packageName === tabPkg}
              open={openPkgs.has(app.packageName)}
              opening={opening.has(app.packageName)}
              onOpen={openApp}
              onMenu={(a, at) => setMenu({ app: a, at })}
              onKeyDown={onTileKey}
              onFocusTile={setFocusPkg}
            />
          ))}
        </ul>
      </GlassPanel>
    );
  }

  const count = apps ? (q ? `${shown.length} of ${apps.length} apps` : `${apps.length} apps`) : null;

  return (
    <div className="mg-page apps">
      <PageHeader
        title="Apps"
        description="Click an app to open it in its own window on your PC. Drop an app file here to install it."
        actions={
          serial ? (
            <div className="apps-search">
              <SearchField
                ref={searchRef}
                value={query}
                onValueChange={setQuery}
                onKeyDown={onSearchKey}
                placeholder="Search apps"
                aria-label="Search apps"
                aria-controls="apps-grid"
              />
              {count && (
                <span className="apps-search__count tabular" aria-live="polite">
                  {count}
                </span>
              )}
            </div>
          ) : undefined
        }
      />

      <InstallTray jobs={jobs} onClear={clearInstalls} />
      {body}

      <Taskbar
        windows={windows}
        onFocus={(w) => void desktopFocus(w.id).catch((e) => showToast({ text: errorText(e) }))}
        onClose={(w) => void desktopClose(w.id).then(refreshWindows)}
        onTile={() => void desktopTile()}
        onCascade={() => void desktopCascade()}
        onCloseAll={() => void desktopCloseAll().then(refreshWindows)}
      />

      {menu && (
        <AppMenu at={menu.at} label={`${menu.app.label} options`} items={menuItems(menu.app)} onClose={() => setMenu(null)} />
      )}

      <Modal
        open={confirm !== null}
        onClose={() => !removing && setConfirm(null)}
        title={confirm ? `Uninstall ${confirm.label}?` : "Uninstall"}
        art={confirm ? <AppIcon app={confirm} /> : undefined}
        actions={
          <>
            <Button onClick={() => setConfirm(null)} disabled={removing}>
              Cancel
            </Button>
            <Button destructive onClick={() => void uninstall()} disabled={removing}>
              {removing ? "Removing…" : "Uninstall"}
            </Button>
          </>
        }
      >
        <p>This removes the app and everything saved in it from your phone. You can install it again later.</p>
      </Modal>

      <DropOverlay show={dragging} />

      <div className="apps-toast-region" role="status" aria-live="polite">
        {toast && (
          <div className={["apps-toast", toast.tone === "error" && "apps-toast--error"].filter(Boolean).join(" ")}>
            <span>{toast.text}</span>
            {toast.action && (
              <button
                type="button"
                className="apps-toast__action"
                onClick={() => {
                  toast.action?.run();
                  hideToast();
                }}
              >
                {toast.action.label}
              </button>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
