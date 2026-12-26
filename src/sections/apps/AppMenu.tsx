import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

export interface AppMenuItem {
  label: string;
  icon?: ReactNode;
  onSelect: () => void;
  destructive?: boolean;
  disabled?: boolean;
  /** Short reason shown under a disabled item. */
  hint?: string;
}

export type AppMenuEntry = AppMenuItem | "separator";

interface AppMenuProps {
  /** Screen point the menu opens from (pointer for right-click, button corner for ⋯). */
  at: { x: number; y: number };
  label: string;
  items: AppMenuEntry[];
  onClose: () => void;
}

/**
 * Small per-app menu, opened by right-click, the ⋯ button, or the Menu key / Shift+F10.
 * role="menu" with arrow-key navigation; Escape, Tab or a click outside closes it and
 * focus returns to whatever opened it.
 */
export function AppMenu({ at, label, items, onClose }: AppMenuProps) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState(at);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  // Keep the menu on screen.
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    const pad = 8;
    setPos({
      x: Math.max(pad, Math.min(at.x, window.innerWidth - r.width - pad)),
      y: at.y + r.height > window.innerHeight - pad ? Math.max(pad, at.y - r.height) : at.y,
    });
  }, [at]);

  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    const first = ref.current?.querySelector<HTMLElement>('[role="menuitem"]:not([aria-disabled="true"])');
    first?.focus();
    const onDown = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) onCloseRef.current();
    };
    const onBlur = () => onCloseRef.current();
    document.addEventListener("mousedown", onDown, true);
    window.addEventListener("blur", onBlur);
    window.addEventListener("resize", onBlur);
    return () => {
      document.removeEventListener("mousedown", onDown, true);
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("resize", onBlur);
      if (opener && document.contains(opener)) opener.focus({ preventScroll: true });
    };
  }, []);

  const onKeyDown = (e: React.KeyboardEvent) => {
    const all = Array.from(ref.current?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? []);
    const enabled = all.filter((el) => el.getAttribute("aria-disabled") !== "true");
    const i = enabled.indexOf(document.activeElement as HTMLElement);
    const move = (n: number) => enabled[(n + enabled.length) % enabled.length]?.focus();
    if (e.key === "ArrowDown") move(i + 1);
    else if (e.key === "ArrowUp") move(i - 1);
    else if (e.key === "Home") move(0);
    else if (e.key === "End") move(enabled.length - 1);
    else if (e.key === "Escape" || e.key === "Tab") onClose();
    else return;
    e.preventDefault();
    e.stopPropagation();
  };

  return createPortal(
    <div
      ref={ref}
      className="apps-menu"
      role="menu"
      aria-label={label}
      style={{ left: pos.x, top: pos.y }}
      onKeyDown={onKeyDown}
      onContextMenu={(e) => e.preventDefault()}
    >
      {items.map((item, i) =>
        item === "separator" ? (
          <div key={`sep-${i}`} className="apps-menu__sep" role="separator" />
        ) : (
          <button
            key={item.label}
            type="button"
            role="menuitem"
            tabIndex={-1}
            aria-disabled={item.disabled || undefined}
            className={["apps-menu__item", item.destructive && "apps-menu__item--danger"].filter(Boolean).join(" ")}
            onClick={() => {
              if (item.disabled) return;
              onClose();
              item.onSelect();
            }}
          >
            {item.icon && (
              <span className="apps-menu__icon" aria-hidden="true">
                {item.icon}
              </span>
            )}
            <span className="apps-menu__text">
              {item.label}
              {item.disabled && item.hint && <span className="apps-menu__hint">{item.hint}</span>}
            </span>
          </button>
        ),
      )}
    </div>,
    document.body,
  );
}
