/**
 * Lazy picture loading for the Photos and Captures grids: loads bytes over IPC only when a
 * tile scrolls into view, a few at a time, and keeps recent results as blob URLs.
 */
import { useEffect, useRef, useState } from "react";

const MAX_PARALLEL = 4;
const CACHE_LIMIT = 500;

const cache = new Map<string, string>(); // key -> blob URL (insertion order = age)
const failed = new Set<string>();
const inflight = new Map<string, Promise<string>>();
const queue: (() => void)[] = [];
let running = 0;

function pump() {
  while (running < MAX_PARALLEL && queue.length) {
    running++;
    queue.shift()!();
  }
}

function remember(key: string, url: string) {
  cache.set(key, url);
  while (cache.size > CACHE_LIMIT) {
    const oldest = cache.keys().next().value as string;
    URL.revokeObjectURL(cache.get(oldest)!);
    cache.delete(oldest);
  }
}

export function loadBlobUrl(key: string, load: () => Promise<ArrayBuffer>, type = "image/jpeg"): Promise<string> {
  const hit = cache.get(key);
  if (hit) return Promise.resolve(hit);
  if (failed.has(key)) return Promise.reject(new Error("failed"));
  const pending = inflight.get(key);
  if (pending) return pending;
  const p = new Promise<string>((resolve, reject) => {
    queue.push(() => {
      load()
        .then((buf) => {
          const url = URL.createObjectURL(new Blob([buf], { type }));
          remember(key, url);
          resolve(url);
        })
        .catch((e) => {
          failed.add(key);
          reject(e);
        })
        .finally(() => {
          running--;
          inflight.delete(key);
          pump();
        });
    });
    pump();
  });
  inflight.set(key, p);
  return p;
}

/** Forget failures so a refresh can try again (e.g. after reconnecting the phone). */
export function resetFailures() {
  failed.clear();
}

/**
 * `const [ref, src, state] = useLazyImage(key, loader)` — attach `ref` to the tile; `src`
 * fills in once the tile has been on screen and the bytes arrived.
 */
export function useLazyImage<T extends Element>(key: string | null, load: () => Promise<ArrayBuffer>) {
  const ref = useRef<T>(null);
  const [src, setSrc] = useState<string | null>(() => (key ? cache.get(key) ?? null : null));
  const [state, setState] = useState<"idle" | "loading" | "ready" | "error">(src ? "ready" : "idle");
  const loadRef = useRef(load);
  loadRef.current = load;

  useEffect(() => {
    if (!key) return;
    const cached = cache.get(key);
    if (cached) {
      setSrc(cached);
      setState("ready");
      return;
    }
    setSrc(null);
    setState("idle");
    const el = ref.current;
    if (!el) return;
    let alive = true;
    const io = new IntersectionObserver(
      (entries) => {
        if (!entries.some((e) => e.isIntersecting)) return;
        io.disconnect();
        setState("loading");
        loadBlobUrl(key, () => loadRef.current())
          .then((url) => {
            if (!alive) return;
            setSrc(url);
            setState("ready");
          })
          .catch(() => alive && setState("error"));
      },
      { rootMargin: "300px 0px" },
    );
    io.observe(el);
    return () => {
      alive = false;
      io.disconnect();
    };
  }, [key]);

  return [ref, src, state] as const;
}
