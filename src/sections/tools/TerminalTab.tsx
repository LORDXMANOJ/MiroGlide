import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { CornerDownLeft, Eraser } from "lucide-react";
import { Button, GlassPanel } from "../../components";
import { useSetting } from "../../lib/settings";
import { toolsShell, type ShellResult } from "../../lib/ipc";

const HISTORY_MAX = 40;

const SUGGESTIONS = ["getprop ro.product.model", "dumpsys battery", "pm list packages -3", "df -h /data", "wm size", "uptime"];

interface Entry {
  id: number;
  command: string;
  result?: ShellResult;
  error?: string;
}

/** One-shot shell commands on the phone, with history (Up / Down) and output. */
export function TerminalTab({ serial }: { serial: string }) {
  const [history, setHistory] = useSetting<string[]>("tools.terminalHistory", []);
  const [entries, setEntries] = useState<Entry[]>([]);
  const [command, setCommand] = useState("");
  const [running, setRunning] = useState(false);
  const [cursor, setCursor] = useState<number | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const outRef = useRef<HTMLDivElement>(null);
  const nextId = useRef(1);

  useEffect(() => {
    const el = outRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [entries]);

  const run = async (text: string) => {
    const cmd = text.trim();
    if (!cmd || running) return;
    const id = nextId.current++;
    setEntries((e) => [...e, { id, command: cmd }]);
    setCommand("");
    setCursor(null);
    setHistory([cmd, ...history.filter((h) => h !== cmd)].slice(0, HISTORY_MAX));
    setRunning(true);
    try {
      const result = await toolsShell(serial, cmd);
      setEntries((e) => e.map((x) => (x.id === id ? { ...x, result } : x)));
    } catch (err) {
      setEntries((e) => e.map((x) => (x.id === id ? { ...x, error: String(err) } : x)));
    } finally {
      setRunning(false);
      inputRef.current?.focus();
    }
  };

  const onSubmit = (e: FormEvent) => {
    e.preventDefault();
    run(command);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "ArrowUp" && history.length) {
      e.preventDefault();
      const next = cursor === null ? 0 : Math.min(cursor + 1, history.length - 1);
      setCursor(next);
      setCommand(history[next]);
    } else if (e.key === "ArrowDown" && cursor !== null) {
      e.preventDefault();
      const next = cursor - 1;
      setCursor(next < 0 ? null : next);
      setCommand(next < 0 ? "" : history[next]);
    }
  };

  return (
    <div className="tools-terminal">
      <GlassPanel padding="none" className="tools-terminal__panel">
        <div ref={outRef} className="tools-terminal__out selectable" role="log" aria-label="Command output" tabIndex={0}>
          {entries.length === 0 ? (
            <div className="tools-terminal__intro">
              <p>
                Type a command to run it on your phone, then press Enter. Each command runs once and shows what it
                printed. Commands run straight on the phone, so be careful with ones that change or delete things.
              </p>
              <div className="tools-chips" aria-label="Try a command">
                {SUGGESTIONS.map((s) => (
                  <button key={s} type="button" className="tools-chip" onClick={() => run(s)}>
                    {s}
                  </button>
                ))}
              </div>
            </div>
          ) : (
            entries.map((e) => (
              <div key={e.id} className="tools-term-entry">
                <div className="tools-term-entry__cmd">
                  <span aria-hidden="true">$</span> {e.command}
                </div>
                {!e.result && !e.error && <div className="tools-term-entry__wait">Running…</div>}
                {e.error && <pre className="tools-term-entry__err">{e.error}</pre>}
                {e.result && (
                  <>
                    {e.result.stdout && <pre className="tools-term-entry__stdout">{e.result.stdout}</pre>}
                    {e.result.stderr && <pre className="tools-term-entry__err">{e.result.stderr}</pre>}
                    {!e.result.stdout && !e.result.stderr && <div className="tools-term-entry__wait">(no output)</div>}
                    <div className="tools-term-entry__meta tabular">
                      {e.result.exitCode === 0 || e.result.exitCode === null
                        ? "Done"
                        : `Finished with exit code ${e.result.exitCode}`}{" "}
                      · {e.result.durationMs} ms
                    </div>
                  </>
                )}
              </div>
            ))
          )}
        </div>
        <form className="tools-terminal__form" onSubmit={onSubmit}>
          <span className="tools-terminal__prompt" aria-hidden="true">
            $
          </span>
          <input
            ref={inputRef}
            className="tools-terminal__input"
            value={command}
            onChange={(e) => {
              setCommand(e.target.value);
              setCursor(null);
            }}
            onKeyDown={onKeyDown}
            placeholder="adb shell command, e.g. getprop ro.build.version.release"
            aria-label="Shell command"
            spellCheck={false}
            autoComplete="off"
            autoFocus
          />
          <Button type="submit" variant="accent" icon={<CornerDownLeft size={16} />} disabled={!command.trim() || running}>
            Run
          </Button>
          <Button icon={<Eraser size={16} />} onClick={() => setEntries([])} disabled={!entries.length} aria-label="Clear output" />
        </form>
      </GlassPanel>
      {history.length > 0 && (
        <p className="tools-hint">
          Press <kbd>↑</kbd> and <kbd>↓</kbd> for your last {history.length} commands.
        </p>
      )}
    </div>
  );
}
