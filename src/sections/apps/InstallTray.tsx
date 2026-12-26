import { useCallback, useEffect, useRef, useState } from "react";
import { CircleAlert, CircleCheck, LoaderCircle, PackagePlus, X } from "lucide-react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { appsInstall, isTauri } from "../../lib/ipc";

const APP_FILE = /\.(apk|apks|xapk|apkm)$/i;

export function isAppFile(path: string): boolean {
  return APP_FILE.test(path);
}

function fileName(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}

/**
 * Watches for files dragged onto the window while the Apps section is shown.
 * `dragging` is true while app files hover over the window; `onDrop` gets their paths.
 */
export function useAppDrop(onDrop: (paths: string[]) => void, onOther: () => void) {
  const [dragging, setDragging] = useState(false);
  const cb = useRef({ onDrop, onOther });
  cb.current = { onDrop, onOther };

  useEffect(() => {
    if (isTauri) {
      let off: (() => void) | undefined;
      let alive = true;
      getCurrentWebview()
        .onDragDropEvent((e) => {
          const p = e.payload;
          if (p.type === "enter") setDragging(p.paths.some(isAppFile));
          else if (p.type === "leave") setDragging(false);
          else if (p.type === "drop") {
            setDragging(false);
            const apps = p.paths.filter(isAppFile);
            if (apps.length) cb.current.onDrop(apps);
            else if (p.paths.length) cb.current.onOther();
          }
        })
        .then((un) => (alive ? (off = un) : un()))
        .catch(() => undefined);
      return () => {
        alive = false;
        off?.();
      };
    }
    // Browser preview: plain DOM drag events (file names only).
    let depth = 0;
    const enter = (e: DragEvent) => {
      if (!e.dataTransfer?.types.includes("Files")) return;
      depth++;
      setDragging(true);
    };
    const over = (e: DragEvent) => e.preventDefault();
    const leave = () => {
      depth = Math.max(0, depth - 1);
      if (!depth) setDragging(false);
    };
    const drop = (e: DragEvent) => {
      e.preventDefault();
      depth = 0;
      setDragging(false);
      const names = Array.from(e.dataTransfer?.files ?? []).map((f) => f.name);
      const apps = names.filter(isAppFile);
      if (apps.length) cb.current.onDrop(apps);
      else if (names.length) cb.current.onOther();
    };
    window.addEventListener("dragenter", enter);
    window.addEventListener("dragover", over);
    window.addEventListener("dragleave", leave);
    window.addEventListener("drop", drop);
    return () => {
      window.removeEventListener("dragenter", enter);
      window.removeEventListener("dragover", over);
      window.removeEventListener("dragleave", leave);
      window.removeEventListener("drop", drop);
    };
  }, []);

  return dragging;
}

interface Job {
  id: string;
  path: string;
  state: "waiting" | "working" | "done" | "failed";
  stage: string;
  message?: string;
}

/** Installs dropped files one after another and shows how each went. */
export function useInstallQueue(serial: string | null, onInstalled: () => void) {
  const [jobs, setJobs] = useState<Job[]>([]);
  const busy = useRef(false);
  const queue = useRef<Job[]>([]);
  const serialRef = useRef(serial);
  serialRef.current = serial;
  const doneRef = useRef(onInstalled);
  doneRef.current = onInstalled;

  const patch = (id: string, p: Partial<Job>) => setJobs((all) => all.map((j) => (j.id === id ? { ...j, ...p } : j)));

  const pump = useCallback(async () => {
    if (busy.current) return;
    busy.current = true;
    let any = false;
    while (queue.current.length) {
      const job = queue.current.shift()!;
      const s = serialRef.current;
      if (!s) {
        patch(job.id, { state: "failed", message: "Connect your phone, then drop the file again." });
        continue;
      }
      patch(job.id, { state: "working", stage: "Sending to your phone…" });
      try {
        const r = await appsInstall(s, job.path, job.id, (stage) => patch(job.id, { stage }));
        patch(job.id, { state: r.ok ? "done" : "failed", message: r.message });
        any ||= r.ok;
      } catch (e) {
        patch(job.id, { state: "failed", message: String(e) });
      }
    }
    busy.current = false;
    if (any) doneRef.current();
  }, []);

  const add = useCallback(
    (paths: string[]) => {
      const fresh = paths.map((path, i) => ({
        id: `inst-${Date.now()}-${i}`,
        path,
        state: "waiting" as const,
        stage: "Waiting…",
      }));
      queue.current.push(...fresh);
      setJobs((all) => [...all.filter((j) => j.state === "waiting" || j.state === "working"), ...fresh]);
      void pump();
    },
    [pump],
  );

  const clear = useCallback(() => setJobs((all) => all.filter((j) => j.state === "waiting" || j.state === "working")), []);

  return { jobs, add, clear };
}

export function DropOverlay({ show }: { show: boolean }) {
  return (
    <div className={["apps-drop", show && "apps-drop--show"].filter(Boolean).join(" ")} aria-hidden={!show}>
      <div className="apps-drop__card">
        <PackagePlus size={36} aria-hidden="true" />
        <p className="apps-drop__title">Drop to install on your phone</p>
        <p className="apps-drop__hint">.apk, .apks and .xapk files</p>
      </div>
    </div>
  );
}

export function InstallTray({ jobs, onClear }: { jobs: Job[]; onClear: () => void }) {
  if (!jobs.length) return null;
  const finished = jobs.every((j) => j.state === "done" || j.state === "failed");
  return (
    <section className="apps-install" aria-label="Installing apps">
      <ul className="apps-install__list" role="status" aria-live="polite">
        {jobs.map((j) => (
          <li key={j.id} className={`apps-install__row apps-install__row--${j.state}`}>
            <span className="apps-install__icon" aria-hidden="true">
              {j.state === "done" ? (
                <CircleCheck size={18} />
              ) : j.state === "failed" ? (
                <CircleAlert size={18} />
              ) : (
                <LoaderCircle size={18} className={j.state === "working" ? "apps-spin" : undefined} />
              )}
            </span>
            <span className="apps-install__text">
              <span className="apps-install__name">{fileName(j.path)}</span>
              <span className="apps-install__msg">{j.message ?? j.stage}</span>
            </span>
            {j.state === "working" && <span className="apps-install__bar" aria-hidden="true" />}
          </li>
        ))}
      </ul>
      {finished && (
        <button type="button" className="apps-install__close" aria-label="Dismiss" onClick={onClear}>
          <X size={16} aria-hidden="true" />
        </button>
      )}
    </section>
  );
}
