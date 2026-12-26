/** PC games with the phone as an Xbox controller (src-tauri/src/xpad). */
import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ExternalLink, Gamepad2, X } from "lucide-react";
import { Badge, Button, GlassPanel, Switch } from "../../components";
import { isTauri } from "../../lib/ipc";

interface Program {
  path: string;
  title: string;
}
interface XpadStatus {
  state: "driverMissing" | "ready" | "connected" | "error";
  message: string;
  enabled: boolean;
  downloadPage: string | null;
  /** The PC game that runs now. */
  game: string | null;
  /** Games the user added. */
  added: Program[];
  /** The last program in front that isn't known as a game. */
  lastProgram: Program | null;
}

const PREVIEW: XpadStatus = {
  state: "driverMissing",
  message: "To be a controller for PC games, your PC needs the free ViGEmBus driver once.",
  enabled: true,
  downloadPage: "https://github.com/nefarius/ViGEmBus/releases",
  game: null,
  added: [{ path: "D:/Games/Example/example.exe", title: "Example" }],
  lastProgram: { path: "D:/Games/Other/other.exe", title: "Other Game" },
};
const ask = (command: string, args?: Record<string, unknown>): Promise<XpadStatus> => (isTauri ? invoke<XpadStatus>(command, args) : Promise.resolve(PREVIEW));

const SIGN = {
  driverMissing: ["Driver missing", "amber"],
  ready: ["Ready", "neutral"],
  connected: ["Playing", "blue"],
  error: ["Problem", "amber"],
} as const;

export function PcGames({ onError }: { onError: (text: string) => void }) {
  const [status, setStatus] = useState<XpadStatus | null>(null);
  const run = useCallback(
    (command: string, args?: Record<string, unknown>) =>
      ask(command, args)
        .then((s) => s && setStatus(s))
        .catch((e) => onError(String(e).replace(/^Error:\s*/, ""))),
    [onError],
  );
  useEffect(() => {
    void run("xpad_status");
    if (!isTauri) return;
    const stop = listen("xpad://changed", () => void run("xpad_status"));
    return () => void stop.then((f) => f());
  }, [run]);

  if (!status) return null;
  const [sign, tone] = SIGN[status.state];
  const { lastProgram } = status;
  return (
    <GlassPanel as="section" className="games-pc" aria-labelledby="games-pc-title">
      <span className={status.state === "connected" ? "mg-icon mg-icon--on" : "mg-icon"} aria-hidden="true">
        <Gamepad2 />
      </span>
      <div className="games-pc__text">
        <h2 id="games-pc-title">
          PC games with your phone {status.enabled && <Badge tone={tone}>{sign}</Badge>}
        </h2>
        <p role="status">{status.enabled ? status.message : "Your phone becomes an Xbox controller when a PC game starts."}</p>
        {status.enabled && (
          <>
            <p className="games-pc__note">Some online games with anti-cheat don't allow virtual controllers.</p>
            <div className="games-pc__row">
              {status.downloadPage && (
                <Button icon={<ExternalLink size={16} />} onClick={() => void run("xpad_open_download_page")}>
                  Open the driver's page
                </Button>
              )}
              {lastProgram && !status.game && <Button onClick={() => void run("xpad_games_add", { path: lastProgram.path })}>{lastProgram.title} is a game</Button>}
              {status.added.map((p) => (
                <span key={p.path} className="games-pc__added" title={p.path}>
                  {p.title}
                  <button type="button" aria-label={`${p.title} is not a game`} onClick={() => void run("xpad_games_remove", { path: p.path })}>
                    <X size={14} aria-hidden="true" />
                  </button>
                </span>
              ))}
            </div>
          </>
        )}
      </div>
      <Switch aria-label="Phone as controller for PC games" checked={status.enabled} onCheckedChange={(enabled) => void run("xpad_set_enabled", { enabled })} />
    </GlassPanel>
  );
}
