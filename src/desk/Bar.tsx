import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AppWindow,
  BatteryCharging,
  BatteryFull,
  BatteryLow,
  BatteryMedium,
  Bell,
  LayoutGrid,
  LogOut,
  Maximize,
  Minus,
  PanelLeft,
  PanelRight,
  Pause,
  Pin,
  PinOff,
  Play,
  Columns2,
  SkipForward,
  Unplug,
  Usb,
  Volume2,
  VolumeX,
  Wifi,
  X,
} from "lucide-react";
import { CountBadge } from "../components";
import {
  deskClose,
  deskShowPanels,
  desktopClose,
  desktopFocus,
  desktopMinimize,
  desktopSnap,
  desktopTile,
  isTauri,
  onDeskPanel,
  soundMedia,
  type DeskPanel,
  type DesktopWindow,
  type LauncherApp,
} from "../lib/ipc";
import { useNotifications } from "../lib/notifications";
import { usePhone } from "../lib/phone";
import { useSound } from "../lib/sound";
import { AppMenu, type AppMenuEntry } from "../sections/apps/AppMenu";
import { AppIcon } from "../sections/apps/AppTile";
import { NotificationsPanel } from "../shell/NotificationsPanel";
import { SoundPanel } from "../shell/SoundPanel";
import { AppDrawer } from "./AppDrawer";
import { addApp, MAX_PINNED, togglePin } from "./layout";
import { Preview, usePreview } from "./Preview";
import { errorText, useApps, useClock, useDeskLayout, useNote, useOpenApp, useWindows } from "./useDesk";

/** Pinned and open apps, now playing, sound, notifications, phone and clock. */
export function Bar() {
  const { phone, online, status } = usePhone();
  const apps = useApps();
  const [layout, change] = useDeskLayout(apps);
  const windows = useWindows();
  const notifications = useNotifications();
  const sound = useSound();
  const now = useClock();
  const [note, tell] = useNote();
  const { open, opening } = useOpenApp(tell);
  const [panel, setPanel] = useState<DeskPanel | null>(null);
  const [typed, setTyped] = useState("");
  const [menu, setMenu] = useState<{ app: LauncherApp; at: { x: number; y: number } } | null>(null);

  // The window is cut down to the bar while nothing else is shown (src-tauri/src/desk).
  const whole = panel !== null || menu !== null || note !== null;
  useEffect(() => void deskShowPanels(whole), [whole]);
  const preview = usePreview(windows, whole);

  const show = useCallback((p: DeskPanel, text = "") => {
    setTyped(text);
    setPanel((now) => (now === p && !text ? null : p));
  }, []);
  useEffect(() => {
    const stop = onDeskPanel(({ panel: p, typed: t }) => show(p, t));
    return () => void stop.then((f) => f());
  }, [show]);

  useEffect(() => {
    if (!panel) return;
    const close = () => setPanel(null);
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && !document.querySelector(".apps-menu") && close();
    if (isTauri) window.addEventListener("blur", close);
    document.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("blur", close);
      document.removeEventListener("keydown", onKey);
    };
  }, [panel]);

  const byPackage = useMemo(() => new Map((apps ?? []).map((a) => [a.packageName, a])), [apps]);
  const pinned = (layout?.pinned ?? []).flatMap((p) => byPackage.get(p) ?? []);
  const others = windows.filter((w) => !layout?.pinned.includes(w.packageName)).map((w): LauncherApp => ({ packageName: w.packageName, label: w.label, isSystem: false }));

  const attempt = (work: Promise<unknown>) => void work.catch((e) => tell(errorText(e)));
  const windowOf = (app: LauncherApp): DesktopWindow | undefined => windows.find((w) => w.packageName === app.packageName);
  const press = (app: LauncherApp) => {
    const w = windowOf(app);
    preview.hide();
    setPanel(null);
    if (!w) void open(app);
    else if (w.active && !w.minimized && panel === null) attempt(desktopMinimize(w.id));
    else attempt(desktopFocus(w.id));
  };

  const appMenu = (app: LauncherApp): AppMenuEntry[] => {
    const w = windowOf(app);
    const isPinned = layout?.pinned.includes(app.packageName);
    const onDesk = layout?.pages.some((p) => p.some((i) => i.kind === "app" && i.app === app.packageName));
    return [
      ...(w
        ? ([
            { label: "Left side", icon: <PanelLeft size={16} />, onSelect: () => attempt(desktopSnap(w.id, "left")) },
            { label: "Right side", icon: <PanelRight size={16} />, onSelect: () => attempt(desktopSnap(w.id, "right")) },
            { label: "As big as possible", icon: <Maximize size={16} />, onSelect: () => attempt(desktopSnap(w.id, "big")) },
            { label: "Minimise", icon: <Minus size={16} />, onSelect: () => attempt(desktopMinimize(w.id)) },
            "separator",
          ] as AppMenuEntry[])
        : ([{ label: "Open", icon: <AppWindow size={16} />, onSelect: () => press(app) }] as AppMenuEntry[])),
      {
        label: isPinned ? "Unpin from bar" : "Pin to bar",
        icon: isPinned ? <PinOff size={16} /> : <Pin size={16} />,
        disabled: !isPinned && (layout?.pinned.length ?? 0) >= MAX_PINNED,
        hint: "The bar has 4 already",
        onSelect: () => change((l) => togglePin(l, app.packageName)),
      },
      ...(onDesk ? [] : [{ label: "Add to desktop", icon: <LayoutGrid size={16} />, onSelect: () => change((l) => addApp(l, app.packageName, 0)) }]),
      ...(w ? (["separator", { label: "Close window", icon: <X size={16} />, destructive: true, onSelect: () => attempt(desktopClose(w.id)) }] as AppMenuEntry[]) : []),
    ];
  };

  const tile = (app: LauncherApp) => {
    const w = windowOf(app);
    const busy = opening.includes(app.packageName) || (w && !w.ready);
    return (
      <li key={app.packageName} onPointerEnter={(e) => (w ? preview.over(w, e.currentTarget) : preview.away())} onPointerLeave={preview.away}>
        <button
          type="button"
          className="desk-task"
          data-open={w ? "" : undefined}
          data-active={w?.active || undefined}
          aria-busy={busy || undefined}
          aria-label={`${app.label}${w ? (w.minimized ? ", minimised" : ", open") : ""}`}
          title={w?.ready ? undefined : app.label}
          onClick={() => press(app)}
          onAuxClick={(e) => e.button === 1 && w && attempt(desktopClose(w.id))}
          onContextMenu={(e) => setMenu({ app, at: { x: e.currentTarget.getBoundingClientRect().left, y: e.currentTarget.getBoundingClientRect().top - 8 } })}
        >
          <AppIcon app={app} />
        </button>
      </li>
    );
  };

  // Pull the bar up anywhere: all apps. The button under the pointer must not be pressed then.
  const pulled = useRef(false);
  const pull = (e: React.PointerEvent) => {
    pulled.current = false;
    if (e.button !== 0) return;
    const from = e.clientY;
    const onMove = (m: PointerEvent) => {
      if (from - m.clientY < 24) return;
      pulled.current = true;
      setPanel("apps");
      end();
    };
    const end = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
  };

  const battery = status?.battery;
  const BatteryIcon = battery?.charging ? BatteryCharging : !battery || battery.level >= 80 ? BatteryFull : battery.level >= 35 ? BatteryMedium : BatteryLow;
  const track = sound.playing[0];
  const media = sound.volumes.find((v) => v.id === "media");

  return (
    <>
      {panel && panel !== "apps" && <div className="desk-shade" onPointerDown={() => setPanel(null)} />}
      {panel === "apps" && (
        <AppDrawer
          apps={apps}
          typed={typed}
          opening={opening}
          onOpen={(app) => press(app)}
          onMenu={(app, at) => setMenu({ app, at })}
          onClose={() => setPanel(null)}
        />
      )}
      {panel === "inbox" && <NotificationsPanel onClose={() => setPanel(null)} />}
      {panel === "sound" && <SoundPanel onClose={() => setPanel(null)} />}

      {preview.shown && !whole && (
        <Preview
          of={preview.shown}
          onStay={preview.stay}
          onAway={preview.away}
          onOpen={() => {
            const { id } = preview.shown!.window;
            preview.hide();
            attempt(desktopFocus(id));
          }}
          onClose={() => {
            const { id } = preview.shown!.window;
            preview.hide();
            attempt(desktopClose(id));
          }}
        />
      )}

      {note && (
        <p className="desk-note desk-note--bar" role="status">
          {note}
        </p>
      )}

      <footer
        className="desk-bar"
        aria-label="Bar"
        onPointerDown={pull}
        onClickCapture={(e) => pulled.current && (e.stopPropagation(), (pulled.current = false))}
        onWheel={(e) => e.deltaY < -20 && panel !== "apps" && setPanel("apps")}
      >
        <button
          type="button"
          className="desk-bar__apps"
          aria-expanded={panel === "apps"}
          onClick={() => show("apps")}
        >
          <LayoutGrid aria-hidden="true" />
          Apps
        </button>
        <ul className="desk-bar__tasks" aria-label="Pinned and open apps">
          {pinned.map(tile)}
          {others.length > 0 && <li className="desk-bar__gap" aria-hidden="true" />}
          {others.map(tile)}
        </ul>
        {windows.length > 1 && (
          <button type="button" className="desk-bar__icon" aria-label="Place all windows side by side" title="Side by side" onClick={() => attempt(desktopTile())}>
            <Columns2 aria-hidden="true" />
          </button>
        )}

        <div className="desk-bar__right">
          {track && (
            <div className="desk-track">
              {track.art ? <img src={track.art} alt="" /> : null}
              <span className="desk-track__title">{track.title || track.app}</span>
              <button type="button" className="desk-bar__icon" aria-label={track.playing ? "Pause" : "Play"} onClick={() => attempt(soundMedia(track.id, track.playing ? "pause" : "play"))}>
                {track.playing ? <Pause aria-hidden="true" /> : <Play aria-hidden="true" />}
              </button>
              <button type="button" className="desk-bar__icon" aria-label="Next track" disabled={!track.canNext} onClick={() => attempt(soundMedia(track.id, "next"))}>
                <SkipForward aria-hidden="true" />
              </button>
            </div>
          )}
          <button type="button" className="desk-bar__icon infobar__sound" aria-label="Sound" title="Sound" aria-expanded={panel === "sound"} onClick={() => show("sound")}>
            {media?.level === 0 ? <VolumeX aria-hidden="true" /> : <Volume2 aria-hidden="true" />}
          </button>
          <button
            type="button"
            className="desk-bar__icon infobar__bell"
            aria-label={notifications.unread ? `Notifications, ${notifications.unread} new` : "Notifications"}
            title="Notifications"
            aria-expanded={panel === "inbox"}
            onClick={() => show("inbox")}
          >
            <span className="desk-bar__badge">
              <Bell aria-hidden="true" />
              <CountBadge count={notifications.unread} label="new notifications" />
            </span>
          </button>
          <span className="desk-bar__phone" title={online ? `${phone?.name}, ${phone?.connection === "wifi" ? "Wi-Fi" : "USB cable"}` : "No phone connected"}>
            {!online ? <Unplug aria-hidden="true" /> : phone?.connection === "wifi" ? <Wifi aria-hidden="true" /> : <Usb aria-hidden="true" />}
            {battery && (
              <>
                <BatteryIcon aria-hidden="true" className={battery.level < 20 && !battery.plugged ? "is-low" : undefined} />
                <span className="tabular">{battery.level}%</span>
              </>
            )}
            <span className="visually-hidden">{online ? `${phone?.name} connected` : "No phone connected"}</span>
          </span>
          <time className="desk-bar__clock tabular" dateTime={now.toISOString()}>
            <span>{now.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}</span>
            <span>{now.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" })}</span>
          </time>
          <button type="button" className="desk-bar__icon" aria-label="Leave the desktop" title="Leave the desktop" onClick={() => void deskClose()}>
            <LogOut aria-hidden="true" />
          </button>
        </div>
      </footer>
      {menu && <AppMenu at={menu.at} label={menu.app.label} items={appMenu(menu.app)} onClose={() => setMenu(null)} />}
    </>
  );
}
