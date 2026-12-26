/**
 * Connect's pieces on Home: the "Wireless" switch and the first-run "Wireless is ready"
 * pop-up. Both drive Automatic Wi-Fi (see AutoWifiCard / src-tauri/src/wireless/auto.rs).
 */
import { useEffect, useState } from "react";
import { Wifi } from "lucide-react";
import { SwitchRow } from "../../components";
import { usePhone } from "../../lib/phone";
import { SETTING_KEYS, useSetting, useSettings } from "../../lib/settings";
import type { Device } from "../../lib/ipc";
import { WirelessPopup } from "../home/FirstRunPopups";
import { useAutoWifi } from "./useAutoWifi";

const hasLink = (d: Device | null, kind: "usb" | "wifi") =>
  !!d?.links?.some((l) => l.connection === kind && l.state === "online");

/** Home row: the switch turns Automatic Wi-Fi on/off; the status line says where it stands. */
export function WirelessRow({ phone }: { phone: Device }) {
  const { status, setEnabled } = useAutoWifi();
  const enabled = status?.enabled ?? true;
  const usb = hasLink(phone, "usb");
  const wifi = hasLink(phone, "wifi");
  const problem = phone.hardwareSerial ? status?.problems[phone.hardwareSerial] : undefined;

  let line: string;
  if (!enabled) line = wifi ? "Off · connected over Wi-Fi for now" : "Off";
  else if (wifi && usb) line = "Ready: unplug the cable anytime";
  else if (wifi) line = "Connected over Wi-Fi";
  else if (problem) line = usb ? "Waiting for a shared network" : "Not reachable: see Connect";
  else line = "Getting ready…";

  return (
    <SwitchRow
      icon={<Wifi />}
      title="Wireless"
      checked={enabled}
      onCheckedChange={setEnabled}
      disabled={!status}
      status={line}
    />
  );
}

/**
 * First-run "Wireless is ready" pop-up (step 2 of 2). Opens once, after the Glide pop-up
 * was seen, while a phone is plugged in by USB. "Turn on" keeps Automatic Wi-Fi on and
 * prepares the phone now; "Skip" turns it off (the Home tile turns it back on).
 *
 * `preview` / `onPreviewClose`: browser preview (`?popup=wireless`) only.
 */
export function WirelessFirstRun({
  preview,
  onPreviewClose,
  blocked,
}: {
  preview?: boolean;
  onPreviewClose?: () => void;
  /** Another pop-up is open: wait. */
  blocked?: boolean;
}) {
  const { ready } = useSettings();
  const { phone, online } = usePhone();
  const { setEnabled } = useAutoWifi();
  const [glideSeen] = useSetting(SETTING_KEYS.glidePopupSeen, false);
  const [seen, setSeen] = useSetting(SETTING_KEYS.wirelessPopupSeen, false);
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);

  const due = ready && !seen && glideSeen && !blocked && online && hasLink(phone, "usb");
  useEffect(() => {
    if (!due) return;
    setOpen(true);
    setSeen(true); // shown once, remembered
  }, [due, setSeen]);

  const close = () => {
    setOpen(false);
    onPreviewClose?.();
  };

  return (
    <WirelessPopup
      open={open || !!preview}
      busy={busy}
      onSkip={() => {
        if (!preview) setEnabled(false);
        close();
      }}
      onTurnOn={async () => {
        setBusy(true);
        if (!preview) await setEnabled(true);
        setBusy(false);
        close();
      }}
    />
  );
}
