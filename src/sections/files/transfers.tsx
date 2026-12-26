/**
 * Copies between phone and PC, shared by the Files and Photos tabs. Polls the backend
 * quickly while something is copying, slowly otherwise.
 */
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { ArrowDownToLine, ArrowUpFromLine, Check, FolderOpen, Info, X } from "lucide-react";
import { Button } from "../../components";
import {
  filesCancelTransfer,
  filesClearTransfers,
  filesOpenDownloads,
  filesRevealDownload,
  filesTransfers,
  type Transfer,
} from "../../lib/ipc";
import { formatSize } from "./fileFormat";

interface TransfersValue {
  transfers: Transfer[];
  running: number;
  open: boolean;
  setOpen: (open: boolean) => void;
  /** Call after starting copies so they show up at once. */
  track: (started: Transfer[]) => void;
  refresh: () => void;
}

const Ctx = createContext<TransfersValue | null>(null);

export function TransfersProvider({ children, onFinished }: { children: ReactNode; onFinished?: (t: Transfer) => void }) {
  const [transfers, setTransfers] = useState<Transfer[]>([]);
  const [open, setOpen] = useState(false);
  const known = useRef(new Map<number, Transfer["state"]>());
  const finishedRef = useRef(onFinished);
  finishedRef.current = onFinished;

  const apply = useCallback((list: Transfer[]) => {
    for (const t of list) {
      const before = known.current.get(t.id);
      if (before === "running" && t.state !== "running") finishedRef.current?.(t);
      known.current.set(t.id, t.state);
    }
    setTransfers((prev) => (JSON.stringify(prev) === JSON.stringify(list) ? prev : list));
  }, []);

  const refresh = useCallback(() => {
    filesTransfers().then(apply).catch(() => undefined);
  }, [apply]);

  const running = transfers.filter((t) => t.state === "running").length;

  useEffect(() => {
    refresh();
    const id = window.setInterval(refresh, running ? 600 : 4000);
    return () => window.clearInterval(id);
  }, [refresh, running]);

  const track = useCallback(
    (started: Transfer[]) => {
      if (!started.length) return;
      for (const t of started) known.current.set(t.id, t.state);
      setTransfers((prev) => [...started.filter((s) => !prev.some((p) => p.id === s.id)), ...prev]);
      setOpen(true);
      refresh();
    },
    [refresh],
  );

  const value = useMemo(() => ({ transfers, running, open, setOpen, track, refresh }), [transfers, running, open, track, refresh]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useTransfers(): TransfersValue {
  const v = useContext(Ctx);
  if (!v) throw new Error("useTransfers must be used inside <TransfersProvider>");
  return v;
}

function TransferRow({ t, onError }: { t: Transfer; onError: (msg: string) => void }) {
  const pct = t.totalBytes ? Math.min(100, Math.round((t.doneBytes / t.totalBytes) * 100)) : null;
  const down = t.direction === "download";
  let detail: string;
  if (t.state === "running") {
    detail = t.totalBytes
      ? `${formatSize(t.doneBytes)} of ${formatSize(t.totalBytes)}`
      : `${formatSize(t.doneBytes)} copied`;
  } else if (t.state === "done") detail = down ? "Saved in Downloads" : "On your phone";
  else if (t.state === "cancelled") detail = "Cancelled";
  else detail = t.error ?? "Didn't finish";

  return (
    <li className={`files-transfer files-transfer--${t.state}`}>
      <span className="files-transfer__icon" aria-hidden="true">
        {t.state === "done" ? <Check /> : t.state === "failed" ? <Info /> : down ? <ArrowDownToLine /> : <ArrowUpFromLine />}
      </span>
      <div className="files-transfer__body">
        <p className="files-transfer__name" title={t.name}>
          {t.name}
        </p>
        <p className="files-transfer__detail tabular">{detail}</p>
        {t.state === "running" && (
          <div
            className={`files-meter${pct === null ? " files-meter--busy" : ""}`}
            role="progressbar"
            aria-label={`Copying ${t.name}`}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={pct ?? undefined}
          >
            <span style={{ width: `${pct ?? 30}%` }} />
          </div>
        )}
      </div>
      {t.state === "running" && (
        <button type="button" className="files-icon-btn" aria-label={`Cancel copying ${t.name}`} onClick={() => filesCancelTransfer(t.id)}>
          <X aria-hidden="true" />
        </button>
      )}
      {t.state === "done" && down && (
        <button
          type="button"
          className="files-icon-btn"
          aria-label={`Show ${t.name} in File Explorer`}
          title="Show in folder"
          onClick={() => filesRevealDownload(t.id).catch((e) => onError(String(e)))}
        >
          <FolderOpen aria-hidden="true" />
        </button>
      )}
    </li>
  );
}

/** Slide-over list of copies, anchored to the right of the page. */
export function TransfersDrawer({ onError }: { onError: (msg: string) => void }) {
  const { transfers, running, open, setOpen, refresh } = useTransfers();
  const panelRef = useRef<HTMLElement>(null);

  useEffect(() => {
    if (!open) return;
    panelRef.current?.focus();
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [open, setOpen]);

  return (
    <aside
      ref={panelRef}
      className={`files-drawer${open ? " is-open" : ""}`}
      aria-label="Copies"
      aria-hidden={!open}
      inert={!open}
      tabIndex={-1}
    >
      <header className="files-drawer__head">
        <h2>Copies</h2>
        <p className="tabular" role="status">
          {running ? `${running} copying` : transfers.length ? "All done" : "Nothing yet"}
        </p>
        <button type="button" className="files-icon-btn" aria-label="Close copies" onClick={() => setOpen(false)}>
          <X aria-hidden="true" />
        </button>
      </header>
      {transfers.length ? (
        <ul className="files-drawer__list">
          {transfers.map((t) => (
            <TransferRow key={t.id} t={t} onError={onError} />
          ))}
        </ul>
      ) : (
        <p className="files-drawer__empty">
          Files you copy show up here. Drag files from your PC onto the Files list to put them on your phone.
        </p>
      )}
      <footer className="files-drawer__foot">
        <Button icon={<FolderOpen aria-hidden="true" />} onClick={() => filesOpenDownloads().catch((e) => onError(String(e)))}>
          Open Downloads
        </Button>
        {transfers.some((t) => t.state !== "running") && (
          <Button onClick={() => filesClearTransfers().then(refresh)}>Clear finished</Button>
        )}
      </footer>
    </aside>
  );
}
