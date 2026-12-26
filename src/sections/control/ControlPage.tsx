import { useEffect, useRef, type ReactNode } from "react";
import { ChevronDown, ClipboardCopy, Gamepad2, MonitorSmartphone, MousePointer2, ScreenShare, Square, Undo2 } from "lucide-react";
import { Badge, Button, GlassPanel, PageHeader, SegmentedControl, Slider, Switch } from "../../components";
import { useNav } from "../../app/router";
import { usePhone } from "../../lib/phone";
import type { GlideEdge, MirrorOptions } from "../../lib/ipc";
import {
  control,
  describeEdges,
  DWELL_RANGE,
  GLIDE_EDGES,
  SPEED_RANGE,
  useControl,
  type ControlState,
} from "./controller";
import { ControlPopups } from "./ControlPopups";
import "./control.css";

// ---------- shared bits ----------

function Advanced({ children, label = "Advanced" }: { children: ReactNode; label?: string }) {
  return (
    <details className="control-advanced">
      <summary>
        <ChevronDown size={16} aria-hidden="true" className="control-advanced__chevron" />
        {label}
      </summary>
      <div className="control-advanced__body">{children}</div>
    </details>
  );
}

function Field({ label, value, children }: { label: string; value?: ReactNode; children: ReactNode }) {
  return (
    <div className="control-field">
      <div className="control-field__label">
        <span>{label}</span>
        {value !== undefined && <span className="control-field__value tabular">{value}</span>}
      </div>
      {children}
    </div>
  );
}

function ToggleRow({ label, hint, checked, onChange }: { label: string; hint?: string; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <div className="control-toggle">
      <div>
        <p className="control-toggle__label">{label}</p>
        {hint && <p className="control-toggle__hint">{hint}</p>}
      </div>
      <Switch aria-label={label} checked={checked} onCheckedChange={onChange} />
    </div>
  );
}

function CardHead({
  icon,
  on,
  title,
  status,
  tone,
  control: right,
}: {
  icon: ReactNode;
  /** The feature is on: its icon lights up. */
  on?: boolean;
  title: string;
  status: ReactNode;
  tone?: "ok" | "warn" | "error";
  control?: ReactNode;
}) {
  return (
    <div className="control-head">
      <span className={`mg-icon${on ? " mg-icon--on" : ""}`} aria-hidden="true">
        {icon}
      </span>
      <div className="control-head__text">
        <h2>{title}</h2>
        <p className={`control-status${tone ? ` control-status--${tone}` : ""}`} role="status">
          {status}
        </p>
      </div>
      {right}
    </div>
  );
}

// ---------- Glide ----------

function glideStatusLine(c: ControlState, hasPhone: boolean): { text: string; tone?: "ok" | "warn" | "error" } {
  const where = describeEdges(c.prefs.edges);
  if (!c.prefs.enabled) return { text: "Off. Turn it on to use your phone with this PC's mouse and keyboard." };
  if (!hasPhone) return { text: "On. Starts by itself when your phone connects." };
  if (c.setup.kind === "installing") return { text: "Setting up your phone…", tone: "warn" };
  if (c.setup.kind === "tapAllow") return { text: "Tap Allow on your phone.", tone: "warn" };
  if (c.status.running && !c.status.phoneAlive) return { text: "Lost your phone for a moment. Reconnecting…", tone: "warn" };
  if (c.status.running && c.status.captured) return { text: "Your mouse and keyboard are on your phone now.", tone: "ok" };
  if (c.status.running) return { text: `On. Push your mouse off the ${where} of the screen.`, tone: "ok" };
  if (c.error) return { text: c.error, tone: "error" };
  return { text: "Starting…" };
}

const EDGE_LABEL: Record<GlideEdge, string> = { Top: "Top", Left: "Left", Right: "Right", Bottom: "Bottom" };

function EdgePicker({ edges }: { edges: GlideEdge[] }) {
  return (
    <div className="edge-picker" role="group" aria-label="Screen edges that lead to your phone">
      {GLIDE_EDGES.map((e) => {
        const on = edges.includes(e);
        const last = on && edges.length === 1;
        return (
          <button
            key={e}
            type="button"
            className={`edge-picker__edge edge-picker__edge--${e.toLowerCase()}`}
            aria-pressed={on}
            aria-label={`${EDGE_LABEL[e]} edge`}
            title={last ? "At least one edge stays on" : undefined}
            onClick={() => control.toggleEdge(e)}
          >
            <span className="edge-picker__bar" aria-hidden="true" />
            <span className="edge-picker__label" aria-hidden="true">
              {on ? "Phone" : EDGE_LABEL[e]}
            </span>
          </button>
        );
      })}
      <div className="edge-picker__screen" aria-hidden="true">
        <MonitorSmartphone size={22} />
        <span>This PC</span>
      </div>
    </div>
  );
}

function GlideCard({ c, hasPhone }: { c: ControlState; hasPhone: boolean }) {
  const line = glideStatusLine(c, hasPhone);
  const { prefs } = c;
  return (
    <GlassPanel as="section" className="control-card control-card--glide" id="control-glide" aria-label="Glide" tabIndex={-1}>
      <CardHead
        icon={<MousePointer2 />}
        on={prefs.enabled}
        title="Glide"
        status={line.text}
        tone={line.tone}
        control={
          <Switch aria-label="Glide" checked={prefs.enabled} onCheckedChange={(v) => control.setPrefs({ enabled: v })} />
        }
      />
      <div className="control-glide">
        <div className="control-glide__picker">
          <EdgePicker edges={prefs.edges} />
          <p className="control-hint">Click an edge to turn it on or off. Your phone is past every edge marked Phone.</p>
        </div>
        <div className="control-glide__side">
          <p className="control-escape">
            Mouse stuck? Press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Esc</kbd>.
          </p>
          {c.status.captured && (
            <Button icon={<Undo2 />} onClick={() => void control.release()}>
              Take mouse back
            </Button>
          )}
          {c.setup.kind === "failed" && (
            <div className="control-note" role="alert">
              <p>{c.setup.message}</p>
              <Button onClick={() => control.retrySetup()}>Try again</Button>
            </div>
          )}
          {c.status.running && c.status.cursorMode === "android-pointer" && c.setup.kind !== "tapAllow" && (
            <p className="control-hint">Using Android&rsquo;s own pointer. Glide&rsquo;s cursor appears once the phone app is set up.</p>
          )}
          <Advanced>
            <Field label="Pointer speed" value={`${prefs.speed.toFixed(1)}×`}>
              <Slider
                aria-label="Pointer speed"
                min={SPEED_RANGE.min}
                max={SPEED_RANGE.max}
                step={SPEED_RANGE.step}
                value={prefs.speed}
                onValueChange={(v) => control.setPrefs({ speed: Math.round(v * 10) / 10 })}
              />
            </Field>
            <Field label="Push time" value={prefs.dwellMs === 0 ? "None" : `${prefs.dwellMs} ms`}>
              <Slider
                aria-label="Push time: how long to push against the edge"
                min={DWELL_RANGE.min}
                max={DWELL_RANGE.max}
                step={DWELL_RANGE.step}
                value={prefs.dwellMs}
                onValueChange={(v) => control.setPrefs({ dwellMs: v })}
              />
            </Field>
            <p className="control-hint">Push time is how long you push against the edge before the mouse moves to your phone.</p>
          </Advanced>
        </div>
      </div>
    </GlassPanel>
  );
}

// ---------- Clipboard + Game controller ----------

function ClipboardCard({ c }: { c: ControlState }) {
  const on = c.prefs.syncClipboard;
  const status = !on
    ? "Off."
    : c.status.running
      ? "On. Copy on one, paste on the other."
      : "On. Works while Glide is on.";
  return (
    <GlassPanel as="section" className="control-card" aria-label="Clipboard">
      <CardHead
        icon={<ClipboardCopy />}
        on={on}
        title="Clipboard"
        status={status}
        tone={on && c.status.running ? "ok" : undefined}
        control={<Switch aria-label="Clipboard sync" checked={on} onCheckedChange={(v) => control.setPrefs({ syncClipboard: v })} />}
      />
    </GlassPanel>
  );
}

function GamepadCard() {
  return (
    <GlassPanel as="section" className="control-card control-card--quiet" aria-label="Game controller">
      <CardHead
        icon={<Gamepad2 />}
        title="Game controller"
        status="Use your phone as a game controller for PC games."
        control={<Badge tone="neutral">Coming soon</Badge>}
      />
    </GlassPanel>
  );
}

// ---------- Mirror screen ----------

const CODECS = [
  { value: "h264", label: "H.264" },
  { value: "h265", label: "H.265" },
  { value: "av1", label: "AV1" },
];
const FPS = [30, 60, 90, 120].map((v) => ({ value: String(v), label: String(v) }));
const SIZES = [
  { value: "0", label: "Full" },
  { value: "1920", label: "1920" },
  { value: "1280", label: "1280" },
];

function MirrorCard({ c, hasPhone, phoneName }: { c: ControlState; hasPhone: boolean; phoneName: string }) {
  const o = c.mirrorOptions;
  const set = (p: Partial<MirrorOptions>) => control.setMirrorOptions(p);
  const running = c.mirror.running;
  const status = running
    ? "Your phone's screen is showing in its own window."
    : c.mirrorError
      ? c.mirrorError
      : c.mirror.error
        ? `The window closed: ${c.mirror.error}`
        : hasPhone
          ? "Show your phone's screen in a window, with sound."
          : "Connect your phone to show its screen.";
  return (
    <GlassPanel as="section" className="control-card control-card--mirror" aria-label="Mirror screen">
      <CardHead
        icon={<ScreenShare />}
        on={running}
        title="Mirror screen"
        status={status}
        tone={running ? "ok" : c.mirrorError || c.mirror.error ? "error" : undefined}
      />
      <div className="control-mirror__actions">
        {running ? (
          <Button size="lg" icon={<Square />} onClick={() => void control.stopMirror()} disabled={c.mirrorBusy}>
            Stop mirroring
          </Button>
        ) : (
          <Button
            variant="primary"
            size="lg"
            icon={<ScreenShare />}
            onClick={() => void control.startMirror(phoneName)}
            disabled={!hasPhone || c.mirrorBusy}
          >
            {c.mirrorBusy ? "Opening…" : "Mirror screen"}
          </Button>
        )}
      </div>
      <Advanced label="Picture and sound">
        <p className="control-hint">Changes apply the next time you start mirroring.</p>
        <Field label="Video format">
          <SegmentedControl aria-label="Video format" items={CODECS} value={o.codec} onValueChange={(v) => set({ codec: v as MirrorOptions["codec"] })} />
        </Field>
        <Field label="Quality" value={`${o.bitRateMbps} Mbps`}>
          <Slider aria-label="Video quality in megabits per second" min={2} max={32} step={1} value={o.bitRateMbps} onValueChange={(v) => set({ bitRateMbps: v })} />
        </Field>
        <Field label="Frames per second">
          <SegmentedControl aria-label="Frames per second" items={FPS} value={String(o.maxFps)} onValueChange={(v) => set({ maxFps: Number(v) })} />
        </Field>
        <Field label="Size (longest side)">
          <SegmentedControl aria-label="Size" items={SIZES} value={String(o.maxSize)} onValueChange={(v) => set({ maxSize: Number(v) })} />
        </Field>
        <ToggleRow label="Sound" hint="Play your phone's sound on this PC (Android 11 and later)." checked={o.audio} onChange={(v) => set({ audio: v })} />
        <ToggleRow label="Keep phone awake" hint="While plugged in." checked={o.stayAwake} onChange={(v) => set({ stayAwake: v })} />
        <ToggleRow label="Turn phone screen off" hint="The window keeps showing it." checked={o.turnScreenOff} onChange={(v) => set({ turnScreenOff: v })} />
      </Advanced>
    </GlassPanel>
  );
}

// ---------- Page ----------

export function ControlPage() {
  const c = useControl();
  const { phone, online } = usePhone();
  const { params } = useNav();
  const hasPhone = Boolean(phone && online && c.serial);
  const focused = useRef(false);

  useEffect(() => control.watch(), []);

  // go("control", { focus: "glide" }) from the Glide pop-up or the Home tile.
  useEffect(() => {
    if (params.focus !== "glide" || focused.current) return;
    focused.current = true;
    const el = document.getElementById("control-glide");
    el?.scrollIntoView({ block: "start" });
    el?.focus({ preventScroll: true });
  }, [params.focus]);

  return (
    <div className="mg-page control">
      <PageHeader title="Control" description="Use your phone with this PC's mouse and keyboard, and show its screen." />
      <GlideCard c={c} hasPhone={hasPhone} />
      <div className="control-row">
        <MirrorCard c={c} hasPhone={hasPhone} phoneName={phone?.name ?? "Your phone"} />
        <div className="control-stack">
          <ClipboardCard c={c} />
          <GamepadCard />
        </div>
      </div>
      <ControlPopups />
    </div>
  );
}
