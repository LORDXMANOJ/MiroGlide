import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ArrowDownToLine, Download, Eraser, Pause, Play } from "lucide-react";
import { Button, GlassPanel, SearchField, SegmentedControl } from "../../components";
import { onLogcat, toolsLogcatClear, toolsLogcatStart, toolsLogcatStop, toolsSaveText, type LogLine } from "../../lib/ipc";

/** Lines kept in memory, and the most shown at once (keeps scrolling smooth). */
const KEEP = 5000;
const SHOW = 800;

const LEVEL_RANK: Record<string, number> = { V: 0, D: 1, I: 2, W: 3, E: 4, F: 5, S: 2 };
const LEVEL_NAME: Record<string, string> = {
  V: "Verbose",
  D: "Debug",
  I: "Info",
  W: "Warning",
  E: "Error",
  F: "Fatal",
  S: "Section",
};

const FILTERS = [
  { value: "0", label: "All" },
  { value: "2", label: "Info" },
  { value: "3", label: "Warnings" },
  { value: "4", label: "Errors" },
];

function toText(lines: LogLine[]) {
  return lines
    .map((l) => (l.level === "S" ? `--------- ${l.message}` : `${l.time} ${String(l.pid).padStart(5)} ${l.level} ${l.tag}: ${l.message}`))
    .join("\n");
}

export function LogsTab({ serial }: { serial: string }) {
  const [lines, setLines] = useState<LogLine[]>([]);
  const [paused, setPaused] = useState(false);
  const [held, setHeld] = useState(0);
  const [live, setLive] = useState<"starting" | "live" | "stopped">("starting");
  const [minLevel, setMinLevel] = useState("0");
  const [query, setQuery] = useState("");
  const [note, setNote] = useState<string | null>(null);
  const [atBottom, setAtBottom] = useState(true);

  const session = useRef<number | null>(null);
  const pausedRef = useRef(false);
  const pending = useRef<LogLine[]>([]);
  const listRef = useRef<HTMLDivElement>(null);

  const alive = useRef(true);
  const latest = useRef<Promise<number> | null>(null);
  const start = useCallback(() => {
    setLive("starting");
    const started = toolsLogcatStart(serial);
    latest.current = started;
    started
      .then((id) => {
        if (!alive.current) return;
        session.current = id;
        setLive("live");
      })
      .catch((e) => {
        if (!alive.current) return;
        setLive("stopped");
        setNote(String(e));
      });
    return started;
  }, [serial]);

  useEffect(() => {
    const off = onLogcat(
      (id, batch) => {
        if (session.current !== null && id !== session.current) return;
        if (pausedRef.current) {
          pending.current = pending.current.concat(batch).slice(-KEEP);
          setHeld(pending.current.length);
          return;
        }
        setLines((prev) => {
          const next = prev.concat(batch);
          return next.length > KEEP ? next.slice(next.length - KEEP) : next;
        });
      },
      (id) => {
        if (id === session.current) setLive("stopped");
      },
    );
    alive.current = true;
    start();
    return () => {
      alive.current = false;
      off();
      session.current = null;
      // Stop only the stream this view started, so a newer one keeps running.
      latest.current?.then((id) => toolsLogcatStop(id)).catch(() => undefined);
    };
  }, [start]);

  const togglePause = () => {
    const next = !paused;
    pausedRef.current = next;
    setPaused(next);
    if (!next && pending.current.length) {
      const add = pending.current;
      pending.current = [];
      setHeld(0);
      setLines((prev) => prev.concat(add).slice(-KEEP));
    }
  };

  const clear = async () => {
    setLines([]);
    pending.current = [];
    setHeld(0);
    try {
      await toolsLogcatClear(serial);
      setNote("Cleared. New lines will appear as they arrive.");
    } catch {
      setNote("Cleared this view. The phone kept its own copy of older lines.");
    }
  };

  const filtered = useMemo(() => {
    const min = Number(minLevel);
    const q = query.trim().toLowerCase();
    const out = lines.filter(
      (l) => (LEVEL_RANK[l.level] ?? 0) >= min && (!q || l.message.toLowerCase().includes(q) || l.tag.toLowerCase().includes(q)),
    );
    return out;
  }, [lines, minLevel, query]);
  const shown = filtered.length > SHOW ? filtered.slice(filtered.length - SHOW) : filtered;

  const exportLines = async () => {
    try {
      const path = await toolsSaveText("phone-logs", toText(filtered));
      setNote(`Saved ${filtered.length.toLocaleString()} lines to ${path}`);
    } catch (e) {
      setNote(String(e));
    }
  };

  // Follow new lines while the view is at the bottom.
  useEffect(() => {
    const el = listRef.current;
    if (el && atBottom) el.scrollTop = el.scrollHeight;
  }, [shown, atBottom]);

  const onScroll = () => {
    const el = listRef.current;
    if (!el) return;
    setAtBottom(el.scrollHeight - el.scrollTop - el.clientHeight < 24);
  };

  const jumpToLatest = () => {
    const el = listRef.current;
    if (el) el.scrollTop = el.scrollHeight;
    setAtBottom(true);
  };

  const statusText =
    live === "starting"
      ? "Connecting to the phone's logs…"
      : live === "stopped"
        ? "Stopped"
        : paused
          ? held
            ? `Paused · ${held.toLocaleString()} new lines waiting`
            : "Paused"
          : "Live";

  return (
    <div className="tools-logs">
      <div className="tools-toolbar">
        <SegmentedControl items={FILTERS} value={minLevel} onValueChange={setMinLevel} aria-label="Show levels" />
        <SearchField
          className="tools-toolbar__search"
          value={query}
          onValueChange={setQuery}
          placeholder="Search tag or message"
          aria-label="Search logs"
        />
        <div className="tools-toolbar__end">
          {live === "stopped" ? (
            <Button icon={<Play size={16} />} onClick={() => void start()}>
              Start again
            </Button>
          ) : (
            <Button icon={paused ? <Play size={16} /> : <Pause size={16} />} onClick={togglePause} aria-pressed={paused}>
              {paused ? "Resume" : "Pause"}
            </Button>
          )}
          <Button icon={<Eraser size={16} />} onClick={clear}>
            Clear
          </Button>
          <Button icon={<Download size={16} />} onClick={exportLines} disabled={!filtered.length}>
            Export
          </Button>
        </div>
      </div>

      <GlassPanel padding="none" className="tools-logs__panel">
        <div className="tools-logs__status">
          <span className={`tools-live tools-live--${paused ? "paused" : live}`} role="status">
            <span className="tools-live__dot" aria-hidden="true" />
            {statusText}
          </span>
          <span className="tools-logs__count tabular">
            {filtered.length > SHOW
              ? `Showing the latest ${SHOW.toLocaleString()} of ${filtered.length.toLocaleString()} lines`
              : `${filtered.length.toLocaleString()} lines`}
          </span>
        </div>
        <div
          ref={listRef}
          className="tools-logs__list selectable"
          onScroll={onScroll}
          tabIndex={0}
          role="log"
          aria-label="Phone logs"
          aria-live="off"
        >
          {shown.length === 0 ? (
            <p className="tools-logs__empty">
              {lines.length === 0 ? "Waiting for the first lines…" : "No lines match. Try another level or search."}
            </p>
          ) : (
            shown.map((l) =>
              l.level === "S" ? (
                <div key={l.id} className="tools-log tools-log--section">
                  {l.message}
                </div>
              ) : (
                <div key={l.id} className={`tools-log tools-log--${l.level}`}>
                  <span className="tools-log__time tabular">{l.time.slice(6)}</span>
                  <span className="tools-log__level" title={LEVEL_NAME[l.level]}>
                    {l.level}
                  </span>
                  <span className="tools-log__tag" title={l.tag}>
                    {l.tag}
                  </span>
                  <span className="tools-log__msg">{l.message}</span>
                </div>
              ),
            )
          )}
        </div>
        {!atBottom && shown.length > 0 && (
          <Button className="tools-logs__jump" icon={<ArrowDownToLine size={16} />} onClick={jumpToLatest}>
            Jump to latest
          </Button>
        )}
      </GlassPanel>
      {note && (
        <p className="tools-note selectable" role="status">
          {note}
        </p>
      )}
    </div>
  );
}
