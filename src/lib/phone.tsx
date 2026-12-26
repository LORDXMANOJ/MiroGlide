/**
 * Phone connection state shared by the whole app (Home, info bar, sections).
 *
 *   const { phone, online, status, devices } = usePhone();
 *
 * Polls `list_devices` every 2.5 s and `phone_status` every 10 s for the active phone.
 * Polling pauses while the window is hidden.
 */
import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { adbInfo, listDevices, phoneStatus, type AdbInfo, type Device, type PhoneStatus } from "./ipc";

const DEVICE_POLL_MS = 2500;
const STATUS_POLL_MS = 10000;

interface PhoneContextValue {
  /** First call finished (avoids flashing the "no phone" screen at start). */
  loaded: boolean;
  adb: AdbInfo | null;
  devices: Device[];
  /** The phone the app works with: first online phone, else first listed. */
  phone: Device | null;
  /** True when `phone` is online and ready. */
  online: boolean;
  status: PhoneStatus | null;
  error: string | null;
}

const PhoneContext = createContext<PhoneContextValue | null>(null);

function useVisible(): boolean {
  const [visible, setVisible] = useState(() => document.visibilityState !== "hidden");
  useEffect(() => {
    const on = () => setVisible(document.visibilityState !== "hidden");
    document.addEventListener("visibilitychange", on);
    return () => document.removeEventListener("visibilitychange", on);
  }, []);
  return visible;
}

export function PhoneProvider({ children }: { children: ReactNode }) {
  const visible = useVisible();
  const [loaded, setLoaded] = useState(false);
  const [adb, setAdb] = useState<AdbInfo | null>(null);
  const [devices, setDevices] = useState<Device[]>([]);
  const [status, setStatus] = useState<PhoneStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    adbInfo().then(setAdb).catch(() => setAdb({ found: false, path: null }));
  }, []);

  // Device list
  useEffect(() => {
    if (!visible) return;
    let alive = true;
    let busy = false; // one adb call at a time per poller
    const tick = async () => {
      if (busy) return;
      busy = true;
      try {
        const list = await listDevices();
        if (!alive) return;
        setDevices((prev) => (JSON.stringify(prev) === JSON.stringify(list) ? prev : list));
        setError(null);
      } catch (e) {
        if (alive) setError(String(e));
      } finally {
        busy = false;
        if (alive) setLoaded(true);
      }
    };
    tick();
    const id = window.setInterval(tick, DEVICE_POLL_MS);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [visible]);

  const phone = useMemo(() => devices.find((d) => d.state === "online") ?? devices[0] ?? null, [devices]);
  const online = phone?.state === "online";
  const serial = online ? phone.serial : null;

  // Battery / storage for the active phone
  useEffect(() => {
    if (!serial || !visible) {
      if (!serial) setStatus(null);
      return;
    }
    let alive = true;
    const tick = () =>
      phoneStatus(serial)
        .then((s) => alive && setStatus(s))
        .catch(() => undefined);
    tick();
    const id = window.setInterval(tick, STATUS_POLL_MS);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [serial, visible]);

  const value = useMemo(
    () => ({ loaded, adb, devices, phone, online, status: status?.serial === serial ? status : null, error }),
    [loaded, adb, devices, phone, online, status, serial, error],
  );
  return <PhoneContext.Provider value={value}>{children}</PhoneContext.Provider>;
}

export function usePhone(): PhoneContextValue {
  const ctx = useContext(PhoneContext);
  if (!ctx) throw new Error("usePhone must be used inside <PhoneProvider>");
  return ctx;
}
