import { useState } from "react";
import { Camera, ClipboardCopy, LayoutDashboard, LayoutGrid, MousePointer2, ScreenShare } from "lucide-react";
import { Button, GlassPanel, SwitchRow } from "../../components";
import { useNav } from "../../app/router";
import { usePhone } from "../../lib/phone";
import { deskOpen, isTauri, type Device, type PhoneStatus } from "../../lib/ipc";
import { formatBytes, marketedSize } from "../../lib/format";
import { Inbox } from "../../shell/Inbox";
import { DeskMap } from "./DeskMap";
import { NoPhone } from "./NoPhone";
import { GlidePopup } from "./FirstRunPopups";
import { WirelessFirstRun, WirelessRow } from "../connect/WirelessHome";
import { control as controller, describeEdges, useControl, type ControlState } from "../control/controller";
import { ControlPopups } from "../control/ControlPopups";
import "./home.css";

function Hero({ phone, status }: { phone: Device; status: PhoneStatus | null }) {
  const { go } = useNav();
  const c = useControl();
  const battery = status?.battery;
  const storage = status?.storage;
  const viaWifi = phone.connection === "wifi";
  const link = phone.transports.length > 1 ? "Connected by USB, Wi-Fi ready" : viaWifi ? "Connected over Wi-Fi" : "Connected by USB";

  return (
    <section className="hero" aria-label="Your phone">
      <DeskMap edges={c.prefs.edges} on={c.prefs.enabled} captured={c.status.captured} battery={battery?.level ?? null} />
      <div className="hero__info">
        <p className="hero__link">{link}</p>
        <h1 className="hero__name">{phone.name}</h1>
        <p className="hero__facts tabular">
          {battery ? `${battery.level}%${battery.charging ? ", charging" : " battery"}` : "Checking battery…"}
          {storage && <span>{`${formatBytes(Math.max(0, marketedSize(storage.totalBytes) - storage.usedBytes))} free`}</span>}
        </p>
        <div className="hero__actions">
          <Button
            variant="primary"
            icon={<ScreenShare />}
            disabled={c.mirrorBusy}
            onClick={() => void (c.mirror.running ? controller.stopMirror() : controller.startMirror(phone.name))}
          >
            {c.mirror.running ? "Stop mirroring" : "Mirror screen"}
          </Button>
          <Button icon={<LayoutDashboard />} onClick={() => void deskOpen()}>
            Open desktop
          </Button>
          <Button icon={<LayoutGrid />} onClick={() => go("apps")}>
            Open an app
          </Button>
          <Button icon={<Camera />} onClick={() => go("files", { tab: "captures", action: "screenshot" })}>
            Screenshot
          </Button>
        </div>
        {c.mirrorError && (
          <p className="hero__error" role="alert">
            {c.mirrorError}
          </p>
        )}
      </div>
    </section>
  );
}

function glideLine(c: ControlState): string {
  if (!c.prefs.enabled) return "Off";
  if (c.status.captured) return "Your mouse is on your phone";
  return `Push the mouse off the ${describeEdges(c.prefs.edges)}`;
}

function Dashboard({ phone, status }: { phone: Device; status: PhoneStatus | null }) {
  const c = useControl();
  return (
    <div className="home">
      <Hero phone={phone} status={status} />
      <div className="home__cols">
        <GlassPanel as="section" className="home__inbox" aria-labelledby="home-inbox-title">
          <Inbox titleId="home-inbox-title" />
        </GlassPanel>
        <GlassPanel as="section" className="home__switches" aria-labelledby="home-switches-title">
          <h2 id="home-switches-title">Works on its own</h2>
          <SwitchRow
            icon={<MousePointer2 />}
            title="Glide"
            status={glideLine(c)}
            checked={c.prefs.enabled}
            onCheckedChange={(v) => controller.setPrefs({ enabled: v })}
          />
          <WirelessRow phone={phone} />
          <SwitchRow
            icon={<ClipboardCopy />}
            title="Clipboard"
            status={!c.prefs.syncClipboard ? "Off" : c.status.running ? "Copy on one, paste on the other" : "Works while Glide is on"}
            checked={c.prefs.syncClipboard}
            onCheckedChange={(v) => controller.setPrefs({ syncClipboard: v })}
          />
        </GlassPanel>
      </div>
    </div>
  );
}

/** Browser preview only: `?popup=glide` or `?popup=wireless` shows a first-run pop-up. */
function usePreviewPopup() {
  const initial = !isTauri ? new URLSearchParams(window.location.search).get("popup") : null;
  return useState<string | null>(initial);
}

/** Home: the dashboard when a phone is ready, otherwise the how-to-connect screen. */
export function HomePage() {
  const { loaded, phone, online, status } = usePhone();
  const { go } = useNav();
  const [popup, setPopup] = usePreviewPopup();

  let body;
  if (!loaded) body = <div className="home__loading" aria-busy="true" aria-label="Looking for your phone" />;
  else if (phone && online) body = <Dashboard phone={phone} status={status} />;
  else body = <NoPhone />;

  return (
    <>
      {body}
      {/* Real first-run pop-ups (phone setup, "Glide is on"): Control section. */}
      <ControlPopups />
      <GlidePopup
        open={popup === "glide"}
        onDone={() => setPopup(null)}
        onChangeSettings={() => {
          setPopup(null);
          go("control", { focus: "glide" });
        }}
      />
      <WirelessFirstRun preview={popup === "wireless"} onPreviewClose={() => setPopup(null)} blocked={popup === "glide"} />
    </>
  );
}
