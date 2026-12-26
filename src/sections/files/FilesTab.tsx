import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  ArrowDownToLine,
  ChartPie,
  ChevronRight,
  Copy,
  Eye,
  EyeOff,
  File,
  FileArchive,
  FileImage,
  FileMusic,
  FileSpreadsheet,
  FileText,
  FileVideoCamera,
  Folder,
  FolderPlus,
  FolderSync,
  Pencil,
  RefreshCw,
  Smartphone,
  Trash,
  Upload,
  Wrench,
} from "lucide-react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { Button, EmptyState, GlassPanel, Input, Menu, Modal, SearchField } from "../../components";
import {
  filesDelete,
  filesDownload,
  filesFolderSizes,
  filesList,
  filesMakeFolder,
  filesRename,
  filesUpload,
  isTauri,
  type FolderSize,
  type RemoteEntry,
} from "../../lib/ipc";
import { fileKind, formatSize, formatWhen, type FileKind } from "./fileFormat";
import { useTransfers } from "./transfers";

export const ROOT = "/storage/emulated/0";

const PLACES: { label: string; path: string }[] = [
  { label: "Phone storage", path: ROOT },
  { label: "Downloads", path: `${ROOT}/Download` },
  { label: "Pictures", path: `${ROOT}/Pictures` },
  { label: "Camera", path: `${ROOT}/DCIM` },
  { label: "Music", path: `${ROOT}/Music` },
  { label: "Documents", path: `${ROOT}/Documents` },
];

const PAGE = 300;

const KIND_ICON: Record<FileKind, ReactNode> = {
  folder: <Folder />,
  image: <FileImage />,
  video: <FileVideoCamera />,
  audio: <FileMusic />,
  document: <FileText />,
  sheet: <FileSpreadsheet />,
  archive: <FileArchive />,
  app: <Smartphone />,
  other: <File />,
};

function crumbs(path: string): { label: string; path: string }[] {
  const rest = path.slice(ROOT.length).split("/").filter(Boolean);
  const out = [{ label: "Phone storage", path: ROOT }];
  rest.forEach((seg, i) => out.push({ label: seg, path: `${ROOT}/${rest.slice(0, i + 1).join("/")}` }));
  return out;
}

type Dialog =
  | { kind: "new" }
  | { kind: "rename"; entry: RemoteEntry }
  | { kind: "delete"; entry: RemoteEntry }
  | { kind: "space" }
  | null;

export interface FilesTabProps {
  serial: string;
  path: string;
  setPath: (p: string) => void;
  notify: (text: string, tone?: "error" | "ok") => void;
}

export function FilesTab({ serial, path, setPath, notify }: FilesTabProps) {
  const { track } = useTransfers();
  const [entries, setEntries] = useState<RemoteEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [showHidden, setShowHidden] = useState(false);
  const [query, setQuery] = useState("");
  const [limit, setLimit] = useState(PAGE);
  const [dialog, setDialog] = useState<Dialog>(null);
  const [dragging, setDragging] = useState(false);
  const pathRef = useRef(path);
  pathRef.current = path;

  const load = useCallback(
    (p = pathRef.current) => {
      setLoading(true);
      filesList(serial, p)
        .then((list) => {
          if (p !== pathRef.current) return;
          setEntries(list);
          setError(null);
        })
        .catch((e) => {
          if (p !== pathRef.current) return;
          setEntries(null);
          setError(String(e));
        })
        .finally(() => p === pathRef.current && setLoading(false));
    },
    [serial],
  );

  useEffect(() => {
    setEntries(null);
    setQuery("");
    setLimit(PAGE);
    load(path);
  }, [path, load]);

  // Refresh this folder when an upload into it finishes.
  const { transfers } = useTransfers();
  const doneUploads = transfers.filter((t) => t.direction === "upload" && t.state === "done" && t.to.startsWith(path + "/")).length;
  useEffect(() => {
    if (doneUploads) load();
  }, [doneUploads, load]);

  // Drag files from Windows onto the window to copy them here.
  useEffect(() => {
    if (!isTauri) return;
    let unlisten: (() => void) | undefined;
    let alive = true;
    getCurrentWebview()
        .onDragDropEvent((event) => {
          const p = event.payload;
          if (p.type === "enter") setDragging(true);
          else if (p.type === "leave") setDragging(false);
          else if (p.type === "drop") {
            setDragging(false);
            if (!p.paths.length) return;
            filesUpload(serial, p.paths, pathRef.current)
              .then(track)
              .catch((e) => notify(String(e), "error"));
          }
        })
        .then((fn) => (alive ? (unlisten = fn) : fn()));
    return () => {
      alive = false;
      unlisten?.();
    };
  }, [serial, track, notify]);

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (entries ?? []).filter((e) => (showHidden || !e.hidden) && (!q || e.name.toLowerCase().includes(q)));
  }, [entries, showHidden, query]);

  const download = (e: RemoteEntry) =>
    filesDownload(serial, e.path, e.isDir, e.size)
      .then((t) => track([t]))
      .catch((err) => notify(String(err), "error"));

  const here = crumbs(path);
  const folderName = here[here.length - 1].label;

  return (
    <div className="files-browser">
      <nav className="files-places" aria-label="Places on your phone">
        {PLACES.map((p) => (
          <button
            key={p.path}
            type="button"
            className={`files-chip${path === p.path ? " is-active" : ""}`}
            aria-current={path === p.path ? "location" : undefined}
            onClick={() => setPath(p.path)}
          >
            {p.label}
          </button>
        ))}
      </nav>

      <GlassPanel padding="none" className="files-panel">
        <div className="files-toolbar">
          <nav aria-label="Folder path" className="files-crumbs">
            <ol>
              {here.map((c, i) => (
                <li key={c.path}>
                  {i > 0 && <ChevronRight className="files-crumbs__sep" aria-hidden="true" />}
                  {i === here.length - 1 ? (
                    <span aria-current="page" className="files-crumbs__current">
                      {c.label}
                    </span>
                  ) : (
                    <button type="button" onClick={() => setPath(c.path)}>
                      {c.label}
                    </button>
                  )}
                </li>
              ))}
            </ol>
          </nav>
          <div className="files-toolbar__actions">
            <SearchField
              className="files-search"
              placeholder="Search"
              aria-label={`Search in ${folderName}`}
              value={query}
              onValueChange={setQuery}
            />
            <Button icon={<FolderPlus aria-hidden="true" />} onClick={() => setDialog({ kind: "new" })}>
              New folder
            </Button>
            <Button icon={<RefreshCw aria-hidden="true" />} aria-label="Refresh" title="Refresh" onClick={() => load()} disabled={loading} />
            <Menu
              aria-label="More tools"
              icon={<Wrench aria-hidden="true" />}
              align="end"
              items={[
                { label: "What's using space here", icon: <ChartPie />, onSelect: () => setDialog({ kind: "space" }) },
                {
                  label: showHidden ? "Hide hidden files" : "Show hidden files",
                  icon: showHidden ? <EyeOff /> : <Eye />,
                  onSelect: () => setShowHidden((v) => !v),
                },
                "separator",
                { label: "Find duplicates (coming soon)", icon: <Copy />, disabled: true },
                { label: "Keep a folder in sync (coming soon)", icon: <FolderSync />, disabled: true },
              ]}
            />
          </div>
        </div>

        <div className="files-list-wrap" aria-busy={loading}>
          {error ? (
            <div className="files-state">
              <EmptyState
                icon={<Folder />}
                title="Couldn't open this folder"
                description={error}
                action={<Button onClick={() => setPath(ROOT)}>Go to phone storage</Button>}
              />
            </div>
          ) : entries === null ? (
            <ul className="files-list" aria-label="Loading files">
              {Array.from({ length: 8 }, (_, i) => (
                <li key={i} className="files-row files-row--skeleton" aria-hidden="true">
                  <span className="files-skel files-skel--icon" />
                  <span className="files-skel files-skel--name" style={{ width: `${40 + ((i * 17) % 35)}%` }} />
                </li>
              ))}
            </ul>
          ) : visible.length === 0 ? (
            <div className="files-state">
              <EmptyState
                icon={query ? <File /> : <Upload />}
                title={query ? "Nothing matches" : "This folder is empty"}
                description={query ? `No names here contain "${query}".` : "Drag files from your PC onto this window to copy them here."}
              />
            </div>
          ) : (
            <>
              <div className="files-row files-row--head" aria-hidden="true">
                <span>Name</span>
                <span>Size</span>
                <span>Changed</span>
                <span />
              </div>
              <ul className="files-list" aria-label={`Files in ${folderName}`}>
                {visible.slice(0, limit).map((e) => {
                  const kind = fileKind(e.name, e.isDir);
                  const label = (
                    <>
                      <span className={`files-row__icon files-row__icon--${kind}`} aria-hidden="true">
                        {KIND_ICON[kind]}
                      </span>
                      <span className="files-row__name" title={e.name}>
                        {e.name}
                      </span>
                    </>
                  );
                  return (
                    <li key={e.path} className={`files-row${e.hidden ? " is-hidden" : ""}`}>
                      {e.isDir ? (
                        <button type="button" className="files-row__main" onClick={() => setPath(e.path)}>
                          {label}
                        </button>
                      ) : (
                        <div className="files-row__main">{label}</div>
                      )}
                      <span className="files-row__size tabular">{e.isDir ? "Folder" : formatSize(e.size)}</span>
                      <span className="files-row__date tabular">{formatWhen(e.modified * 1000)}</span>
                      <span className="files-row__actions">
                        <button
                          type="button"
                          className="files-icon-btn"
                          aria-label={`Copy ${e.name} to PC`}
                          title="Copy to PC"
                          onClick={() => download(e)}
                        >
                          <ArrowDownToLine aria-hidden="true" />
                        </button>
                        <Menu
                          aria-label={`More for ${e.name}`}
                          align="end"
                          items={[
                            { label: "Copy to PC", icon: <ArrowDownToLine />, onSelect: () => download(e) },
                            { label: "Rename", icon: <Pencil />, onSelect: () => setDialog({ kind: "rename", entry: e }) },
                            "separator",
                            { label: "Delete", icon: <Trash />, destructive: true, onSelect: () => setDialog({ kind: "delete", entry: e }) },
                          ]}
                        />
                      </span>
                    </li>
                  );
                })}
              </ul>
              {visible.length > limit && (
                <div className="files-more">
                  <Button onClick={() => setLimit((l) => l + PAGE)}>
                    Show more ({visible.length - limit} left)
                  </Button>
                </div>
              )}
              <p className="files-count tabular" role="status">
                {visible.length} {visible.length === 1 ? "item" : "items"}
                {!showHidden && entries.some((e) => e.hidden) ? " · hidden files not shown" : ""}
              </p>
            </>
          )}

          <div className={`files-drop${dragging ? " is-on" : ""}`} aria-hidden={!dragging}>
            <Upload aria-hidden="true" />
            <p>
              Drop to copy into <strong>{folderName}</strong> on your phone
            </p>
          </div>
        </div>
      </GlassPanel>

      <NameDialog
        open={dialog?.kind === "new"}
        title="New folder"
        action="Make folder"
        initial=""
        onClose={() => setDialog(null)}
        onSubmit={(name) =>
          filesMakeFolder(serial, path, name).then(() => {
            notify(`Made "${name}"`, "ok");
            load();
          })
        }
      />
      <NameDialog
        open={dialog?.kind === "rename"}
        title={dialog?.kind === "rename" ? `Rename "${dialog.entry.name}"` : "Rename"}
        action="Rename"
        initial={dialog?.kind === "rename" ? dialog.entry.name : ""}
        onClose={() => setDialog(null)}
        onSubmit={(name) =>
          dialog?.kind === "rename"
            ? filesRename(serial, dialog.entry.path, name).then(() => load())
            : Promise.resolve()
        }
      />
      <DeleteDialog
        entry={dialog?.kind === "delete" ? dialog.entry : null}
        onClose={() => setDialog(null)}
        onConfirm={(e) =>
          filesDelete(serial, e.path).then(() => {
            notify(`Deleted "${e.name}"`, "ok");
            load();
          })
        }
      />
      <SpaceDialog
        open={dialog?.kind === "space"}
        serial={serial}
        path={path}
        folderName={folderName}
        onClose={() => setDialog(null)}
        onOpen={(p) => {
          setDialog(null);
          setPath(p);
        }}
      />
    </div>
  );
}

function NameDialog({
  open,
  title,
  action,
  initial,
  onClose,
  onSubmit,
}: {
  open: boolean;
  title: string;
  action: string;
  initial: string;
  onClose: () => void;
  onSubmit: (name: string) => Promise<unknown>;
}) {
  const [name, setName] = useState(initial);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    setName(initial);
    setError(null);
    setBusy(false);
    // Focus the field (after Modal's own focus) and select the name before the extension.
    const id = window.setTimeout(() => {
      const el = inputRef.current;
      if (!el) return;
      el.focus();
      const dot = initial.lastIndexOf(".");
      el.setSelectionRange(0, dot > 0 ? dot : initial.length);
    }, 30);
    return () => window.clearTimeout(id);
  }, [open, initial]);

  const submit = () => {
    if (!name.trim() || busy) return;
    setBusy(true);
    onSubmit(name.trim())
      .then(onClose)
      .catch((e) => {
        setError(String(e));
        setBusy(false);
      });
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={title}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={submit} disabled={!name.trim() || busy}>
            {busy ? "Working…" : action}
          </Button>
        </>
      }
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <Input ref={inputRef} aria-label="Name" value={name} onValueChange={setName} spellCheck={false} />
        {error && (
          <p className="files-form-error" role="alert">
            {error}
          </p>
        )}
      </form>
    </Modal>
  );
}

function DeleteDialog({
  entry,
  onClose,
  onConfirm,
}: {
  entry: RemoteEntry | null;
  onClose: () => void;
  onConfirm: (e: RemoteEntry) => Promise<unknown>;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    setBusy(false);
    setError(null);
  }, [entry]);
  return (
    <Modal
      open={!!entry}
      onClose={onClose}
      title={entry ? `Delete "${entry.name}"?` : "Delete?"}
      actions={
        <>
          <Button onClick={onClose}>Keep it</Button>
          <Button
            variant="accent"
            destructive
            disabled={busy}
            onClick={() => {
              if (!entry) return;
              setBusy(true);
              onConfirm(entry)
                .then(onClose)
                .catch((e) => {
                  setError(String(e));
                  setBusy(false);
                });
            }}
          >
            {busy ? "Deleting…" : "Delete"}
          </Button>
        </>
      }
    >
      <p>
        {entry?.isDir
          ? "This folder and everything in it will be removed from your phone."
          : "This file will be removed from your phone."}{" "}
        It won't go to a recycle bin, so it can't be brought back.
      </p>
      {error && (
        <p className="files-form-error" role="alert">
          {error}
        </p>
      )}
    </Modal>
  );
}

function SpaceDialog({
  open,
  serial,
  path,
  folderName,
  onClose,
  onOpen,
}: {
  open: boolean;
  serial: string;
  path: string;
  folderName: string;
  onClose: () => void;
  onOpen: (path: string) => void;
}) {
  const [sizes, setSizes] = useState<FolderSize[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    let alive = true;
    setSizes(null);
    setError(null);
    filesFolderSizes(serial, path)
      .then((s) => alive && setSizes(s))
      .catch((e) => alive && setError(String(e)));
    return () => {
      alive = false;
    };
  }, [open, serial, path]);

  const top = sizes?.slice(0, 12) ?? [];
  const max = top[0]?.bytes || 1;
  const total = sizes?.reduce((s, f) => s + f.bytes, 0) ?? 0;

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={`What's using space in ${folderName}`}
      width={520}
      actions={<Button variant="primary" onClick={onClose}>Done</Button>}
    >
      {error ? (
        <p role="alert">{error}</p>
      ) : !sizes ? (
        <p role="status" className="files-space__loading">
          Adding up sizes… big folders can take a few seconds.
        </p>
      ) : !top.length ? (
        <p>This folder is empty.</p>
      ) : (
        <>
          <p className="files-space__total tabular">{formatSize(total)} in total</p>
          <ul className="files-space">
            {top.map((f) => (
              <li key={f.path}>
                {(() => {
                  const inner = (
                    <>
                      <span className="files-space__name">
                        {f.isDir ? <Folder aria-hidden="true" /> : <File aria-hidden="true" />}
                        {f.name}
                      </span>
                      <span className="files-space__size tabular">{formatSize(f.bytes)}</span>
                      <span className="files-space__bar" aria-hidden="true">
                        <span style={{ width: `${Math.max(2, (f.bytes / max) * 100)}%` }} />
                      </span>
                    </>
                  );
                  return f.isDir ? (
                    <button type="button" className="files-space__row" onClick={() => onOpen(f.path)} title={`Open ${f.name}`}>
                      {inner}
                    </button>
                  ) : (
                    <div className="files-space__row">{inner}</div>
                  );
                })()}
              </li>
            ))}
          </ul>
          <p className="files-space__hint">Choose a folder to open it.</p>
        </>
      )}
    </Modal>
  );
}
