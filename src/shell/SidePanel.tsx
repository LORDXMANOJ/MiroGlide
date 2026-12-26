import { useEffect, useRef, type ReactNode } from "react";
import { X } from "lucide-react";
import "./inbox.css";

interface SidePanelProps {
  titleId: string;
  /** The info bar button that opens and closes it. */
  opener: string;
  closeLabel: string;
  onClose: () => void;
  children: (closeButton: ReactNode) => ReactNode;
}

/** A panel beside the info bar. Escape or a click elsewhere closes it. */
export function SidePanel({ titleId, opener: button, closeLabel, onClose, children }: SidePanelProps) {
  const panel = useRef<HTMLElement>(null);
  const close = useRef(onClose);
  close.current = onClose;

  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    panel.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !document.querySelector('[aria-modal="true"]')) close.current();
    };
    const onDown = (e: PointerEvent) => {
      const at = e.target as Element;
      // The button toggles the panel itself.
      if (!panel.current?.contains(at) && !at.closest(`${button}, [aria-modal='true']`)) close.current();
    };
    document.addEventListener("keydown", onKey);
    document.addEventListener("pointerdown", onDown);
    const own = panel.current;
    return () => {
      document.removeEventListener("keydown", onKey);
      document.removeEventListener("pointerdown", onDown);
      // Give focus back unless the user has already moved on.
      if (!document.activeElement || document.activeElement === document.body || own?.contains(document.activeElement)) opener?.focus?.();
    };
  }, [button]);

  return (
    <section ref={panel} className="inbox-panel" role="dialog" aria-labelledby={titleId} tabIndex={-1}>
      {children(
        <button type="button" className="inbox__close" aria-label={closeLabel} onClick={onClose}>
          <X aria-hidden="true" />
        </button>,
      )}
    </section>
  );
}
