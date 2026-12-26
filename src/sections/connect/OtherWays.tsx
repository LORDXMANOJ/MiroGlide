import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { ChevronDown, KeyRound, Radar, Smartphone, Wifi } from "lucide-react";
import { Button, Input } from "../../components";
import { usePhone } from "../../lib/phone";
import {
  wirelessConnect,
  wirelessDisconnect,
  wirelessForget,
  wirelessPair,
  wirelessSaved,
  wirelessScan,
  type FoundPhone,
  type SavedPhone,
} from "../../lib/ipc";

type Note = { text: string; error?: boolean } | null;

function StatusLine({ note }: { note: Note }) {
  return (
    <p className={`connect-note${note?.error ? " connect-note--error" : ""}`} role="status">
      {note?.text}
    </p>
  );
}

const errText = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : String(e));

function when(ms: number): string {
  if (!ms) return "";
  const days = Math.floor((Date.now() - ms) / 864e5);
  return days <= 0 ? "today" : days === 1 ? "yesterday" : `${days} days ago`;
}

/**
 * Android 11+ "Wireless debugging": pair with a code; connecting follows by itself. The
 * address form opens only when the phone doesn't show up on its own.
 */
function PairAndConnect({ address, setAddress, onConnected }: {
  address: string;
  setAddress: (a: string) => void;
  onConnected: () => void;
}) {
  const ids = { pairAddr: useId(), code: useId(), connAddr: useId() };
  const [code, setCode] = useState("");
  const [connectAddr, setConnectAddr] = useState("");
  const [byHand, setByHand] = useState(false);
  const [busy, setBusy] = useState<"pair" | "connect" | null>(null);
  const [note, setNote] = useState<Note>(null);
  const connectRef = useRef<HTMLInputElement>(null);

  const pair = async (e: FormEvent) => {
    e.preventDefault();
    setBusy("pair");
    setNote({ text: "Pairing and connecting…" });
    try {
      const result = await wirelessPair(address, code);
      setNote({ text: result.message });
      setCode("");
      if (result.connected) {
        onConnected();
        return;
      }
      setByHand(true);
      // Same phone, different port: keep the host so only the port needs typing.
      const host = address.split(":")[0];
      if (host && !connectAddr) setConnectAddr(`${host}:`);
      requestAnimationFrame(() => connectRef.current?.focus());
    } catch (err) {
      setNote({ text: errText(err), error: true });
    } finally {
      setBusy(null);
    }
  };

  const connect = async (e: FormEvent) => {
    e.preventDefault();
    setBusy("connect");
    setNote({ text: "Connecting…" });
    try {
      setNote({ text: await wirelessConnect(connectAddr) });
      onConnected();
    } catch (err) {
      setNote({ text: errText(err), error: true });
    } finally {
      setBusy(null);
    }
  };

  return (
    <section className="connect-way" aria-labelledby="connect-pair-title">
      <h3 id="connect-pair-title" className="connect-way__title">
        <KeyRound size={18} aria-hidden="true" /> Pair with a code <span>(Android 11 and newer)</span>
      </h3>
      <ol className="connect-steps">
        <li>On your phone, open <b>Settings › Developer options › Wireless debugging</b> and turn it on.</li>
        <li>Tap <b>Pair device with pairing code</b>. Type the address and code it shows below.</li>
        <li>Tap <b>Pair</b>. Your phone connects by itself.</li>
      </ol>
      <form className="connect-form" onSubmit={pair}>
        <label htmlFor={ids.pairAddr}>Pairing address</label>
        <Input id={ids.pairAddr} value={address} onValueChange={setAddress} placeholder="192.168.1.20:41011" autoComplete="off" spellCheck={false} />
        <label htmlFor={ids.code}>Pairing code</label>
        <Input
          id={ids.code}
          value={code}
          onValueChange={(v) => setCode(v.replace(/\D/g, "").slice(0, 6))}
          placeholder="6 digits"
          inputMode="numeric"
          autoComplete="one-time-code"
          className="tabular"
        />
        <Button type="submit" variant="accent" disabled={busy !== null || !address.trim() || code.length !== 6}>
          {busy === "pair" ? "Pairing…" : "Pair"}
        </Button>
      </form>
      <details className="connect-byhand" open={byHand} onToggle={(e) => setByHand(e.currentTarget.open)}>
        <summary>Connect with an address instead</summary>
        <form className="connect-form" onSubmit={connect}>
          <label htmlFor={ids.connAddr}>Phone address</label>
          <Input
            ref={connectRef}
            id={ids.connAddr}
            value={connectAddr}
            onValueChange={setConnectAddr}
            placeholder="192.168.1.20:37103"
            autoComplete="off"
            spellCheck={false}
          />
          <Button type="submit" disabled={busy !== null || !connectAddr.trim()}>
            {busy === "connect" ? "Connecting…" : "Connect"}
          </Button>
        </form>
      </details>
      <StatusLine note={note} />
      <p className="connect-hint">
        If this PC uses your phone's hotspot, Wireless debugging can't work. Automatic Wi-Fi above does.
      </p>
    </section>
  );
}

function FindPhones({ onPair, onConnected }: { onPair: (address: string) => void; onConnected: () => void }) {
  const [found, setFound] = useState<FoundPhone[] | null>(null);
  const [scanning, setScanning] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [note, setNote] = useState<Note>(null);

  const scan = async () => {
    setScanning(true);
    setNote({ text: "Looking for phones on this network…" });
    try {
      const list = await wirelessScan();
      setFound(list);
      setNote({ text: list.length ? `Found ${list.length} ${list.length === 1 ? "phone" : "phones"}.` : "No phones found." });
    } catch (err) {
      setNote({ text: errText(err), error: true });
    } finally {
      setScanning(false);
    }
  };

  const connect = async (address: string) => {
    setBusy(address);
    try {
      setNote({ text: await wirelessConnect(address) });
      onConnected();
    } catch (err) {
      setNote({ text: errText(err), error: true });
    } finally {
      setBusy(null);
    }
  };

  return (
    <section className="connect-way" aria-labelledby="connect-find-title">
      <div className="connect-way__row">
        <h3 id="connect-find-title" className="connect-way__title">
          <Radar size={18} aria-hidden="true" /> Find phones on this network
        </h3>
        <Button onClick={scan} disabled={scanning} aria-busy={scanning}>
          {scanning ? "Looking…" : found ? "Look again" : "Look for phones"}
        </Button>
      </div>
      {found && found.length > 0 && (
        <ul className="connect-list">
          {found.map((f) => (
            <li key={f.address} className="connect-list__row">
              <Smartphone size={18} aria-hidden="true" />
              <span className="connect-list__text">
                <span>{f.name ?? "Android phone"}</span>
                <span className="connect-list__sub tabular">{f.address}</span>
              </span>
              {f.kind === "pairing" ? (
                <Button onClick={() => onPair(f.address)}>Pair</Button>
              ) : (
                <Button onClick={() => connect(f.address)} disabled={busy !== null}>
                  {busy === f.address ? "Connecting…" : "Connect"}
                </Button>
              )}
            </li>
          ))}
        </ul>
      )}
      <StatusLine note={note} />
    </section>
  );
}

function SavedPhones({ saved, setSaved }: { saved: SavedPhone[]; setSaved: (s: SavedPhone[]) => void }) {
  const { devices } = usePhone();
  const [busy, setBusy] = useState<string | null>(null);
  const [note, setNote] = useState<Note>(null);
  if (saved.length === 0) return null;

  const linked = (address: string) =>
    devices.some((d) => d.links.some((l) => l.serial === address && l.state === "online"));

  const run = async (address: string, fn: (a: string) => Promise<string>) => {
    setBusy(address);
    try {
      setNote({ text: await fn(address) });
    } catch (err) {
      setNote({ text: errText(err), error: true });
    } finally {
      setBusy(null);
    }
  };

  return (
    <section className="connect-way" aria-labelledby="connect-saved-title">
      <h3 id="connect-saved-title" className="connect-way__title">
        <Wifi size={18} aria-hidden="true" /> Saved phones
      </h3>
      <ul className="connect-list">
        {saved.map((s) => {
          const on = linked(s.address);
          return (
            <li key={s.address} className="connect-list__row">
              <Smartphone size={18} aria-hidden="true" />
              <span className="connect-list__text">
                <span>{s.name ?? "Android phone"}</span>
                <span className="connect-list__sub">
                  <span className="tabular">{s.address}</span>
                  {s.lastConnected ? ` · last used ${when(s.lastConnected)}` : ""}
                </span>
              </span>
              {on ? (
                <Button onClick={() => run(s.address, wirelessDisconnect)} disabled={busy !== null}>
                  Disconnect
                </Button>
              ) : (
                <Button onClick={() => run(s.address, wirelessConnect)} disabled={busy !== null}>
                  {busy === s.address ? "Connecting…" : "Connect"}
                </Button>
              )}
              <Button
                onClick={async () => setSaved(await wirelessForget(s.address))}
                disabled={busy !== null}
                aria-label={`Forget ${s.name ?? s.address}`}
              >
                Forget
              </Button>
            </li>
          );
        })}
      </ul>
      <StatusLine note={note} />
    </section>
  );
}

/** Collapsed "Other ways to connect": pairing code, network scan, saved phones. */
export function OtherWays() {
  const [open, setOpen] = useState(false);
  const [pairAddress, setPairAddress] = useState("");
  const [saved, setSaved] = useState<SavedPhone[]>([]);
  const panelId = useId();

  const loadSaved = () => wirelessSaved().then(setSaved).catch(() => undefined);
  useEffect(() => {
    if (open) loadSaved();
  }, [open]);

  return (
    <section className="connect-other" aria-label="Other ways to connect">
      <button
        type="button"
        className="connect-other__toggle"
        aria-expanded={open}
        aria-controls={panelId}
        onClick={() => setOpen((o) => !o)}
      >
        <span>Other ways to connect</span>
        <ChevronDown size={18} aria-hidden="true" className="connect-other__chev" />
      </button>
      {open && (
        <div id={panelId} className="connect-other__body">
          <PairAndConnect address={pairAddress} setAddress={setPairAddress} onConnected={loadSaved} />
          <FindPhones onPair={setPairAddress} onConnected={loadSaved} />
          <SavedPhones saved={saved} setSaved={setSaved} />
        </div>
      )}
    </section>
  );
}
