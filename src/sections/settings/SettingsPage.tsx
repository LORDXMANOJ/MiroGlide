import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import { Check, ChevronRight } from "lucide-react";
import { getVersion } from "@tauri-apps/api/app";
import { Badge, Button, GlassPanel, PageHeader, SegmentedControl, Switch } from "../../components";
import { useNav } from "../../app/router";
import { SETTING_KEYS, useSetting } from "../../lib/settings";
import { isTauri, startupGet, startupSet } from "../../lib/ipc";
import { ACCENTS, useAppearance } from "./appearance";
import "./settings.css";

/** Keys read by the Apps section when it opens phone apps as windows. */
export const WINDOW_KEYS = {
  size: "apps.windowSize",
  density: "apps.density",
} as const;

const SIZES = [
  { value: "small", label: "Small" },
  { value: "medium", label: "Medium" },
  { value: "large", label: "Large" },
];

const DENSITIES = [
  { value: "desktop", label: "Resizable" },
  { value: "phone", label: "Same as phone" },
];

const LICENSES: { name: string; what: string; license: string }[] = [
  { name: "scrcpy", what: "Shows and controls the phone screen", license: "Apache-2.0" },
  { name: "Android platform tools (adb)", what: "Talks to the phone", license: "Apache-2.0" },
  { name: "glisse", what: "Liquid Glass buttons and controls", license: "MIT" },
  { name: "Tauri", what: "App framework", license: "MIT / Apache-2.0" },
  { name: "React", what: "Interface", license: "MIT" },
  { name: "Lucide", what: "Icons", license: "ISC" },
  { name: "ViGEmClient", what: "How to talk to the controller driver", license: "MIT" },
];

function Row({ title, hint, control, id }: { title: string; hint?: ReactNode; control: ReactNode; id?: string }) {
  return (
    <div className="settings-row">
      <div className="settings-row__text">
        <div className="settings-row__title" id={id}>
          {title}
        </div>
        {hint && <div className="settings-row__hint">{hint}</div>}
      </div>
      <div className="settings-row__control">{control}</div>
    </div>
  );
}

function Card({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  return (
    <GlassPanel as="section" className="settings-card" aria-labelledby={id}>
      <h2 id={id} className="settings-card__title">
        {title}
      </h2>
      {children}
    </GlassPanel>
  );
}

function StartupRow() {
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    startupGet()
      .then(setEnabled)
      .catch(() => setEnabled(false));
  }, []);

  const change = async (on: boolean) => {
    setEnabled(on);
    setError(null);
    try {
      await startupSet(on);
    } catch (e) {
      setError(String(e));
      setEnabled(await startupGet().catch(() => !on));
    }
  };

  return (
    <>
      <Row
        title="Start MiroGlide when Windows starts"
        hint="It starts next to the clock, without opening this window. Your phone and its notifications connect by themselves."
        control={
          <Switch
            aria-label="Start MiroGlide when Windows starts"
            checked={enabled ?? false}
            onCheckedChange={change}
            disabled={enabled === null}
          />
        }
      />
      {error && (
        <p className="settings-error" role="alert">
          {error}
        </p>
      )}
    </>
  );
}

const NO_MUTED: Record<string, string> = {};

function NotificationsCard() {
  const [quiet, setQuiet] = useSetting(SETTING_KEYS.doNotDisturb, false);
  const [openChat, setOpenChat] = useSetting(SETTING_KEYS.openChat, false);
  const [muted, setMuted] = useSetting(SETTING_KEYS.mutedApps, NO_MUTED);
  const apps = Object.entries(muted).sort((a, b) => a[1].localeCompare(b[1]));
  return (
    <Card id="settings-notifications" title="Notifications">
      <Row
        title="Do not disturb"
        hint="No pop-ups and no ringing on this PC. Everything still shows in the notifications list."
        control={<Switch aria-label="Do not disturb" checked={quiet} onCheckedChange={setQuiet} />}
      />
      <Row
        title="Open the chat itself (trial)"
        hint="Clicking a message opens that chat, not only the app. Some apps may not allow it."
        control={<Switch aria-label="Open the chat itself" checked={openChat} onCheckedChange={setOpenChat} />}
      />
      {apps.length === 0 ? (
        <p className="settings-note">To mute one app, open Notifications and click the bell beside its name.</p>
      ) : (
        apps.map(([packageName, app]) => (
          <Row
            key={packageName}
            title={app}
            hint="Muted: no pop-ups"
            control={
              <Button
                aria-label={`Unmute ${app}`}
                onClick={() => setMuted(Object.fromEntries(apps.filter(([p]) => p !== packageName)))}
              >
                Unmute
              </Button>
            }
          />
        ))
      )}
    </Card>
  );
}

export function SettingsPage() {
  const { go } = useNav();
  const { accent, setAccent, reduceMotion, setReduceMotion } = useAppearance();
  const [size, setSize] = useSetting<string>(WINDOW_KEYS.size, "medium");
  const [density, setDensity] = useSetting<string>(WINDOW_KEYS.density, "desktop");
  const [version, setVersion] = useState("0.1.0");

  useEffect(() => {
    if (isTauri) getVersion().then(setVersion).catch(() => undefined);
  }, []);

  return (
    <div className="mg-page settings">
      <PageHeader title="Settings" description="Change how MiroGlide looks and starts, and its default behaviour." />

      <div className="settings-grid">
        <Card id="settings-appearance" title="Appearance">
          <div className="settings-row settings-row--stack">
            <div className="settings-row__text">
              <div className="settings-row__title" id="settings-accent-label">
                Accent colour
              </div>
              <div className="settings-row__hint">Marks what is on, selected or new.</div>
            </div>
            <div className="settings-swatches" role="radiogroup" aria-labelledby="settings-accent-label">
              {ACCENTS.map((a) => {
                const selected = a.id === accent;
                return (
                  <button
                    key={a.id}
                    type="button"
                    role="radio"
                    aria-checked={selected}
                    aria-label={a.label}
                    title={a.label}
                    className="settings-swatch"
                    style={{ "--swatch": `rgb(${a.rgb.join(" ")})` } as CSSProperties}
                    onClick={() => setAccent(a.id)}
                  >
                    {selected && <Check size={14} aria-hidden="true" />}
                  </button>
                );
              })}
            </div>
          </div>
          <Row
            title="Reduce motion"
            hint="Turns off animations. MiroGlide also follows the Windows animation setting."
            control={<Switch aria-label="Reduce motion" checked={reduceMotion} onCheckedChange={setReduceMotion} />}
          />
        </Card>

        <Card id="settings-startup" title="Startup">
          <StartupRow />
          <p className="settings-note">
            Closing the window keeps MiroGlide running next to the clock. To stop it, right-click its icon there and choose Quit.
          </p>
        </Card>

        <NotificationsCard />

        <Card id="settings-glide" title="Glide">
          <Row
            title="Glide defaults"
            hint="Choose screen edges, speed and when Glide turns on."
            control={
              <Button onClick={() => go("control", { focus: "glide" })} icon={<ChevronRight size={16} />}>
                Open Glide settings
              </Button>
            }
          />
        </Card>

        <Card id="settings-windows" title="Phone app windows">
          <Row
            title="Window size"
            hint="How big a phone app opens on your PC. Each app remembers its own size after you resize it."
            control={<SegmentedControl items={SIZES} value={size} onValueChange={setSize} aria-label="Window size" />}
          />
          <Row
            title="Layout"
            hint="A few apps that can't be resized, such as Instagram, always open in the shape of your phone. Right-click an app in Apps to choose for that app only."
            control={<SegmentedControl items={DENSITIES} value={density} onValueChange={setDensity} aria-label="Layout" />}
          />
        </Card>

        <Card id="settings-about" title="About">
          <Row title="MiroGlide" hint="Your phone, part of your PC." control={<span className="settings-version tabular">Version {version}</span>} />
          <h3 className="settings-subhead">Built with</h3>
          <ul className="settings-licenses">
            {LICENSES.map((l) => (
              <li key={l.name}>
                <span className="settings-licenses__name">{l.name}</span>
                <span className="settings-licenses__what">{l.what}</span>
                <Badge>{l.license}</Badge>
              </li>
            ))}
          </ul>
        </Card>
      </div>
    </div>
  );
}
