import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ArrowDownToLine, ChevronLeft, ChevronRight, Image as ImageIcon, Play, RefreshCw, X } from "lucide-react";
import { Button, EmptyState, SegmentedControl } from "../../components";
import { filesDownload, isTauri, photosFull, photosList, photosThumbnail, type PhoneMedia } from "../../lib/ipc";
import { formatMonth, formatSize, formatWhen } from "./fileFormat";
import { loadBlobUrl, resetFailures, useLazyImage } from "./lazyImage";
import { useTransfers } from "./transfers";

type Filter = "all" | "camera" | "screenshots" | "videos";
const PAGE = 120;

function matches(m: PhoneMedia, f: Filter) {
  if (f === "all") return true;
  if (f === "videos") return m.video;
  return m.album === f;
}

/** Preview colours for the browser preview (no phone bytes there). */
const PREVIEW_HUES = [210, 260, 330, 20, 160, 190];

function Thumb({ serial, item, onOpen, index }: { serial: string; item: PhoneMedia; onOpen: () => void; index: number }) {
  const [ref, src, state] = useLazyImage<HTMLButtonElement>(isTauri ? `t:${serial}:${item.id}:${item.modified}` : null, () =>
    photosThumbnail(serial, item.id, item.modified, item.video),
  );
  const label = `${item.video ? "Video" : "Photo"}, ${formatWhen(item.modified * 1000)}`;
  return (
    <button
      ref={ref}
      type="button"
      className={`photos-tile${src ? " is-ready" : ""}`}
      onClick={onOpen}
      aria-label={label}
      title={item.name}
      style={!isTauri ? { background: `hsl(${PREVIEW_HUES[index % PREVIEW_HUES.length]} 40% 35%)` } : undefined}
    >
      {src && <img src={src} alt="" draggable={false} decoding="async" />}
      {state === "error" && <ImageIcon className="photos-tile__fallback" aria-hidden="true" />}
      {item.video && (
        <span className="photos-tile__badge" aria-hidden="true">
          <Play />
        </span>
      )}
    </button>
  );
}

function Viewer({
  serial,
  items,
  index,
  setIndex,
  onClose,
  onSave,
}: {
  serial: string;
  items: PhoneMedia[];
  index: number;
  setIndex: (i: number) => void;
  onClose: () => void;
  onSave: (m: PhoneMedia) => void;
}) {
  const item = items[index];
  const [src, setSrc] = useState<string | null>(null);
  const [full, setFull] = useState(false);
  const panelRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    panelRef.current?.focus();
    return () => opener?.focus?.();
  }, []);

  useEffect(() => {
    if (!item || !isTauri) return;
    let alive = true;
    setFull(false);
    // Show the small preview at once, then swap in the full photo.
    const thumbKey = `t:${serial}:${item.id}:${item.modified}`;
    setSrc(null);
    loadBlobUrl(thumbKey, () => photosThumbnail(serial, item.id, item.modified, item.video))
      .then((u) => alive && setSrc((s) => s ?? u))
      .catch(() => undefined);
    if (!item.video) {
      loadBlobUrl(`f:${serial}:${item.id}:${item.modified}`, () => photosFull(serial, item.id), "image/*")
        .then((u) => {
          if (!alive) return;
          // HEIC and other formats the window can't draw: keep the preview.
          const probe = new Image();
          probe.onload = () => {
            if (!alive) return;
            setSrc(u);
            setFull(true);
          };
          probe.src = u;
        })
        .catch(() => undefined);
    }
    return () => {
      alive = false;
    };
  }, [serial, item]);

  const prev = useCallback(() => index > 0 && setIndex(index - 1), [index, setIndex]);
  const next = useCallback(() => index < items.length - 1 && setIndex(index + 1), [index, items.length, setIndex]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
      else if (e.key === "ArrowLeft") prev();
      else if (e.key === "ArrowRight") next();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose, prev, next]);

  if (!item) return null;
  return (
    <div className="photos-viewer" role="dialog" aria-modal="true" aria-label={item.name} ref={panelRef} tabIndex={-1}>
      <div className="photos-viewer__bar">
        <div className="photos-viewer__info">
          <p className="photos-viewer__name" title={item.path}>
            {item.name}
          </p>
          <p className="photos-viewer__meta tabular">
            {formatWhen(item.modified * 1000)} · {formatSize(item.size)}
            {!item.video && !full && isTauri ? " · loading full size…" : ""}
          </p>
        </div>
        <Button variant="primary" icon={<ArrowDownToLine aria-hidden="true" />} onClick={() => onSave(item)}>
          Save to PC
        </Button>
        <button type="button" className="files-icon-btn files-icon-btn--lg" aria-label="Close" onClick={onClose}>
          <X aria-hidden="true" />
        </button>
      </div>
      <div className="photos-viewer__stage" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
        <button
          type="button"
          className="photos-viewer__nav photos-viewer__nav--prev"
          aria-label="Previous"
          onClick={prev}
          disabled={index === 0}
        >
          <ChevronLeft aria-hidden="true" />
        </button>
        {src ? (
          <img className="photos-viewer__img" src={src} alt={item.name} draggable={false} />
        ) : (
          <div className="photos-viewer__placeholder" aria-hidden="true">
            <ImageIcon />
          </div>
        )}
        {item.video && (
          <p className="photos-viewer__note">
            Videos play on your PC: choose <strong>Save to PC</strong>, then open it from Copies.
          </p>
        )}
        <button
          type="button"
          className="photos-viewer__nav photos-viewer__nav--next"
          aria-label="Next"
          onClick={next}
          disabled={index >= items.length - 1}
        >
          <ChevronRight aria-hidden="true" />
        </button>
      </div>
    </div>
  );
}

export function PhotosTab({ serial, notify }: { serial: string; notify: (text: string, tone?: "error" | "ok") => void }) {
  const { track } = useTransfers();
  const [items, setItems] = useState<PhoneMedia[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState<Filter>("all");
  const [limit, setLimit] = useState(PAGE);
  const [open, setOpen] = useState<number | null>(null);
  const sentinel = useRef<HTMLDivElement>(null);

  const load = useCallback(() => {
    setError(null);
    resetFailures();
    photosList(serial)
      .then(setItems)
      .catch((e) => {
        setItems(null);
        setError(String(e));
      });
  }, [serial]);

  useEffect(load, [load]);

  const shown = useMemo(() => (items ?? []).filter((m) => matches(m, filter)), [items, filter]);
  useEffect(() => setLimit(PAGE), [filter]);

  // Load more as the end of the grid comes into view.
  useEffect(() => {
    const el = sentinel.current;
    if (!el) return;
    const io = new IntersectionObserver((e) => e[0].isIntersecting && setLimit((l) => l + PAGE), { rootMargin: "600px 0px" });
    io.observe(el);
    return () => io.disconnect();
  }, [shown.length, limit]);

  const groups = useMemo(() => {
    const out: { month: string; items: { m: PhoneMedia; i: number }[] }[] = [];
    shown.slice(0, limit).forEach((m, i) => {
      const month = formatMonth(m.modified * 1000);
      const last = out[out.length - 1];
      if (last && last.month === month) last.items.push({ m, i });
      else out.push({ month, items: [{ m, i }] });
    });
    return out;
  }, [shown, limit]);

  const save = (m: PhoneMedia) =>
    filesDownload(serial, m.path, false, m.size)
      .then((t) => track([t]))
      .catch((e) => notify(String(e), "error"));

  const counts = useMemo(() => {
    const c = { all: 0, camera: 0, screenshots: 0, videos: 0 };
    for (const m of items ?? []) {
      c.all++;
      if (m.video) c.videos++;
      if (m.album === "camera") c.camera++;
      if (m.album === "screenshots") c.screenshots++;
    }
    return c;
  }, [items]);

  return (
    <div className="photos">
      <div className="photos-toolbar">
        <SegmentedControl
          aria-label="Show"
          value={filter}
          onValueChange={(v) => setFilter(v as Filter)}
          items={[
            { value: "all", label: "All" },
            { value: "camera", label: "Camera" },
            { value: "screenshots", label: "Screenshots" },
            { value: "videos", label: "Videos" },
          ]}
        />
        <p className="photos-count tabular" role="status">
          {items ? `${shown.length.toLocaleString()} ${filter === "videos" ? "videos" : "items"}` : error ? "" : "Reading your photos…"}
        </p>
        <Button icon={<RefreshCw aria-hidden="true" />} aria-label="Refresh photos" title="Refresh" onClick={load} />
      </div>

      {error ? (
        <EmptyState
          icon={<ImageIcon />}
          title="Couldn't read your photos"
          description={error}
          action={<Button onClick={load}>Try again</Button>}
        />
      ) : !items ? (
        <div className="photos-grid" aria-hidden="true">
          {Array.from({ length: 24 }, (_, i) => (
            <span key={i} className="photos-tile photos-tile--skeleton" />
          ))}
        </div>
      ) : !shown.length ? (
        <EmptyState
          icon={<ImageIcon />}
          title={counts.all ? "Nothing here" : "No photos yet"}
          description={counts.all ? "Try another filter." : "Photos and videos from your phone's camera and screenshots show up here."}
        />
      ) : (
        <>
          {groups.map((g) => (
            <section key={g.month} className="photos-month" aria-label={g.month}>
              <h2 className="photos-month__title">{g.month}</h2>
              <div className="photos-grid">
                {g.items.map(({ m, i }) => (
                  <Thumb key={m.id} serial={serial} item={m} index={i} onOpen={() => setOpen(i)} />
                ))}
              </div>
            </section>
          ))}
          {limit < shown.length && <div ref={sentinel} className="photos-sentinel" aria-hidden="true" />}
        </>
      )}

      {open !== null && (
        <Viewer serial={serial} items={shown} index={open} setIndex={setOpen} onClose={() => setOpen(null)} onSave={save} />
      )}
    </div>
  );
}
