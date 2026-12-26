/** Formatting helpers for the Files & Media section. */

/** 1536 -> "1.5 KB", 3.1e6 -> "3.1 MB" (decimal units, like Windows and phones show). */
export function formatSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 KB";
  const units = ["bytes", "KB", "MB", "GB", "TB"];
  let v = bytes;
  let i = 0;
  while (v >= 1000 && i < units.length - 1) {
    v /= 1000;
    i++;
  }
  if (i === 0) return `${Math.round(v)} bytes`;
  return `${v >= 100 ? Math.round(v) : v.toFixed(1).replace(/\.0$/, "")} ${units[i]}`;
}

const dayFmt = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", year: "numeric" });
const timeFmt = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });

/** "Today, 9:12", "Yesterday, 18:02" or "3 Nov 2026". */
export function formatWhen(ms: number): string {
  if (!ms) return "";
  const d = new Date(ms);
  const today = new Date();
  const startOfToday = new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime();
  if (ms >= startOfToday) return `Today, ${timeFmt.format(d)}`;
  if (ms >= startOfToday - 86400000) return `Yesterday, ${timeFmt.format(d)}`;
  return dayFmt.format(d);
}

/** Month heading for the photo grid: "November 2026". */
const monthFmt = new Intl.DateTimeFormat(undefined, { month: "long", year: "numeric" });
export function formatMonth(ms: number): string {
  return monthFmt.format(new Date(ms));
}

/** Local time stamp for file names: "2026-11-20 14-03-22". */
export function fileStamp(d = new Date()): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}-${p(d.getMinutes())}-${p(d.getSeconds())}`;
}

/** "0:07", "12:45", "1:02:03". */
export function formatDuration(totalSeconds: number): string {
  const s = Math.max(0, Math.floor(totalSeconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${sec}` : `${m}:${sec}`;
}

export type FileKind = "folder" | "image" | "video" | "audio" | "document" | "sheet" | "archive" | "app" | "other";

const EXT: Record<string, FileKind> = {};
const add = (kind: FileKind, list: string) => list.split(" ").forEach((e) => (EXT[e] = kind));
add("image", "jpg jpeg png gif webp heic heif bmp svg avif dng raw");
add("video", "mp4 mkv mov avi webm 3gp m4v");
add("audio", "mp3 m4a aac wav flac ogg opus amr");
add("document", "pdf doc docx txt rtf md odt ppt pptx epub");
add("sheet", "xls xlsx csv ods");
add("archive", "zip rar 7z tar gz torrent");
add("app", "apk apks xapk");

export function fileKind(name: string, isDir: boolean): FileKind {
  if (isDir) return "folder";
  const dot = name.lastIndexOf(".");
  return (dot > 0 && EXT[name.slice(dot + 1).toLowerCase()]) || "other";
}
