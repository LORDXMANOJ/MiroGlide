import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { deskPreview, deskPreviewHide, deskPreviewShow, isTauri, type DesktopWindow } from "../lib/ipc";
import { AppIcon } from "../sections/apps/AppTile";

const FIRST_AFTER_MS = 350;
/** One is shown already: moving along the bar switches at once. */
const NEXT_AFTER_MS = 60;
/** Time to get from the button to the card. */
const AWAY_AFTER_MS = 220;
const BIGGEST = { width: 300, height: 220 };

interface Shown {
  window: DesktopWindow;
  /** Middle of its button. */
  centre: number;
  width: number;
  height: number;
}

/** Which open app the mouse rests on. `blocked`: something else is open above the bar. */
export function usePreview(windows: DesktopWindow[], blocked: boolean) {
  const [shown, setShown] = useState<Shown | null>(null);
  const timer = useRef(0);
  const turn = useRef(0);
  const visible = useRef(false);
  visible.current = shown !== null;

  const hide = useCallback(() => {
    window.clearTimeout(timer.current);
    turn.current++;
    setShown(null);
    void deskPreviewHide();
  }, []);

  const over = (w: DesktopWindow, button: HTMLElement) => {
    window.clearTimeout(timer.current);
    if (blocked || !w.ready || shown?.window.id === w.id) return;
    const mine = ++turn.current;
    timer.current = window.setTimeout(() => {
      const box = button.getBoundingClientRect();
      deskPreview(w.id)
        .then((size) => {
          if (turn.current !== mine) return;
          const scale = Math.min(BIGGEST.width / size.width, BIGGEST.height / size.height);
          setShown({ window: w, centre: box.left + box.width / 2, width: Math.round(size.width * scale), height: Math.round(size.height * scale) });
        })
        .catch(() => turn.current === mine && hide()); // a window that just closed; the name is on its button
    }, visible.current ? NEXT_AFTER_MS : FIRST_AFTER_MS);
  };
  const stay = () => window.clearTimeout(timer.current);
  const away = () => {
    window.clearTimeout(timer.current);
    if (!visible.current) turn.current++;
    timer.current = window.setTimeout(hide, AWAY_AFTER_MS);
  };

  const gone = shown !== null && !windows.some((w) => w.id === shown.window.id);
  useEffect(() => {
    if (blocked || gone) hide();
  }, [blocked, gone, hide]);
  useEffect(() => () => window.clearTimeout(timer.current), []);

  return { shown, over, stay, away, hide };
}

const place = (e: Element) => {
  const r = e.getBoundingClientRect();
  const px = (n: number) => Math.round(n * window.devicePixelRatio);
  return { left: px(r.left), top: px(r.top), width: px(r.width), height: px(r.height) };
};

/** The card around the live picture. Windows draws the picture itself, into the free place. */
export function Preview({ of, onStay, onAway, onOpen, onClose }: { of: Shown; onStay: () => void; onAway: () => void; onOpen: () => void; onClose: () => void }) {
  const card = useRef<HTMLDivElement>(null);
  const picture = useRef<HTMLButtonElement>(null);
  const [left, setLeft] = useState(0);
  const { window: w, centre, width, height } = of;

  useLayoutEffect(() => {
    const wide = card.current?.offsetWidth ?? 0;
    setLeft(Math.round(Math.max(8, Math.min(centre - wide / 2, window.innerWidth - wide - 8))));
  }, [centre, width, w.id]);
  useLayoutEffect(() => {
    if (left > 0 && card.current && picture.current) void deskPreviewShow(w.id, place(card.current), place(picture.current));
  }, [left, width, height, w.id]);

  return (
    <div ref={card} className="desk-preview" style={{ left }} onPointerEnter={onStay} onPointerLeave={onAway}>
      <div className="desk-preview__head">
        <AppIcon app={{ packageName: w.packageName, label: w.label, isSystem: false }} size="xs" />
        <span>{w.label}</span>
        <button type="button" className="desk-preview__close" aria-label={`Close ${w.label}`} onClick={onClose}>
          <X aria-hidden="true" />
        </button>
      </div>
      <div className="desk-preview__body">
        <button ref={picture} type="button" className="desk-preview__picture" data-example={!isTauri || undefined} aria-label={`Go to ${w.label}`} style={{ width, height }} onClick={onOpen} />
      </div>
    </div>
  );
}
