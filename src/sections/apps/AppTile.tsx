import { forwardRef, memo, type KeyboardEvent, type MouseEvent } from "react";
import { Ellipsis, LoaderCircle } from "lucide-react";
import { useAppIcon } from "../../lib/appIcons";
import type { LauncherApp } from "../../lib/ipc";

/** Stable 0-359 hue per package so each app keeps its colour. */
function hueOf(pkg: string): number {
  let h = 2166136261;
  for (let i = 0; i < pkg.length; i++) {
    h ^= pkg.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return Math.abs(h) % 360;
}

/** First letter or digit of the name ("2048" -> "2", "@Home" -> "H"). */
function initialOf(label: string): string {
  const m = label.match(/[\p{L}\p{N}]/u);
  return (m ? m[0] : "?").toLocaleUpperCase();
}

/** The app's own icon, or its first letter while the phone hasn't sent it. */
export function AppIcon({ app, size = "md" }: { app: LauncherApp; size?: "xs" | "sm" | "md" }) {
  const icon = useAppIcon(app.packageName);
  if (icon) return <img className={`apps-icon apps-icon--${size} apps-icon--real`} src={icon} alt="" draggable={false} />;
  const hue = hueOf(app.packageName);
  return (
    <span
      className={`apps-icon apps-icon--${size}`}
      style={{ "--app-hue": hue } as React.CSSProperties}
      aria-hidden="true"
    >
      {initialOf(app.label)}
    </span>
  );
}

interface AppTileProps {
  app: LauncherApp;
  tabbable: boolean;
  open: boolean;
  opening: boolean;
  onOpen: (app: LauncherApp) => void;
  onMenu: (app: LauncherApp, at: { x: number; y: number }) => void;
  onKeyDown: (e: KeyboardEvent<HTMLButtonElement>, app: LauncherApp) => void;
  onFocusTile: (pkg: string) => void;
}

/**
 * One app: a real button that opens it as a PC window, plus a separate ⋯ button for the
 * app's menu (never nested). Right-click on the tile opens the same menu.
 */
export const AppTile = memo(
  forwardRef<HTMLButtonElement, AppTileProps>(function AppTile(
    { app, tabbable, open, opening, onOpen, onMenu, onKeyDown, onFocusTile },
    ref,
  ) {
    const menuFromButton = (e: MouseEvent<HTMLButtonElement>) => {
      const r = e.currentTarget.getBoundingClientRect();
      onMenu(app, { x: r.left, y: r.bottom + 4 });
    };
    return (
      <li className={["apps-tile", open && "apps-tile--open", opening && "apps-tile--opening"].filter(Boolean).join(" ")}>
        <button
          ref={ref}
          type="button"
          className="apps-tile__main"
          tabIndex={tabbable ? 0 : -1}
          data-pkg={app.packageName}
          aria-label={`${app.label}${open ? ", open in a window" : ""}`}
          aria-busy={opening || undefined}
          title={app.label}
          onClick={() => onOpen(app)}
          onFocus={() => onFocusTile(app.packageName)}
          onKeyDown={(e) => onKeyDown(e, app)}
          onContextMenu={(e) => {
            e.preventDefault();
            onMenu(app, { x: e.clientX, y: e.clientY });
          }}
        >
          <span className="apps-tile__art">
            <AppIcon app={app} />
            {opening && (
              <span className="apps-tile__spinner" aria-hidden="true">
                <LoaderCircle size={22} />
              </span>
            )}
          </span>
          <span className="apps-tile__label">{app.label}</span>
          <span className="apps-tile__dot" aria-hidden="true" />
        </button>
        <button
          type="button"
          className="apps-tile__more"
          tabIndex={-1}
          aria-label={`More for ${app.label}`}
          aria-haspopup="menu"
          onClick={menuFromButton}
        >
          <Ellipsis size={16} aria-hidden="true" />
        </button>
      </li>
    );
  }),
);
