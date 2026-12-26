import type { ReactNode } from "react";
import {
  Battery,
  BatteryCharging,
  BatteryFull,
  BatteryLow,
  BatteryMedium,
  Bell,
  HardDrive,
  Music,
  Pause,
  Play,
  SkipBack,
  SkipForward,
  Unplug,
  Usb,
  Volume2,
  VolumeX,
  Wifi,
} from "lucide-react";
import { usePhone } from "../lib/phone";
import { useNotifications } from "../lib/notifications";
import { soundMedia } from "../lib/ipc";
import { useSound } from "../lib/sound";
import { formatBytes, marketedSize, percent } from "../lib/format";
import { CountBadge } from "../components";

export type InfoPanel = "inbox" | "sound";

function Row({ icon, title, detail, children, dim }: { icon: ReactNode; title: ReactNode; detail?: ReactNode; children?: ReactNode; dim?: boolean }) {
  return (
    <span className={["infobar__row", dim && "infobar__row--dim"].filter(Boolean).join(" ")}>
      <span className="infobar__icon">{icon}</span>
      <span className="infobar__text">
        <span className="infobar__title">{title}</span>
        {detail && <span className="infobar__detail">{detail}</span>}
        {children}
      </span>
    </span>
  );
}

function Meter({ value, label }: { value: number; label: string }) {
  return (
    <span className="infobar__meter" role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={value}>
      <span style={{ width: `${value}%` }} />
    </span>
  );
}

/**
 * Right info bar: a slim black strip on the window's right edge with icons only.
 * Hover (or keyboard focus) widens it to show details. Battery, storage and connection
 * come from the phone. The bell and the speaker open the panels beside it.
 */
export function InfoBar({ panel, onToggle }: { panel: InfoPanel | null; onToggle: (panel: InfoPanel) => void }) {
  const { phone, online, status } = usePhone();
  const notifications = useNotifications();
  const sound = useSound();
  const track = sound.playing[0];
  const media = sound.volumes.find((v) => v.id === "media");
  const call = notifications.calls[0];
  const press = (action: "play" | "pause" | "next" | "previous") => void soundMedia(track.id, action).catch(() => undefined);
  const battery = online ? status?.battery : null;
  const storage = online ? status?.storage : null;
  const noPhone = !online;
  const latest = notifications.items[0];

  const BatteryIcon = !battery
    ? Battery
    : battery.charging
      ? BatteryCharging
      : battery.level >= 85
        ? BatteryFull
        : battery.level >= 35
          ? BatteryMedium
          : BatteryLow;

  const batteryState = battery
    ? battery.full
      ? "Full"
      : battery.charging
        ? "Charging"
        : battery.plugged
          ? "Plugged in, not charging"
          : "On battery"
    : null;

  const total = storage ? marketedSize(storage.totalBytes) : 0;
  const usedPct = storage ? percent(storage.usedBytes, total) : 0;

  return (
    <aside className={panel ? "infobar infobar--still" : "infobar"} aria-label="Phone status">
      <Row
        dim={!battery}
        icon={<BatteryIcon aria-hidden="true" className={battery && battery.level < 20 && !battery.plugged ? "is-low" : undefined} />}
        title={battery ? <span className="tabular">{battery.level}%</span> : "Battery"}
        detail={battery ? batteryState : noPhone ? "No phone connected" : "Checking…"}
      >
        {battery && <Meter value={battery.level} label="Battery level" />}
      </Row>

      <button
        type="button"
        className="infobar__button infobar__bell"
        aria-label={notifications.unread ? `Notifications, ${notifications.unread} new` : "Notifications"}
        aria-expanded={panel === "inbox"}
        aria-keyshortcuts="Control+I"
        onClick={() => onToggle("inbox")}
      >
        <Row
        dim={noPhone || !notifications.available}
        icon={
          <span className="infobar__badge-wrap">
            <Bell aria-hidden="true" />
            <CountBadge count={notifications.unread} label="new notifications" />
          </span>
        }
        title="Notifications"
        detail={
          noPhone
            ? "No phone connected"
            : call
              ? `${call.name || "Unknown caller"} ${call.ringing ? "is calling" : "is on the phone"}`
            : ["installing", "needsAccess", "needsApp"].includes(notifications.link)
              ? "Needs a tap on your phone"
              : !notifications.available
                ? "Connecting…"
                : notifications.unread
                  ? `${notifications.unread} new, last from ${latest.title || latest.app}`
                  : "Nothing new"
        }
      />
      </button>

      <Row
        dim={!storage}
        icon={<HardDrive aria-hidden="true" />}
        title="Storage"
        detail={
          storage ? (
            <span className="tabular">
              {formatBytes(storage.usedBytes)} of {formatBytes(total)} used
            </span>
          ) : noPhone ? (
            "No phone connected"
          ) : (
            "Checking…"
          )
        }
      >
        {storage && <Meter value={usedPct} label="Storage used" />}
      </Row>

      <Row
        dim={noPhone}
        icon={noPhone ? <Unplug aria-hidden="true" /> : phone?.connection === "wifi" ? <Wifi aria-hidden="true" /> : <Usb aria-hidden="true" />}
        title={noPhone ? "Not connected" : phone?.connection === "wifi" ? "Wi-Fi" : "USB cable"}
        detail={
          noPhone
            ? phone?.state === "unauthorized"
              ? "Tap Allow on your phone"
              : "Plug in your phone"
            : `${phone?.name ?? "Phone"}${phone && phone.transports.length > 1 ? " · USB and Wi-Fi" : ""}`
        }
      />

      <button
        type="button"
        className="infobar__button infobar__sound"
        aria-label="Sound"
        aria-expanded={panel === "sound"}
        aria-keyshortcuts="Control+M"
        onClick={() => onToggle("sound")}
      >
        <Row
          dim={!sound.available}
          icon={media?.level === 0 ? <VolumeX aria-hidden="true" /> : <Volume2 aria-hidden="true" />}
          title="Sound"
          detail={
            noPhone
              ? "No phone connected"
              : !media
                ? "Connecting…"
                : `Music at ${percent(media.level, media.max)}%${sound.ringer === "normal" ? "" : `, phone on ${sound.ringer}`}`
          }
        />
      </button>

      <Row
        dim={!track}
        icon={<Music aria-hidden="true" />}
        title={track ? track.title || track.app : "Nothing playing"}
        detail={track ? track.artist || track.app : "Play music on your phone"}
      >
        {track && (
          <span className="infobar__media">
            <button type="button" aria-label="Previous track" disabled={!track.canPrevious} onClick={() => press("previous")}>
              <SkipBack aria-hidden="true" />
            </button>
            <button type="button" aria-label={track.playing ? "Pause" : "Play"} onClick={() => press(track.playing ? "pause" : "play")}>
              {track.playing ? <Pause aria-hidden="true" /> : <Play aria-hidden="true" />}
            </button>
            <button type="button" aria-label="Next track" disabled={!track.canNext} onClick={() => press("next")}>
              <SkipForward aria-hidden="true" />
            </button>
          </span>
        )}
      </Row>
    </aside>
  );
}
