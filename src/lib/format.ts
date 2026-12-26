/** Plain-language formatting helpers. */

/** 182000000000 -> "182 GB" (decimal units, like phone settings show). */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 GB";
  const gb = bytes / 1e9;
  if (gb >= 100) return `${Math.round(gb)} GB`;
  if (gb >= 1) return `${gb.toFixed(1).replace(/\.0$/, "")} GB`;
  return `${Math.round(bytes / 1e6)} MB`;
}

/** Rounds a raw partition size up to the marketed size (e.g. 238 GB -> 256 GB). */
export function marketedSize(bytes: number): number {
  const gb = bytes / 1e9;
  const sizes = [16, 32, 64, 128, 256, 512, 1024, 2048];
  const match = sizes.find((s) => gb <= s);
  return match && match - gb < match * 0.2 ? match * 1e9 : bytes;
}

export function percent(part: number, whole: number): number {
  if (!whole) return 0;
  return Math.max(0, Math.min(100, Math.round((part / whole) * 100)));
}

export function connectionLabel(kind: "usb" | "wifi"): string {
  return kind === "usb" ? "Connected by USB" : "Connected over Wi-Fi";
}

/** Short time for lists: "now", "5 min", "14:32", "Yesterday", "3 Dec". */
export function formatShortTime(ms: number, now = Date.now()): string {
  const minutes = Math.floor((now - ms) / 60_000);
  if (minutes < 1) return "now";
  if (minutes < 60) return `${minutes} min`;
  const then = new Date(ms);
  const midnight = new Date(now).setHours(0, 0, 0, 0);
  if (ms >= midnight) return then.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  if (ms >= midnight - 86_400_000) return "Yesterday";
  return then.toLocaleDateString([], { day: "numeric", month: "short" });
}
