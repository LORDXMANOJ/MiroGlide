/**
 * Music and volumes of the phone, for the info bar, the sound panel and Tools.
 *
 *   const { available, playing, volumes, ringer } = useSound();
 */
import { useSyncExternalStore } from "react";
import { onSoundChanged, soundState, type Playing, type SoundState } from "./ipc";

export type { AppVolume, Playing, SoundState, Volume, VolumeId } from "./ipc";

let current: SoundState = { available: false, playing: [], volumes: [], apps: null, ringer: "normal" };
let started = false;
const listeners = new Set<() => void>();

async function load() {
  try {
    current = await soundState();
    listeners.forEach((l) => l());
  } catch {
    /* backend not ready yet: the next change loads it */
  }
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  if (!started) {
    started = true;
    void onSoundChanged(() => void load()).then(load);
  }
  return () => {
    listeners.delete(listener);
  };
}

export function useSound(): SoundState {
  return useSyncExternalStore(subscribe, () => current);
}

/** Where the song is right now, in ms. */
export function positionOf(p: Playing, now: number): number {
  const at = p.position + (p.playing ? (now - p.positionAt) * p.speed : 0);
  return Math.max(0, p.duration > 0 ? Math.min(at, p.duration) : at);
}
