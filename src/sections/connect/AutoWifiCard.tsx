import { useState } from "react";
import { Wifi } from "lucide-react";
import { Badge, Button, GlassPanel, Modal, Switch } from "../../components";
import { usePhone } from "../../lib/phone";
import { autoWifiTurnOff, type Device, type RememberedPhone } from "../../lib/ipc";
import { useAutoWifi } from "./useAutoWifi";

function rowState(phone: RememberedPhone, device: Device | undefined) {
  const wifi = device?.links.some((l) => l.connection === "wifi" && l.state === "online");
  const usb = device?.links.some((l) => l.connection === "usb" && l.state === "online");
  if (wifi && usb) return { label: "Ready: unplug the cable anytime", tone: "green" as const };
  if (wifi) return { label: "Connected over Wi-Fi", tone: "blue" as const };
  if (usb) return { label: "Getting Wi-Fi ready…", tone: "neutral" as const };
  return { label: `Looking for ${phone.name ?? "your phone"} on Wi-Fi…`, tone: "amber" as const };
}

/** "Automatic Wi-Fi": plug in once, then the phone keeps working over Wi-Fi when unplugged. */
export function AutoWifiCard() {
  const { status, setEnabled, refresh } = useAutoWifi();
  const { devices } = usePhone();
  const [confirm, setConfirm] = useState<RememberedPhone | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  const enabled = status?.enabled ?? true;
  const phones = status?.phones ?? [];
  const problems = status?.problems ?? {};
  // Problems for phones that couldn't be remembered yet (e.g. no shared network).
  const loose = Object.entries(problems).filter(([hw]) => !phones.some((p) => p.hardwareSerial === hw));

  const turnOff = async (p: RememberedPhone) => {
    setBusy(true);
    try {
      setMessage(await autoWifiTurnOff(p.hardwareSerial));
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
      setConfirm(null);
      refresh();
    }
  };

  return (
    <GlassPanel as="section" className="connect-card connect-auto" aria-labelledby="connect-auto-title">
      <div className="connect-auto__head">
        <span className="connect-auto__icon" aria-hidden="true">
          <Wifi size={22} />
        </span>
        <div className="connect-auto__text">
          <h2 id="connect-auto-title">Automatic Wi-Fi</h2>
          <p>
            Plug your phone in once. After that it keeps working over Wi-Fi when you unplug the cable, while the phone and
            this PC share a network (your phone's hotspot works too).
          </p>
        </div>
        <Switch aria-label="Automatic Wi-Fi" checked={enabled} onCheckedChange={setEnabled} disabled={!status} />
      </div>

      {!enabled ? (
        <p className="connect-auto__note">Off. Your phone works only with the cable.</p>
      ) : phones.length === 0 && loose.length === 0 ? (
        <p className="connect-auto__note">No phone set up yet. Plug your phone in with a USB cable and it's done for you.</p>
      ) : (
        <ul className="connect-auto__list">
          {phones.map((p) => {
            const device = devices.find((d) => d.hardwareSerial === p.hardwareSerial);
            const st = rowState(p, device);
            const problem = problems[p.hardwareSerial];
            return (
              <li key={p.hardwareSerial} className="connect-auto__row">
                <div className="connect-auto__row-text">
                  <span className="connect-auto__name">{device?.name ?? p.name ?? "Your phone"}</span>
                  {p.address && (
                    <span className="connect-auto__addr">
                      Remembered address <span className="tabular">{p.address.replace(/:5555$/, "")}</span>
                    </span>
                  )}
                  {problem && <span className="connect-auto__problem">{problem}</span>}
                </div>
                <Badge tone={st.tone} dot>
                  {st.label}
                </Badge>
                <Button onClick={() => setConfirm(p)} disabled={busy}>
                  Turn off Wi-Fi access
                </Button>
              </li>
            );
          })}
          {loose.map(([hw, problem]) => (
            <li key={hw} className="connect-auto__row">
              <div className="connect-auto__row-text">
                <span className="connect-auto__name">{devices.find((d) => d.hardwareSerial === hw)?.name ?? "Your phone"}</span>
                <span className="connect-auto__problem">{problem}</span>
              </div>
            </li>
          ))}
        </ul>
      )}
      <p className="connect-auto__message" role="status">
        {message}
      </p>

      <Modal
        open={confirm !== null}
        onClose={() => !busy && setConfirm(null)}
        title="Turn off Wi-Fi access?"
        actions={
          <>
            <Button onClick={() => setConfirm(null)} disabled={busy}>
              Cancel
            </Button>
            <Button variant="primary" onClick={() => confirm && turnOff(confirm)} disabled={busy}>
              {busy ? "Turning off…" : "Turn off"}
            </Button>
          </>
        }
      >
        <p>
          Your phone stops accepting connections over Wi-Fi. If it isn't plugged in, it disconnects now. It's set up
          again the next time you plug it in while Automatic Wi-Fi is on.
        </p>
      </Modal>
    </GlassPanel>
  );
}
