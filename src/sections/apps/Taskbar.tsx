import { Columns2, Layers, Volume2, X } from "lucide-react";
import { Button } from "../../components";
import type { DesktopWindow, LauncherApp } from "../../lib/ipc";
import { AppIcon } from "./AppTile";

interface TaskbarProps {
  windows: DesktopWindow[];
  onFocus: (w: DesktopWindow) => void;
  onClose: (w: DesktopWindow) => void;
  onTile: () => void;
  onCascade: () => void;
  onCloseAll: () => void;
}

/** Strip of open app windows: bring one forward, close it, or arrange them all. */
export function Taskbar({ windows, onFocus, onClose, onTile, onCascade, onCloseAll }: TaskbarProps) {
  if (windows.length === 0) return null;
  return (
    <section className="apps-taskbar" aria-label="Open windows">
      <h2 className="apps-taskbar__title">
        Open windows <span className="tabular">({windows.length})</span>
      </h2>
      <ul className="apps-taskbar__list">
        {windows.map((w) => {
          const app: LauncherApp = { packageName: w.packageName, label: w.label, isSystem: false };
          return (
            <li key={w.id} className={["apps-chip", !w.ready && "apps-chip--starting"].filter(Boolean).join(" ")}>
              <button
                type="button"
                className="apps-chip__main"
                onClick={() => onFocus(w)}
                title={w.ready ? `Show ${w.label}` : `${w.label} is opening`}
              >
                <AppIcon app={app} size="sm" />
                <span className="apps-chip__label">{w.label}</span>
                {w.hasAudio && (
                  <span className="apps-chip__audio" title="Plays your phone's sound on this PC">
                    <Volume2 size={13} aria-hidden="true" />
                    <span className="visually-hidden">, plays sound</span>
                  </span>
                )}
                {!w.ready && <span className="visually-hidden">, opening</span>}
              </button>
              <button type="button" className="apps-chip__close" aria-label={`Close ${w.label}`} onClick={() => onClose(w)}>
                <X size={14} aria-hidden="true" />
              </button>
            </li>
          );
        })}
      </ul>
      <div className="apps-taskbar__actions">
        <Button icon={<Columns2 size={16} />} onClick={onTile} disabled={windows.length < 2} title="Place the windows side by side">
          Tile
        </Button>
        <Button icon={<Layers size={16} />} onClick={onCascade} title="Stack the windows neatly">
          Cascade
        </Button>
        <Button icon={<X size={16} />} aria-label="Close all windows" onClick={onCloseAll} title="Close all windows" />
      </div>
    </section>
  );
}
