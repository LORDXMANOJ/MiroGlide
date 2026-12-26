import { Cable, Smartphone, Star, Wifi } from "lucide-react";
import { Badge, Button, EmptyState, GlassPanel } from "../../components";
import { useNav } from "../../app/router";
import { usePhone } from "../../lib/phone";
import { useSetting } from "../../lib/settings";
import type { Device, DeviceLink } from "../../lib/ipc";

/** Hardware serial of the phone chosen as "main phone" (read by `list_devices` in Rust). */
export const MAIN_PHONE_KEY = "connect.mainPhone";

function phoneState(d: Device): { label: string; tone: "green" | "blue" | "amber" | "red" | "neutral" } {
  switch (d.state) {
    case "online":
      return d.connection === "wifi"
        ? { label: "Connected over Wi-Fi", tone: "blue" }
        : { label: "Connected by USB", tone: "green" };
    case "unauthorized":
      return { label: "Tap Allow on your phone", tone: "amber" };
    case "offline":
      return { label: d.connection === "wifi" ? "Can't reach it over Wi-Fi" : "Not answering", tone: "red" };
    default:
      return { label: "Starting up…", tone: "neutral" };
  }
}

function LinkChip({ link }: { link: DeviceLink }) {
  const usb = link.connection === "usb";
  const on = link.state === "online";
  const label = usb ? "USB cable" : "Wi-Fi";
  const state = on ? "working" : link.state === "unauthorized" ? "waiting for Allow" : "not answering";
  return (
    <li
      className={`connect-link connect-link--${usb ? "usb" : "wifi"}${on ? "" : " connect-link--off"}`}
      title={usb ? undefined : link.serial}
    >
      {usb ? <Cable size={14} aria-hidden="true" /> : <Wifi size={14} aria-hidden="true" />}
      <span>{label}</span>
      <span className="visually-hidden">, {state}</span>
    </li>
  );
}

function PhoneRow({ device, isMain, canChoose, onMakeMain }: {
  device: Device;
  isMain: boolean;
  canChoose: boolean;
  onMakeMain: () => void;
}) {
  const st = phoneState(device);
  const model = device.model && device.model !== device.name ? device.model : null;
  const sub = [device.manufacturer, model].filter(Boolean).join(" · ");
  return (
    <li className="connect-phone">
      <span className="connect-phone__icon" aria-hidden="true">
        <Smartphone size={20} />
      </span>
      <div className="connect-phone__text">
        <div className="connect-phone__title">
          <h3>{device.name}</h3>
          {isMain && (
            <Badge tone="neutral" icon={<Star />}>
              Main phone
            </Badge>
          )}
        </div>
        {sub && <p className="connect-phone__model">{sub}</p>}
        <ul className="connect-links" aria-label="Connections">
          {device.links.map((l) => (
            <LinkChip key={l.serial} link={l} />
          ))}
        </ul>
      </div>
      <div className="connect-phone__side">
        <Badge tone={st.tone} dot>
          {st.label}
        </Badge>
        {canChoose && !isMain && device.hardwareSerial && (
          <Button onClick={onMakeMain}>Make this the main phone</Button>
        )}
      </div>
    </li>
  );
}

/** Every phone the PC can see, one entry per phone (cable and Wi-Fi together). */
export function PhoneList() {
  const { loaded, devices, phone } = usePhone();
  const { go } = useNav();
  const [main, setMain] = useSetting<string | null>(MAIN_PHONE_KEY, null);
  const several = devices.length > 1;
  const mainSerial = main ?? (several ? phone?.hardwareSerial ?? null : null);

  return (
    <GlassPanel as="section" className="connect-card" aria-labelledby="connect-phones-title">
      <header className="connect-card__head">
        <h2 id="connect-phones-title">Your phones</h2>
      </header>
      {!loaded ? (
        <div className="connect-phones__loading" aria-busy="true" aria-label="Looking for phones" />
      ) : devices.length === 0 ? (
        <EmptyState
          icon={<Smartphone />}
          title="No phone yet"
          description="Plug your phone into this PC with a USB cable and tap Allow on your phone."
          action={<Button onClick={() => go("home")}>Show me how</Button>}
        />
      ) : (
        <ul className="connect-phones">
          {devices.map((d) => (
            <PhoneRow
              key={d.hardwareSerial ?? d.serial}
              device={d}
              isMain={several && d.hardwareSerial !== null && d.hardwareSerial === mainSerial}
              canChoose={several}
              onMakeMain={() => setMain(d.hardwareSerial)}
            />
          ))}
        </ul>
      )}
    </GlassPanel>
  );
}
