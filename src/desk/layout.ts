/**
 * What is where on the desktop. Every page is a grid of COLS x ROWS places; an item fills one
 * place or more. All functions return a new layout and never put two items on one place.
 */
import type { HomeScreen, LauncherApp } from "../lib/ipc";

export const COLS = 12;
export const ROWS = 6;
export const MAX_PAGES = 5;
export const MAX_PINNED = 4;

/** `w` and `h` only when it isn't the usual size. */
interface Spot {
  id: string;
  x: number;
  y: number;
  w?: number;
  h?: number;
}
export type DeskItem = Spot &
  (
    | { kind: "app"; app: string }
    | { kind: "clock" }
    /** `provider` is Android's name for one kind of widget. */
    | { kind: "widget"; app: string; provider: string }
  );

export interface DeskLayout {
  pages: DeskItem[][];
  /** Package names in the bar. */
  pinned: string[];
}

export interface Place {
  page: number;
  x: number;
  y: number;
}

export function sizeOf(item: DeskItem): { w: number; h: number } {
  const usual = { app: { w: 1, h: 1 }, clock: { w: 3, h: 2 }, widget: { w: 4, h: 2 } }[item.kind];
  return { w: item.w ?? usual.w, h: item.h ?? usual.h };
}

function covers(item: DeskItem, x: number, y: number): boolean {
  const { w, h } = sizeOf(item);
  return x >= item.x && x < item.x + w && y >= item.y && y < item.y + h;
}

/** The items in the way if `item` stood at x, y. `null`: it doesn't fit on the page there. */
function inTheWay(page: DeskItem[], item: DeskItem, x: number, y: number): DeskItem[] | null {
  const { w, h } = sizeOf(item);
  if (x < 0 || y < 0 || x + w > COLS || y + h > ROWS) return null;
  return page.filter((other) => {
    if (other.id === item.id) return false;
    for (let i = 0; i < w; i++) for (let j = 0; j < h; j++) if (covers(other, x + i, y + j)) return true;
    return false;
  });
}

/** Moves an item to a place. Two items of the same size swap; otherwise a taken place stays taken. */
export function move(layout: DeskLayout, id: string, to: Place): DeskLayout {
  const from = layout.pages.findIndex((p) => p.some((i) => i.id === id));
  const item = layout.pages[from]?.find((i) => i.id === id);
  const target = layout.pages[to.page];
  if (!item || !target) return layout;
  const blocked = inTheWay(target, item, to.x, to.y);
  if (!blocked || blocked.length > 1) return layout;
  const [other] = blocked;
  if (other && (sizeOf(other).w !== sizeOf(item).w || sizeOf(other).h !== sizeOf(item).h || other.x !== to.x || other.y !== to.y)) return layout;
  const pages = layout.pages.map((p) => p.filter((i) => i.id !== id && i.id !== other?.id));
  pages[to.page].push({ ...item, x: to.x, y: to.y });
  if (other) pages[from].push({ ...other, x: item.x, y: item.y });
  return { ...layout, pages };
}

/** Another size at the same place, if there is room. */
export function resize(layout: DeskLayout, id: string, w: number, h: number): DeskLayout {
  const page = layout.pages.findIndex((p) => p.some((i) => i.id === id));
  const item = layout.pages[page]?.find((i) => i.id === id);
  if (!item || w < 1 || h < 1) return layout;
  const next = { ...item, w, h };
  if (inTheWay(layout.pages[page], next, item.x, item.y)?.length !== 0) return layout;
  return { ...layout, pages: layout.pages.map((p, i) => (i === page ? p.map((o) => (o.id === id ? next : o)) : p)) };
}

/** Puts it on the first free place, looking from `page` on; on a new page if all are full. */
function add(layout: DeskLayout, item: DeskItem, page: number): DeskLayout {
  const pages = layout.pages.map((p) => [...p]);
  for (let p = page; p < MAX_PAGES; p++) {
    if (p >= pages.length) pages.push([]);
    for (let x = 0; x < COLS; x++)
      for (let y = 0; y < ROWS; y++)
        if (inTheWay(pages[p], item, x, y)?.length === 0) {
          pages[p].push({ ...item, x, y });
          return { ...layout, pages };
        }
  }
  return layout;
}

export function addApp(layout: DeskLayout, app: string, page: number): DeskLayout {
  if (layout.pages.some((p) => p.some((i) => i.kind === "app" && i.app === app))) return layout;
  return add(layout, { id: `app:${app}`, kind: "app", app, x: 0, y: 0 }, page);
}

export function addWidget(layout: DeskLayout, widget: { app: string; provider: string; w: number; h: number }, page: number): DeskLayout {
  return add(layout, { id: newId(layout.pages, `widget:${widget.provider}`), kind: "widget", x: 0, y: 0, ...widget }, page);
}

export function addClock(layout: DeskLayout, page: number): DeskLayout {
  return add(layout, { id: newId(layout.pages, "clock"), kind: "clock", x: 0, y: 0 }, page);
}

function newId(pages: DeskItem[][], id: string): string {
  const taken = new Set(pages.flat().map((i) => i.id));
  let n = 1;
  while (taken.has(n === 1 ? id : `${id}:${n}`)) n++;
  return n === 1 ? id : `${id}:${n}`;
}

/**
 * The phone's home screen: each of its pages keeps its shape and becomes a page here. The wide
 * screen has room to spare on the right; the clock goes there. `left`: how many had no place.
 */
export function fromPhone(home: HomeScreen): { layout: DeskLayout; left: number } {
  const pages: DeskItem[][] = [];
  const homeless: DeskItem[] = [];
  for (const from of home.pages) {
    const page: DeskItem[] = [];
    if (pages.length < MAX_PAGES) pages.push(page);
    const fits = pages.includes(page);
    for (const { x, y, w, h, ...what } of from) {
      const name = what.kind === "app" ? `app:${what.app}` : what.kind === "widget" ? `widget:${what.provider}` : "clock";
      const item: DeskItem = { ...what, id: newId([...pages, homeless], name), x, y, w: Math.min(w, COLS), h: Math.min(h, ROWS) };
      if (fits && inTheWay(page, item, x, y)?.length === 0) page.push(item);
      else homeless.push(item);
    }
  }
  if (!pages.length) pages.push([]);
  const clock: DeskItem = { id: newId(pages, "clock"), kind: "clock", x: COLS - 3, y: 0 };
  if (inTheWay(pages[0], clock, clock.x, clock.y)?.length === 0) pages[0].push(clock);
  let layout: DeskLayout = { pages, pinned: [...new Set(home.pinned)].slice(0, MAX_PINNED) };
  let left = 0;
  for (const item of homeless) {
    const next = add(layout, item, 0);
    if (next === layout) left++;
    layout = next;
  }
  return { layout, left };
}

export function remove(layout: DeskLayout, id: string): DeskLayout {
  return { ...layout, pages: layout.pages.map((p) => p.filter((i) => i.id !== id)) };
}

export function addPage(layout: DeskLayout): DeskLayout {
  return layout.pages.length < MAX_PAGES ? { ...layout, pages: [...layout.pages, []] } : layout;
}

export function removePage(layout: DeskLayout, page: number): DeskLayout {
  return layout.pages.length > 1 && !layout.pages[page]?.length ? { ...layout, pages: layout.pages.filter((_, i) => i !== page) } : layout;
}

export function togglePin(layout: DeskLayout, app: string): DeskLayout {
  if (layout.pinned.includes(app)) return { ...layout, pinned: layout.pinned.filter((p) => p !== app) };
  return layout.pinned.length < MAX_PINNED ? { ...layout, pinned: [...layout.pinned, app] } : layout;
}

export const isLayout = (v: unknown): v is DeskLayout =>
  !!v && typeof v === "object" && Array.isArray((v as DeskLayout).pages) && (v as DeskLayout).pages.length > 0 && Array.isArray((v as DeskLayout).pinned);

/** For each place in the bar: the first of these that is on the phone. */
const PINS: RegExp[] = [/dialer|\.contacts$/, /^com\.whatsapp$|messaging|\.mms$/, /chrome|browser|firefox/, /camera/];
const FIRST = [/whatsapp/, /instagram/, /youtube$/, /snapchat/, /\.gm$|mail/, /maps/, /photos|gallery/, /music|spotify|opentune/, /settings$/, /calculator/, /vending/, /calendar/, /clock|deskclock/, /files|filemanager/];

/** The desktop before the user changed anything: a few apps most people use, and the clock. */
export function firstLayout(apps: LauncherApp[]): DeskLayout {
  const find = (r: RegExp, taken: string[]) => apps.find((a) => r.test(a.packageName) && !taken.includes(a.packageName))?.packageName;
  const pick = (list: RegExp[]) =>
    list.reduce<string[]>((found, r) => {
      const app = find(r, found);
      return app ? [...found, app] : found;
    }, []);
  const layout: DeskLayout = { pages: [[{ id: "clock", kind: "clock", x: COLS - 3, y: 0 }], [], []], pinned: pick(PINS) };
  return pick(FIRST)
    .filter((a) => !layout.pinned.includes(a))
    .reduce((l, a) => addApp(l, a, 0), layout);
}
