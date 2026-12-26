import { useCallback, useEffect, useRef, useState } from "react";
import { Camera, Circle, Clapperboard, ExternalLink, FolderOpen, Image as ImageIcon, Square } from "lucide-react";
import { Button, EmptyState, GlassPanel } from "../../components";
import {
  capturesList,
  capturesOpen,
  capturesOpenFolder,
  capturesRead,
  capturesRecordStart,
  capturesRecordStatus,
  capturesRecordStop,
  capturesReveal,
  capturesScreenshot,
  isTauri,
  type CaptureItem,
  type RecordingStatus,
} from "../../lib/ipc";
import { fileStamp, formatDuration, formatSize, formatWhen } from "./fileFormat";
import { useLazyImage } from "./lazyImage";

type Notify = (text: string, tone?: "error" | "ok") => void;

function ShotTile({ item, notify }: { item: CaptureItem; notify: Notify }) {
  const [ref, src, state] = useLazyImage<HTMLButtonElement>(isTauri ? `c:${item.path}:${item.modifiedMs}` : null, () =>
    capturesRead(item.path),
  );
  return (
    <li className="captures-shot">
      <button
        ref={ref}
        type="button"
        className={`captures-shot__img${src ? " is-ready" : ""}`}
        onClick={() => capturesOpen(item.path).catch((e) => notify(String(e), "error"))}
        aria-label={`Open screenshot from ${formatWhen(item.modifiedMs)}`}
        title={item.name}
      >
        {src && <img src={src} alt="" draggable={false} decoding="async" />}
        {(state === "error" || !isTauri) && <ImageIcon aria-hidden="true" className="captures-shot__fallback" />}
      </button>
      <div className="captures-shot__meta">
        <span className="tabular">{formatWhen(item.modifiedMs)}</span>
        <button
          type="button"
          className="files-icon-btn"
          aria-label={`Show ${item.name} in File Explorer`}
          title="Show in folder"
          onClick={() => capturesReveal(item.path).catch((e) => notify(String(e), "error"))}
        >
          <FolderOpen aria-hidden="true" />
        </button>
      </div>
    </li>
  );
}

function useElapsed(startedMs: number | null) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!startedMs) return;
    const id = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(id);
  }, [startedMs]);
  return startedMs ? (now - startedMs) / 1000 : 0;
}

export function CapturesTab({
  serial,
  online,
  autoShot,
  onAutoShotDone,
  notify,
}: {
  serial: string | null;
  online: boolean;
  /** Take a screenshot as soon as the tab opens (Home quick action). */
  autoShot: boolean;
  onAutoShotDone: () => void;
  notify: Notify;
}) {
  const [items, setItems] = useState<CaptureItem[] | null>(null);
  const [shooting, setShooting] = useState(false);
  const [rec, setRec] = useState<RecordingStatus | null>(null);
  const [recBusy, setRecBusy] = useState<"starting" | "stopping" | null>(null);
  const [latest, setLatest] = useState<CaptureItem | null>(null);
  const elapsed = useElapsed(rec?.recording ? rec.startedMs : null);
  const autoDone = useRef(false);

  const refresh = useCallback(() => {
    capturesList()
      .then(setItems)
      .catch((e) => {
        setItems([]);
        notify(String(e), "error");
      });
  }, [notify]);

  useEffect(refresh, [refresh]);

  // Recording state (it keeps going while you use other sections).
  useEffect(() => {
    let alive = true;
    const tick = () =>
      capturesRecordStatus()
        .then((s) => {
          if (!alive) return;
          setRec(s);
          if (s.stoppedReason) {
            notify(s.stoppedReason, "error");
            refresh();
          }
        })
        .catch(() => undefined);
    tick();
    const id = window.setInterval(tick, rec?.recording ? 1500 : 5000);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [rec?.recording, notify, refresh]);

  const shoot = useCallback(() => {
    if (!serial || shooting) return;
    setShooting(true);
    capturesScreenshot(serial, fileStamp())
      .then((it) => {
        setLatest(it);
        notify("Screenshot saved in Pictures › MiroGlide", "ok");
        refresh();
      })
      .catch((e) => notify(String(e), "error"))
      .finally(() => setShooting(false));
  }, [serial, shooting, notify, refresh]);

  useEffect(() => {
    if (autoShot && online && serial && !autoDone.current) {
      autoDone.current = true;
      onAutoShotDone();
      shoot();
    }
  }, [autoShot, online, serial, shoot, onAutoShotDone]);

  const startRec = () => {
    if (!serial) return;
    setRecBusy("starting");
    capturesRecordStart(serial, fileStamp())
      .then(setRec)
      .catch((e) => notify(String(e), "error"))
      .finally(() => setRecBusy(null));
  };

  const stopRec = () => {
    setRecBusy("stopping");
    capturesRecordStop()
      .then((it) => {
        setRec({ recording: false, startedMs: null, path: null, stoppedReason: null });
        if (it) notify(`Recording saved (${formatDuration(elapsed)}) in Videos › MiroGlide`, "ok");
        refresh();
      })
      .catch((e) => notify(String(e), "error"))
      .finally(() => setRecBusy(null));
  };

  const shots = items?.filter((i) => i.kind === "screenshot") ?? [];
  const recordings = items?.filter((i) => i.kind === "recording") ?? [];
  const recording = !!rec?.recording;
  const latestUrlItem = latest ?? shots[0] ?? null;

  return (
    <div className="captures">
      <div className="captures-actions">
        <GlassPanel className="captures-card">
          <span className="captures-card__icon captures-card__icon--blue" aria-hidden="true">
            <Camera />
          </span>
          <div className="captures-card__text">
            <h2>Screenshot</h2>
            <p>Saves a picture of your phone's screen to this PC.</p>
          </div>
          <Button variant="primary" icon={<Camera aria-hidden="true" />} onClick={shoot} disabled={!online || shooting}>
            {shooting ? "Taking…" : "Take screenshot"}
          </Button>
        </GlassPanel>

        <GlassPanel className={`captures-card${recording ? " is-recording" : ""}`}>
          <span className="captures-card__icon captures-card__icon--red" aria-hidden="true">
            {recording ? <span className="captures-rec-dot" /> : <Circle />}
          </span>
          <div className="captures-card__text">
            <h2>{recording ? "Recording…" : "Record screen"}</h2>
            <p role="status" className="tabular">
              {recording
                ? `${formatDuration(elapsed)} · Recording your phone's screen and sound`
                : recBusy === "starting"
                  ? "Getting ready…"
                  : "Records your phone's screen with sound. Stop whenever you like."}
            </p>
          </div>
          {recording ? (
            <Button variant="accent" destructive icon={<Square aria-hidden="true" />} onClick={stopRec} disabled={recBusy !== null}>
              {recBusy === "stopping" ? "Saving…" : "Stop"}
            </Button>
          ) : (
            <Button variant="accent" icon={<Circle aria-hidden="true" />} onClick={startRec} disabled={!online || recBusy !== null}>
              {recBusy === "starting" ? "Starting…" : "Start recording"}
            </Button>
          )}
        </GlassPanel>
      </div>
      {!online && <p className="captures-offline">Connect your phone to take screenshots or record. Your saved captures are below.</p>}

      <section className="captures-section" aria-labelledby="captures-shots">
        <header className="captures-section__head">
          <h2 id="captures-shots">Screenshots</h2>
          <span className="captures-section__count tabular">{items ? shots.length : ""}</span>
          <Button icon={<FolderOpen aria-hidden="true" />} onClick={() => capturesOpenFolder("screenshot").catch((e) => notify(String(e), "error"))}>
            Open folder
          </Button>
        </header>
        {items && !shots.length ? (
          <EmptyState icon={<ImageIcon />} title="No screenshots yet" description="Take one above; it's saved in Pictures › MiroGlide › Screenshots." />
        ) : (
          <ul className="captures-shots" aria-label="Screenshots">
            {(latestUrlItem && !shots.some((s) => s.path === latestUrlItem.path) ? [latestUrlItem, ...shots] : shots)
              .slice(0, 60)
              .map((s) => (
                <ShotTile key={s.path} item={s} notify={notify} />
              ))}
          </ul>
        )}
      </section>

      <section className="captures-section" aria-labelledby="captures-recs">
        <header className="captures-section__head">
          <h2 id="captures-recs">Screen recordings</h2>
          <span className="captures-section__count tabular">{items ? recordings.length : ""}</span>
          <Button icon={<FolderOpen aria-hidden="true" />} onClick={() => capturesOpenFolder("recording").catch((e) => notify(String(e), "error"))}>
            Open folder
          </Button>
        </header>
        {items && !recordings.length ? (
          <EmptyState icon={<Clapperboard />} title="No recordings yet" description="Start a recording above; it's saved in Videos › MiroGlide › Recordings." />
        ) : (
          <GlassPanel padding="none" className="captures-recs">
            <ul aria-label="Screen recordings">
              {recordings.map((r) => (
                <li key={r.path} className="captures-rec">
                  <span className="captures-rec__icon" aria-hidden="true">
                    <Clapperboard />
                  </span>
                  <div className="captures-rec__text">
                    <p className="captures-rec__name" title={r.name}>
                      {r.name.replace(/\.(mkv|mp4)$/i, "")}
                    </p>
                    <p className="captures-rec__meta tabular">
                      {formatWhen(r.modifiedMs)} · {formatSize(r.size)}
                    </p>
                  </div>
                  <Button icon={<ExternalLink aria-hidden="true" />} onClick={() => capturesOpen(r.path).catch((e) => notify(String(e), "error"))}>
                    Play
                  </Button>
                  <button
                    type="button"
                    className="files-icon-btn"
                    aria-label={`Show ${r.name} in File Explorer`}
                    title="Show in folder"
                    onClick={() => capturesReveal(r.path).catch((e) => notify(String(e), "error"))}
                  >
                    <FolderOpen aria-hidden="true" />
                  </button>
                </li>
              ))}
            </ul>
          </GlassPanel>
        )}
      </section>
    </div>
  );
}
