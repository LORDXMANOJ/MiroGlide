import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent as ReactPointerEvent } from "react";
import { AppWindow, ArrowLeft, ArrowRight, Blocks, Clock, ImagePlus, LayoutGrid, LoaderCircle, LogOut, Maximize2, Minimize2, Pin, PinOff, Plus, Scaling, Smartphone, Trash2, Undo2 } from "lucide-react";
import { AppMenu, type AppMenuEntry } from "../sections/apps/AppMenu";
import { AppIcon } from "../sections/apps/AppTile";
import { deskClose, deskCopyHomeScreen, deskSetWallpaper, desktopShape, deskWidgetTap, showDeskPanel, type LauncherApp, type WindowShape } from "../lib/ipc";
import { usePhone } from "../lib/phone";
import { useSetting } from "../lib/settings";
import { addClock, addPage, addWidget, COLS, fromPhone, isLayout, MAX_PAGES, MAX_PINNED, move, remove, removePage, resize, ROWS, sizeOf, togglePin, type DeskItem, type Place } from "./layout";
import { errorText, switchShape, useApps, useClock, useDeskLayout, useNote, useOpenApp, useWindows } from "./useDesk";
import { shrinkPicture, Wallpaper, WALLPAPERS, useWallpaper, type WallpaperId } from "./Wallpaper";
import { WidgetPicker } from "./WidgetPicker";
import { DP_PER_COLUMN, useWidgets, WidgetCard } from "./Widgets";

/** How far the pointer moves before a press becomes a drag. */
const DRAG_FROM = 6;
/** Pull up this far on the desk to see all apps. */
const PULL = 70;
const EDGE = 36;

interface Drag {
  item: DeskItem;
  /** Pointer position, and where in the item it was picked up. */
  x: number;
  y: number;
  dx: number;
  dy: number;
  over: Place | null;
}

function ClockCard() {
  const now = useClock();
  return (
    <div className="desk-clock">
      <time className="desk-clock__time tabular" dateTime={now.toISOString()}>
        {now.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}
      </time>
      <span className="desk-clock__date">{now.toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" })}</span>
    </div>
  );
}

/** Wallpaper, icon pages and right-click menus. App windows float in front of it. */
export function DeskScreen() {
  const { phone, online, loaded } = usePhone();
  const apps = useApps();
  const [layout, change, arranged] = useDeskLayout(apps);
  const windows = useWindows();
  const [note, tell] = useNote();
  const { open, opening } = useOpenApp(tell);
  const [page, setPage] = useState(0);
  const [menu, setMenu] = useState<{ item: DeskItem | null; at: { x: number; y: number } } | null>(null);
  const [shape, setShape] = useState<WindowShape | null>(null);
  const [drag, setDrag] = useState<Drag | null>(null);
  const dragged = useRef(false);
  const grid = useRef<HTMLDivElement>(null);
  const file = useRef<HTMLInputElement>(null);
  const wallpaper = useWallpaper();
  /** What the desktop looked like before the phone's home screen was copied. */
  const [before, setBefore] = useSetting<{ layout: unknown; wallpaper: WallpaperId } | null>("desk.before", null);
  const [picking, setPicking] = useState(false);

  const byPackage = useMemo(() => new Map((apps ?? []).map((a) => [a.packageName, a])), [apps]);
  const pages = layout?.pages ?? [];
  const shown = Math.min(page, Math.max(0, pages.length - 1));
  const go = (to: number) => setPage(Math.max(0, Math.min(pages.length - 1, to)));
  const appOf = (item: DeskItem): LauncherApp | null => (item.kind === "clock" ? null : (byPackage.get(item.app) ?? null));

  // ---------- widgets ----------
  const [cellSize, setCellSize] = useState<{ w: number; h: number } | null>(null);
  useEffect(() => {
    const el = grid.current;
    if (!el) return;
    const watch = new ResizeObserver(() => setCellSize({ w: el.clientWidth / COLS, h: el.clientHeight / ROWS }));
    watch.observe(el);
    return () => watch.disconnect();
  }, []);
  const openPackage = useCallback(
    (name: string) => {
      const app = byPackage.get(name);
      if (app) void open(app);
    },
    [byPackage, open],
  );
  const pictures = useWidgets(layout, cellSize, openPackage);

  // ---------- the phone's home screen ----------
  const serial = online && phone ? phone.serial : null;
  const copying = useRef(false);
  /** The last copy as it came, to see whether the user changed it since. */
  const [copied, setCopied] = useSetting<string | null>("desk.copied", null);
  const latest = useRef({ layout, arranged });
  latest.current = { layout, arranged };
  const copyHome = async (asked: boolean) => {
    if (!serial || copying.current) return;
    copying.current = true;
    if (asked) tell("Copying your home screen…");
    try {
      const { home, problem, wallpaper: picture } = await deskCopyHomeScreen(serial);
      const now = latest.current;
      if (!asked && now.arranged) return; // the user was faster
      if (home) {
        const copy = fromPhone(home);
        // Copied twice in a row: "before" is still what the user made.
        if (asked && now.arranged && JSON.stringify(now.layout) !== copied) setBefore({ layout: now.layout, wallpaper: wallpaper.id });
        change(() => copy.layout);
        setCopied(JSON.stringify(copy.layout));
        setPage(0);
        home.skipped += copy.left;
      }
      if (picture) {
        wallpaper.setPhoneStamp(Date.now());
        wallpaper.setId("phone");
      }
      if (!home) {
        if (asked) tell(problem ?? "Your home screen couldn't be copied.");
      } else if (home.skipped) tell(`Your home screen is here. ${home.skipped === 1 ? "One thing on it" : `${home.skipped} things on it`} couldn't be copied.`);
      else if (asked) tell(picture ? "Your home screen is here." : "Your home screen is here. Its picture couldn't be copied: a moving wallpaper stays on the phone.");
    } catch (e) {
      if (asked) tell(errorText(e));
    } finally {
      copying.current = false;
    }
  };
  // The first time, the desktop starts as the phone's home screen. Tried once.
  const [tried, setTried] = useSetting<boolean>("desk.homeTried", false);
  const firstTime = !arranged && !tried && !!layout && !!serial;
  const copyRef = useRef(copyHome);
  copyRef.current = copyHome;
  useEffect(() => {
    if (firstTime) void copyRef.current(false).then(() => setTried(true));
  }, [firstTime, setTried]);
  const bringBack = () => {
    if (!before || !isLayout(before.layout)) return;
    const old = before.layout;
    change(() => old);
    wallpaper.setId(before.wallpaper);
    setBefore(null);
  };

  // ---------- drag ----------
  const placeAt = (left: number, top: number): Place | null => {
    const r = grid.current?.getBoundingClientRect();
    if (!r) return null;
    return { page: shown, x: Math.round((left - r.left) / (r.width / COLS)), y: Math.round((top - r.top) / (r.height / ROWS)) };
  };

  const pick = (e: ReactPointerEvent<HTMLElement>, item: DeskItem) => {
    if (e.button !== 0) return;
    e.stopPropagation(); // not a pull on the desk
    const start = { x: e.clientX, y: e.clientY };
    const box = e.currentTarget.getBoundingClientRect();
    const [dx, dy] = [start.x - box.left, start.y - box.top];
    let current: Drag | null = null;
    dragged.current = false;
    const onMove = (m: PointerEvent) => {
      if (!current && Math.hypot(m.clientX - start.x, m.clientY - start.y) < DRAG_FROM) return;
      dragged.current = true;
      current = { item, x: m.clientX, y: m.clientY, dx, dy, over: placeAtRef.current(m.clientX - dx, m.clientY - dy) };
      setDrag(current);
    };
    const end = (drop: boolean) => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      window.removeEventListener("blur", onCancel);
      setDrag(null);
      const over = drop && current ? placeAtRef.current(current.x - dx, current.y - dy) : null;
      if (over) changeRef.current((l) => move(l, item.id, over));
    };
    const onUp = () => end(true);
    const onCancel = () => end(false);
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
    window.addEventListener("blur", onCancel);
  };
  // The page can change in the middle of a drag.
  const placeAtRef = useRef(placeAt);
  placeAtRef.current = placeAt;
  const changeRef = useRef(change);
  changeRef.current = change;

  // Holding an icon at the screen's edge turns the page.
  const atEdge = !drag ? 0 : drag.x < EDGE ? -1 : drag.x > window.innerWidth - EDGE ? 1 : 0;
  useEffect(() => {
    if (!atEdge) return;
    const id = window.setTimeout(() => setPage((p) => Math.max(0, Math.min(pages.length - 1, p + atEdge))), 550);
    return () => window.clearTimeout(id);
  }, [atEdge, shown, pages.length]);

  // ---------- pull up, wheel, keys ----------
  const pull = (e: ReactPointerEvent) => {
    if (e.button !== 0) return;
    const start = { x: e.clientX, y: e.clientY };
    const onUp = (u: PointerEvent) => {
      window.removeEventListener("pointerup", onUp);
      const [x, y] = [u.clientX - start.x, u.clientY - start.y];
      if (y < -PULL && Math.abs(y) > Math.abs(x)) void showDeskPanel("apps");
      else if (Math.abs(x) > PULL) go(shown + (x < 0 ? 1 : -1));
    };
    window.addEventListener("pointerup", onUp);
  };
  const wheelAt = useRef(0);
  const onWheel = (e: React.WheelEvent) => {
    if (Date.now() - wheelAt.current < 350) return;
    const d = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
    if (Math.abs(d) < 20) return;
    wheelAt.current = Date.now();
    go(shown + Math.sign(d));
  };

  const onKey = (e: KeyboardEvent) => {
    if (menu) return;
    if (e.key === "PageDown" || (e.ctrlKey && e.key === "ArrowRight")) go(shown + 1);
    else if (e.key === "PageUp" || (e.ctrlKey && e.key === "ArrowLeft")) go(shown - 1);
    else if (e.key.startsWith("Arrow")) {
      const all = Array.from(grid.current?.querySelectorAll<HTMLElement>(".desk-page--shown button") ?? []);
      const at = document.activeElement as HTMLElement;
      if (!all.includes(at)) all[0]?.focus();
      else {
        const [ox, oy] = [Number(at.dataset.x), Number(at.dataset.y)];
        const [vx, vy] = { ArrowRight: [1, 0], ArrowLeft: [-1, 0], ArrowDown: [0, 1], ArrowUp: [0, -1] }[e.key] ?? [0, 0];
        const next = all
          .map((el) => ({ el, x: Number(el.dataset.x) - ox, y: Number(el.dataset.y) - oy }))
          .filter((o) => o.x * vx + o.y * vy > 0)
          .sort((a, b) => Math.abs(a.x) + Math.abs(a.y) + 3 * Math.abs(a.x * vy + a.y * vx) - (Math.abs(b.x) + Math.abs(b.y) + 3 * Math.abs(b.x * vy + b.y * vx)))[0];
        next?.el.focus();
      }
    } else if (e.key.length === 1 && e.key !== " " && !e.ctrlKey && !e.altKey && !e.metaKey) void showDeskPanel("apps", e.key);
    else return;
    e.preventDefault();
  };
  const root = useRef<HTMLElement>(null);
  useEffect(() => root.current?.focus(), []);

  // ---------- menus ----------
  const menuApp = menu?.item ? appOf(menu.item) : null;
  const menuPackage = menuApp?.packageName;
  useEffect(() => {
    setShape(null);
    if (!menuPackage) return;
    let alive = true;
    desktopShape(menuPackage)
      .then((s) => alive && setShape(s))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [menuPackage]);

  const showMenu = (item: DeskItem | null, x: number, y: number) => setMenu({ item, at: { x, y } });

  /** One step bigger or smaller; `null` when there is no room for it. */
  const sizes = (item: DeskItem) => {
    const { w, h } = sizeOf(item);
    const fits = (nw: number, nh: number) => (layout && resize(layout, item.id, nw, nh) !== layout ? { w: nw, h: nh } : null);
    if (item.kind === "app") {
      // Icons are square from here on, also those the phone draws tall or wide.
      const [short, long] = [Math.min(w, h), Math.max(w, h)];
      const [up, down] = short === long ? [long + 1, short - 1] : [long, short];
      return { bigger: up <= 3 ? fits(up, up) : null, smaller: down >= 1 ? fits(down, down) : null };
    }
    return {
      bigger: fits(w + 1, h + 1) ?? fits(w + 1, h) ?? fits(w, h + 1),
      smaller: w > 2 ? fits(w - 1, Math.max(1, h - 1)) : null,
    };
  };

  const itemMenu = (item: DeskItem): AppMenuEntry[] => {
    const app = appOf(item);
    const { bigger, smaller } = sizes(item);
    const pinned = app && layout?.pinned.includes(app.packageName);
    const target = { page: shown + 1, x: item.x, y: item.y };
    return [
      ...(app
        ? ([
            { label: windows.some((w) => w.packageName === app.packageName) ? "Show window" : "Open", icon: <AppWindow size={16} />, onSelect: () => void open(app) },
            {
              label: shape === "phone" ? "Make window resizable" : "Use phone shape",
              icon: <Scaling size={16} />,
              disabled: shape === null,
              onSelect: () => void switchShape(app, shape === "phone" ? "free" : "phone", tell, open),
            },
            {
              label: pinned ? "Unpin from bar" : "Pin to bar",
              icon: pinned ? <PinOff size={16} /> : <Pin size={16} />,
              disabled: !pinned && (layout?.pinned.length ?? 0) >= MAX_PINNED,
              hint: "The bar has 4 already",
              onSelect: () => change((l) => togglePin(l, app.packageName)),
            },
            "separator",
          ] as AppMenuEntry[])
        : []),
      { label: "Bigger", icon: <Maximize2 size={16} />, disabled: !bigger, hint: "No room here", onSelect: () => bigger && change((l) => resize(l, item.id, bigger.w, bigger.h)) },
      { label: "Smaller", icon: <Minimize2 size={16} />, disabled: !smaller, onSelect: () => smaller && change((l) => resize(l, item.id, smaller.w, smaller.h)) },
      { label: "Move to previous page", icon: <ArrowLeft size={16} />, disabled: shown === 0, onSelect: () => change((l) => move(l, item.id, { ...target, page: shown - 1 })) },
      { label: "Move to next page", icon: <ArrowRight size={16} />, disabled: shown >= pages.length - 1, onSelect: () => change((l) => move(l, item.id, target)) },
      { label: "Remove from desktop", icon: <Trash2 size={16} />, onSelect: () => change((l) => remove(l, item.id)) },
    ];
  };

  const hasClock = pages.some((p) => p.some((i) => i.kind === "clock"));
  const deskMenu = (): AppMenuEntry[] => [
    { label: "All apps", icon: <LayoutGrid size={16} />, onSelect: () => void showDeskPanel("apps") },
    { label: "Copy my phone's home screen", icon: <Smartphone size={16} />, disabled: !serial, hint: "Your phone isn't connected", onSelect: () => void copyHome(true) },
    ...(before ? [{ label: "Bring back how it was before", icon: <Undo2 size={16} />, onSelect: bringBack }] : []),
    "separator",
    ...WALLPAPERS.filter((w) => wallpaper.has(w.id)).map((w) => ({
      label: `Wallpaper: ${w.label}`,
      icon: <span className={`desk-swatch desk-wallpaper--${w.id}`} />,
      disabled: wallpaper.id === w.id,
      onSelect: () => wallpaper.setId(w.id),
    })),
    { label: "Choose a picture…", icon: <ImagePlus size={16} />, onSelect: () => file.current?.click() },
    "separator",
    ...(hasClock
      ? []
      : [{ label: "Add the clock", icon: <Clock size={16} />, onSelect: () => change((l) => addClock(l, shown)) }]),
    { label: "Add a widget…", icon: <Blocks size={16} />, disabled: !serial, hint: "Your phone isn't connected", onSelect: () => setPicking(true) },
    { label: "Add a page", icon: <Plus size={16} />, disabled: pages.length >= MAX_PAGES, onSelect: () => change(addPage) },
    { label: "Remove this page", icon: <Trash2 size={16} />, disabled: pages.length < 2 || !!pages[shown]?.length, hint: "Only an empty page", onSelect: () => change((l) => removePage(l, shown)) },
    "separator",
    { label: "Leave the desktop", icon: <LogOut size={16} />, onSelect: () => void deskClose() },
  ];

  const usePicture = async (picked: File | undefined) => {
    if (!picked) return;
    try {
      await deskSetWallpaper(await shrinkPicture(picked));
      wallpaper.setStamp(Date.now());
      wallpaper.setId("own");
    } catch (e) {
      tell(e instanceof DOMException ? "That file isn't a picture MiroGlide can show." : errorText(e));
    }
  };

  // ---------- picture ----------
  const cell = (item: { x: number; y: number }, size: { w: number; h: number }) => ({ gridColumn: `${item.x + 1} / span ${size.w}`, gridRow: `${item.y + 1} / span ${size.h}` });

  return (
    <main
      ref={root}
      className="desk"
      tabIndex={-1}
      aria-label="Desktop"
      onKeyDown={onKey}
      onWheel={onWheel}
      onPointerDown={pull}
      onContextMenu={(e) => {
        if (!(e.target as Element).closest("[data-item]")) showMenu(null, e.clientX, e.clientY);
      }}
    >
      <Wallpaper />
      <div className="desk-pages" ref={grid}>
        {pages.map((items, i) => (
          <div
            key={i}
            className={i === shown ? "desk-page desk-page--shown" : "desk-page"}
            style={{ transform: `translateX(${(i - shown) * 100}vw)`, gridTemplateColumns: `repeat(${COLS}, 1fr)`, gridTemplateRows: `repeat(${ROWS}, 1fr)` }}
            inert={i !== shown}
          >
            {items.map((item) => {
              const app = appOf(item);
              if (item.kind === "app" && !app) return null; // removed from the phone, or not known yet
              const { w, h } = sizeOf(item);
              const busy = app && opening.includes(app.packageName);
              const props = {
                "data-item": item.id,
                "data-x": item.x,
                "data-y": item.y,
                style: cell(item, { w, h }),
                onPointerDown: (e: ReactPointerEvent<HTMLElement>) => pick(e, item),
                onContextMenu: (e: React.MouseEvent) => showMenu(item, e.clientX, e.clientY),
              };
              const lifted = drag?.item.id === item.id ? " is-lifted" : "";
              if (item.kind === "widget") {
                const name = app?.label ?? "This app";
                return (
                  <button
                    key={item.id}
                    type="button"
                    className={`desk-item desk-widget${lifted}`}
                    aria-label={`${name} widget`}
                    {...props}
                    onClick={(e) => {
                      if (dragged.current && e.detail > 0) return;
                      const r = e.currentTarget.querySelector("img")?.getBoundingClientRect();
                      // Pressed with the keyboard: the middle.
                      const at = r && e.detail > 0 ? { x: (e.clientX - r.left) / r.width, y: (e.clientY - r.top) / r.height } : { x: 0.5, y: 0.5 };
                      deskWidgetTap(item.id, at.x, at.y).catch((err) => tell(errorText(err)));
                    }}
                  >
                    <WidgetCard picture={pictures[item.id]} name={name} />
                  </button>
                );
              }
              if (!app)
                return (
                  <div key={item.id} className={`desk-item${lifted}`} {...props}>
                    <ClockCard />
                  </div>
                );
              return (
                <button
                  key={item.id}
                  type="button"
                  className={`desk-item desk-icon${w * h > 1 ? " desk-icon--big" : ""}${lifted}`}
                  aria-busy={busy || undefined}
                  {...props}
                  onClick={(e) => !(dragged.current && e.detail > 0) && void open(app)}
                >
                  <span className="desk-icon__art">
                    <AppIcon app={app} />
                    {busy && <LoaderCircle className="desk-icon__busy apps-spin" aria-hidden="true" />}
                  </span>
                  <span className="desk-icon__label">{app.label}</span>
                </button>
              );
            })}
            {drag?.over && i === shown && drag.over.x >= 0 && drag.over.y >= 0 && drag.over.x + sizeOf(drag.item).w <= COLS && drag.over.y + sizeOf(drag.item).h <= ROWS && (
              <span className="desk-drop" style={cell(drag.over, sizeOf(drag.item))} />
            )}
          </div>
        ))}
      </div>

      {drag && (
        <div className={`desk-ghost desk-ghost--${drag.item.kind}`} style={{ ...(drag.item.kind === "widget" && cellSize && { width: sizeOf(drag.item).w * cellSize.w, height: sizeOf(drag.item).h * cellSize.h }), transform: `translate(${drag.x - drag.dx}px, ${drag.y - drag.dy}px)` }} aria-hidden="true">
          {drag.item.kind === "widget" ? <WidgetCard picture={pictures[drag.item.id]} name="" /> : appOf(drag.item) ? <AppIcon app={appOf(drag.item) as LauncherApp} /> : <ClockCard />}
        </div>
      )}

      {pages.length > 1 && (
        <nav className="desk-dots" aria-label="Pages">
          {pages.map((_, i) => (
            <button key={i} type="button" aria-label={`Page ${i + 1}`} aria-current={i === shown || undefined} onClick={() => go(i)} onPointerDown={(e) => e.stopPropagation()} />
          ))}
        </nav>
      )}

      {loaded && !online && (
        <p className="desk-note desk-note--phone" role="status">
          {phone?.state === "unauthorized" ? "Tap Allow on your phone." : "Your phone isn't connected. Plug it in, or wait for Wi-Fi."}
        </p>
      )}
      {note && (
        <p className="desk-note" role="status">
          {note}
        </p>
      )}
      <input ref={file} type="file" accept="image/png,image/jpeg,image/webp" hidden onChange={(e) => void usePicture(e.target.files?.[0]).finally(() => (e.target.value = ""))} />
      {picking && (
        <WidgetPicker
          apps={byPackage}
          onClose={() => setPicking(false)}
          onPick={(kind) => {
            const places = (dp: number, max: number) => Math.min(max, Math.max(1, Math.ceil(dp / DP_PER_COLUMN)));
            const widget = { app: kind.package, provider: kind.provider, w: Math.max(2, places(kind.width, COLS)), h: places(kind.height, ROWS) };
            if (layout && addWidget(layout, widget, shown) === layout) tell("There is no free place for it. Remove something first.");
            change((l) => addWidget(l, widget, shown));
            setPicking(false);
          }}
        />
      )}
      {menu && <AppMenu at={menu.at} label={menuApp?.label ?? "Desktop"} items={menu.item ? itemMenu(menu.item) : deskMenu()} onClose={() => setMenu(null)} />}
    </main>
  );
}
