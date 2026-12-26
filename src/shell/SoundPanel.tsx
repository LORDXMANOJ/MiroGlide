import { useEffect, useRef, useState } from "react";
import { AlarmClock, Bell, LoaderCircle, Music, Pause, Phone, Play, SkipBack, SkipForward, Smartphone, VolumeX, type LucideIcon } from "lucide-react";
import { Slider } from "../components";
import { soundMedia, soundSetAppVolume, soundSetVolume } from "../lib/ipc";
import { usePhone } from "../lib/phone";
import { positionOf, useSound, type AppVolume, type Playing, type Volume, type VolumeId } from "../lib/sound";
import { AppIcon } from "../sections/apps/AppTile";
import { SidePanel } from "./SidePanel";
import "./sound.css";

const KINDS: Record<VolumeId, { label: string; icon: LucideIcon }> = {
  media: { label: "Music, videos", icon: Music },
  ring: { label: "Ringtone, system", icon: Smartphone },
  notification: { label: "Notifications", icon: Bell },
  alarm: { label: "Alarms", icon: AlarmClock },
  call: { label: "Calls", icon: Phone },
};

const errorText = (e: unknown) => String(e).replace(/^Error:\s*/, "");

function clock(ms: number): string {
  const s = Math.floor(ms / 1000);
  const two = (n: number) => String(n).padStart(2, "0");
  return s >= 3600 ? `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}` : `${Math.floor(s / 60)}:${two(s % 60)}`;
}

/**
 * A slider for something on the phone: moves at once, sends when the hand rests for a moment,
 * and goes back to what the phone says after that.
 */
function usePhoneValue(real: number, send: (value: number) => Promise<void>, onError: (text: string) => void) {
  const [draft, setDraft] = useState<number | null>(null);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const change = (value: number) => {
    setDraft(value);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      const release = () => {
        timer.current = window.setTimeout(() => setDraft(null), 700); // the phone's answer is on its way
      };
      const mine = timer.current;
      send(value)
        .catch((e) => onError(errorText(e)))
        .finally(() => timer.current === mine && release());
    }, 140);
  };
  return [draft ?? real, change] as const;
}

function VolumeRow({ volume, onError }: { volume: Volume; onError: (text: string | null) => void }) {
  const { label, icon: Icon } = KINDS[volume.id];
  const [level, change] = usePhoneValue(volume.level, (v) => soundSetVolume(volume.id, v), onError);
  const percent = Math.round((level / Math.max(1, volume.max)) * 100);
  return (
    <li className="sound-volume">
      <span className="sound-volume__icon" aria-hidden="true">
        {level === 0 ? <VolumeX /> : <Icon />}
      </span>
      <span className="sound-volume__label">{label}</span>
      <Slider
        min={volume.min}
        max={volume.max}
        step={1}
        value={level}
        onValueChange={(v: number) => {
          onError(null);
          change(v);
        }}
        aria-label={`${label} volume`}
      />
      <span className="sound-volume__value tabular">{percent}%</span>
    </li>
  );
}

function AppVolumeRow({ app: a, onError }: { app: AppVolume; onError: (text: string | null) => void }) {
  const [level, change] = usePhoneValue(a.volume, (v) => soundSetAppVolume(a.packageName, v), onError);
  return (
    <li className={a.playing ? "sound-volume" : "sound-volume sound-volume--quiet"}>
      <span className="sound-volume__icon" aria-hidden="true">
        <AppIcon app={{ packageName: a.packageName, label: a.app, isSystem: false }} size="xs" />
      </span>
      <span className="sound-volume__label" title={a.app}>
        {a.app}
      </span>
      <Slider
        min={0}
        max={100}
        step={1}
        value={level}
        onValueChange={(v: number) => {
          onError(null);
          change(v);
        }}
        aria-label={`${a.app} volume`}
      />
      <span className="sound-volume__value tabular">{level}%</span>
    </li>
  );
}

/** Own volume of each app, like the volume mixer in Windows. */
function AppVolumes({ apps }: { apps: AppVolume[] }) {
  const [error, setError] = useState<string | null>(null);
  if (!apps.length) return <p className="sound-note">Apps show here while they play sound.</p>;
  return (
    <>
      <ul className="sound-volumes">
        {apps.map((a) => (
          <AppVolumeRow key={a.packageName} app={a} onError={setError} />
        ))}
      </ul>
      {error && (
        <p className="inbox-error" role="alert">
          {error}
        </p>
      )}
    </>
  );
}

/** One slider for each kind of sound on the phone. Also used in Tools. */
export function VolumeSliders() {
  const { volumes, ringer } = useSound();
  const [error, setError] = useState<string | null>(null);
  return (
    <>
      <ul className="sound-volumes">
        {volumes.map((v) => (
          <VolumeRow key={v.id} volume={v} onError={setError} />
        ))}
      </ul>
      {ringer !== "normal" && (
        <p className="sound-note">Your phone is set to {ringer}, so it stays quiet for calls and notifications.</p>
      )}
      {error && (
        <p className="inbox-error" role="alert">
          {error}
        </p>
      )}
    </>
  );
}

function Track({ p }: { p: Playing }) {
  const [now, setNow] = useState(Date.now);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    setNow(Date.now());
    if (!p.playing) return;
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [p]);
  const act = (action: "play" | "pause" | "next" | "previous") => {
    setError(null);
    soundMedia(p.id, action).catch((e) => setError(errorText(e)));
  };
  const [position, seek] = usePhoneValue(positionOf(p, now), (v) => soundMedia(p.id, "seek", Math.round(v)), setError);
  const title = p.title || p.app;

  return (
    <li className="sound-track">
      <div className="sound-track__head">
        {p.art ? <img className="sound-track__art" src={p.art} alt="" /> : <AppIcon app={{ packageName: p.packageName, label: p.app, isSystem: false }} />}
        <div className="sound-track__text">
          <p className="sound-track__title" title={title}>
            {title}
          </p>
          <p className="sound-track__artist">{p.artist ? `${p.artist}, ${p.app}` : p.app}</p>
          <div className="sound-track__buttons">
            <button type="button" aria-label={`Previous, ${p.app}`} disabled={!p.canPrevious} onClick={() => act("previous")}>
              <SkipBack aria-hidden="true" />
            </button>
            <button type="button" className="sound-track__play" aria-label={`${p.playing ? "Pause" : "Play"} ${p.app}`} onClick={() => act(p.playing ? "pause" : "play")}>
              {p.playing ? <Pause aria-hidden="true" /> : <Play aria-hidden="true" />}
            </button>
            <button type="button" aria-label={`Next, ${p.app}`} disabled={!p.canNext} onClick={() => act("next")}>
              <SkipForward aria-hidden="true" />
            </button>
          </div>
        </div>
      </div>
      {p.duration > 0 && (
        <div className="sound-track__time tabular">
          <span>{clock(position)}</span>
          <Slider min={0} max={p.duration} step={1000} value={position} onValueChange={seek} disabled={!p.canSeek} aria-label={`Position in ${title}`} />
          <span>{clock(p.duration)}</span>
        </div>
      )}
      {error && (
        <p className="inbox-error" role="alert">
          {error}
        </p>
      )}
    </li>
  );
}

/** Everything that makes a sound on the phone: what plays, and how loud each kind is. */
export function SoundPanel({ onClose }: { onClose: () => void }) {
  const { online } = usePhone();
  const { available, playing, apps } = useSound();
  return (
    <SidePanel titleId="sound-panel-title" opener=".infobar__sound" closeLabel="Close sound" onClose={onClose}>
      {(closeButton) => (
        <div className="inbox">
          <header className="inbox__head">
            <h2 id="sound-panel-title">Sound</h2>
            {closeButton}
          </header>
          {available ? (
            <div className="sound">
              <section aria-labelledby="sound-playing">
                <h3 id="sound-playing">Playing on your phone</h3>
                {playing.length ? (
                  <ul className="sound-tracks">
                    {playing.map((p) => (
                      <Track key={p.id} p={p} />
                    ))}
                  </ul>
                ) : (
                  <p className="sound-note">Nothing is playing.</p>
                )}
              </section>
              {apps && (
                <section aria-labelledby="sound-apps">
                  <h3 id="sound-apps">Volume of each app</h3>
                  <AppVolumes apps={apps} />
                </section>
              )}
              <section aria-labelledby="sound-volume">
                <h3 id="sound-volume">Volume of the phone</h3>
                <VolumeSliders />
              </section>
            </div>
          ) : (
            <div className="inbox-blank" role="status">
              <span aria-hidden="true">{online ? <LoaderCircle className="inbox-spin" /> : <Smartphone />}</span>
              <h3>{online ? "Connecting to your phone" : "No phone connected"}</h3>
              <p>{online ? "Sound needs notification access for the phone app. Look in Notifications if this takes long." : "Music and volumes show here when your phone is connected."}</p>
            </div>
          )}
        </div>
      )}
    </SidePanel>
  );
}
