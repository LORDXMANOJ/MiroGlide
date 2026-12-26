import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Lock, MonitorOff, Power, RotateCcw, Sun, Volume1, Volume2, VolumeX, Wrench } from "lucide-react";
import { Badge, Button, GlassPanel, Modal, Switch } from "../../components";
import {
  toolsControlState,
  toolsPhoneAction,
  toolsSetToggle,
  type ControlState,
  type PhoneAction,
  type PhoneToggleId,
} from "../../lib/ipc";
import { useSound } from "../../lib/sound";
import { VolumeSliders } from "../../shell/SoundPanel";

const TOGGLES: { id: PhoneToggleId; label: string; hint: string }[] = [
  { id: "autoRotate", label: "Auto-rotate", hint: "Turn the screen when you turn the phone" },
  { id: "autoBrightness", label: "Auto brightness", hint: "Adjust brightness to the room" },
  { id: "stayAwake", label: "Stay awake while charging", hint: "Screen never sleeps while plugged in" },
  { id: "showTouches", label: "Show taps", hint: "Draw a dot where the screen is touched" },
  { id: "pointerLocation", label: "Pointer location", hint: "Show touch coordinates at the top" },
];

interface Risky {
  action: PhoneAction;
  title: string;
  body: string;
  confirm: string;
}

const RESTARTS: (Risky & { label: string; icon: ReactNode })[] = [
  {
    action: "restart",
    label: "Restart phone",
    icon: <RotateCcw size={16} />,
    title: "Restart your phone?",
    body: "The phone turns off and on again. It disconnects from MiroGlide for about a minute.",
    confirm: "Restart",
  },
  {
    action: "powerMenu",
    label: "Show power menu",
    icon: <Power size={16} />,
    title: "Show the power menu on your phone?",
    body: "Opens the phone's power menu (power off, restart). Choose an option on the phone.",
    confirm: "Show menu",
  },
  {
    action: "restartRecovery",
    label: "Restart to recovery",
    icon: <Wrench size={16} />,
    title: "Restart into recovery mode?",
    body: "Recovery mode is for repairs and resets. The phone will not start normally until you choose Reboot on it. Only do this if you know you need it.",
    confirm: "Restart to recovery",
  },
  {
    action: "restartBootloader",
    label: "Restart to bootloader",
    icon: <Wrench size={16} />,
    title: "Restart into the bootloader?",
    body: "The bootloader is for flashing system software. The phone will not start normally until you choose Start on it. Only do this if you know you need it.",
    confirm: "Restart to bootloader",
  },
];

/** The old Device Control hub: screen, volume, quick toggles and restart options. */
export function PhoneControlsTab({ serial }: { serial: string }) {
  const [state, setState] = useState<ControlState | null>(null);
  const { available } = useSound();
  const [message, setMessage] = useState<string | null>(null);
  const [risky, setRisky] = useState<Risky | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const refresh = useCallback(() => {
    toolsControlState(serial).then(setState).catch((e) => setMessage(String(e)));
  }, [serial]);

  useEffect(refresh, [refresh]);

  const act = async (action: PhoneAction, done?: string) => {
    setBusy(action);
    try {
      await toolsPhoneAction(serial, action);
      if (done) setMessage(done);
      window.setTimeout(refresh, 600);
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(null);
    }
  };

  const toggle = async (id: PhoneToggleId, on: boolean) => {
    setState((s) => s && { ...s, toggles: s.toggles.map((t) => (t.id === id ? { ...t, on } : t)) });
    try {
      await toolsSetToggle(serial, id, on);
    } catch (e) {
      setMessage(String(e));
      refresh();
    }
  };

  const confirmRisky = async () => {
    if (!risky) return;
    const r = risky;
    setRisky(null);
    await act(r.action, r.action === "powerMenu" ? "The power menu is open on your phone." : "Your phone is restarting.");
  };

  const screen = state?.screenOn;

  return (
    <div className="tools-controls">
      <GlassPanel as="section" className="tools-card" aria-labelledby="tc-screen">
        <div className="tools-card__head">
          <h2 id="tc-screen">Screen</h2>
          {screen !== undefined && screen !== null && (
            <Badge tone={screen ? "green" : "neutral"} dot>
              {screen ? "On" : "Off"}
            </Badge>
          )}
        </div>
        <div className="tools-row">
          <Button icon={<Sun size={16} />} onClick={() => act("wake")} disabled={busy !== null}>
            Turn on
          </Button>
          <Button icon={<MonitorOff size={16} />} onClick={() => act("screenOff")} disabled={busy !== null}>
            Turn off
          </Button>
          <Button icon={<Lock size={16} />} onClick={() => act("lock", "Locked. Unlock it on the phone.")} disabled={busy !== null}>
            Lock
          </Button>
        </div>
      </GlassPanel>

      <GlassPanel as="section" className="tools-card" aria-labelledby="tc-volume">
        <div className="tools-card__head">
          <h2 id="tc-volume">Volume</h2>
        </div>
        <div className="tools-volume">
          <button type="button" className="tools-icon-btn" onClick={() => act("volumeDown")} aria-label="Volume down">
            <Volume1 size={18} aria-hidden="true" />
          </button>
          <button type="button" className="tools-icon-btn" onClick={() => act("volumeUp")} aria-label="Volume up">
            <Volume2 size={18} aria-hidden="true" />
          </button>
          <button type="button" className="tools-icon-btn" onClick={() => act("mute")} aria-label="Mute">
            <VolumeX size={18} aria-hidden="true" />
          </button>
        </div>
        {available ? <VolumeSliders /> : <p className="tools-hint">Sliders for each kind of sound show here once the phone app is connected.</p>}
      </GlassPanel>

      <GlassPanel as="section" className="tools-card tools-card--wide" aria-labelledby="tc-quick">
        <div className="tools-card__head">
          <h2 id="tc-quick">Quick settings</h2>
        </div>
        <ul className="tools-toggles">
          {TOGGLES.map((t) => {
            const on = state?.toggles.find((x) => x.id === t.id)?.on ?? false;
            return (
              <li key={t.id} className="tools-toggle">
                <div>
                  <div className="tools-toggle__label">{t.label}</div>
                  <div className="tools-toggle__hint">{t.hint}</div>
                </div>
                <Switch aria-label={t.label} checked={on} onCheckedChange={(v) => toggle(t.id, v)} disabled={!state} />
              </li>
            );
          })}
        </ul>
      </GlassPanel>

      <GlassPanel as="section" className="tools-card tools-card--wide" aria-labelledby="tc-restart">
        <div className="tools-card__head">
          <h2 id="tc-restart">Restart</h2>
        </div>
        <p className="tools-hint">Each of these asks first.</p>
        <div className="tools-row">
          {RESTARTS.map((r) => (
            <Button key={r.action} icon={r.icon} onClick={() => setRisky(r)} disabled={busy !== null}>
              {r.label}
            </Button>
          ))}
        </div>
      </GlassPanel>

      {message && (
        <p className="tools-note tools-card--wide" role="status">
          {message}
        </p>
      )}

      <Modal
        open={risky !== null}
        onClose={() => setRisky(null)}
        title={risky?.title ?? ""}
        actions={
          <>
            <Button onClick={() => setRisky(null)}>Cancel</Button>
            <Button variant="primary" onClick={confirmRisky}>
              {risky?.confirm}
            </Button>
          </>
        }
      >
        {risky?.body}
      </Modal>
    </div>
  );
}
