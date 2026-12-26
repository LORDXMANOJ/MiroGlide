import { useEffect, useId, useRef, type ReactNode } from "react";
import { createPortal } from "react-dom";

export interface ModalProps {
  open: boolean;
  /** Called on Escape, backdrop click (if `dismissible`), or a close button. */
  onClose: () => void;
  title: string;
  /** Small caps line above the title, e.g. "Step 1 of 2". */
  eyebrow?: string;
  /** Illustration or big icon above the title. */
  art?: ReactNode;
  children?: ReactNode;
  /** Buttons row. Put the main action last (right). */
  actions?: ReactNode;
  /** `dialog` = centred pop-up (default); `sheet` = slides up from the bottom edge. */
  variant?: "dialog" | "sheet";
  /** Close on backdrop click. Escape always closes. Default true. */
  dismissible?: boolean;
  width?: number;
}

const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/**
 * Accessible pop-up: role="dialog", aria-modal, focus moves in and is trapped,
 * Escape closes, focus returns to the opener on close. Rendered in a portal.
 */
export function Modal({
  open,
  onClose,
  title,
  eyebrow,
  art,
  children,
  actions,
  variant = "dialog",
  dismissible = true,
  width = 400,
}: ModalProps) {
  const titleId = useId();
  const bodyId = useId();
  const panelRef = useRef<HTMLDivElement>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    if (!open) return;
    const opener = document.activeElement as HTMLElement | null;
    const panel = panelRef.current;
    // Focus the main (last) action, else the panel.
    const focusables = panel?.querySelectorAll<HTMLElement>(FOCUSABLE);
    (focusables && focusables.length ? focusables[focusables.length - 1] : panel)?.focus();

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onCloseRef.current();
      } else if (e.key === "Tab" && panel) {
        const items = Array.from(panel.querySelectorAll<HTMLElement>(FOCUSABLE));
        if (!items.length) return;
        const first = items[0];
        const last = items[items.length - 1];
        if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first.focus();
        }
      }
    };
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
      opener?.focus?.();
    };
  }, [open]);

  if (!open) return null;

  return createPortal(
    <div
      className={`mg-modal-backdrop mg-modal-backdrop--${variant}`}
      onMouseDown={(e) => {
        if (dismissible && e.target === e.currentTarget) onClose();
      }}
    >
      <div
        ref={panelRef}
        className={`mg-modal mg-modal--${variant}`}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        aria-describedby={children ? bodyId : undefined}
        tabIndex={-1}
        style={{ width }}
      >
        {eyebrow && <p className="mg-modal__eyebrow">{eyebrow}</p>}
        {art && <div className="mg-modal__art">{art}</div>}
        <h2 id={titleId} className="mg-modal__title">
          {title}
        </h2>
        {children && (
          <div id={bodyId} className="mg-modal__body">
            {children}
          </div>
        )}
        {actions && <div className="mg-modal__actions">{actions}</div>}
      </div>
    </div>,
    document.body,
  );
}
