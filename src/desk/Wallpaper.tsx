import { useEffect, useState } from "react";
import { deskWallpaper } from "../lib/ipc";
import { useSetting } from "../lib/settings";

export const WALLPAPERS = [
  { id: "dusk", label: "Dusk" },
  { id: "paper", label: "Graphite" },
  { id: "tide", label: "Tide" },
  { id: "phone", label: "From your phone" },
  { id: "own", label: "Your picture" },
] as const;
export type WallpaperId = (typeof WALLPAPERS)[number]["id"];

export function useWallpaper() {
  const [id, setId] = useSetting<WallpaperId>("desk.wallpaper", "dusk");
  /** Changes when a new picture was saved, so both windows load it again. */
  const [stamp, setStamp] = useSetting<number>("desk.wallpaperStamp", 0);
  const [phoneStamp, setPhoneStamp] = useSetting<number>("desk.wallpaperPhoneStamp", 0);
  const has = (w: WallpaperId) => (w === "own" ? stamp > 0 : w === "phone" ? phoneStamp > 0 : true);
  return { id, setId, stamp, setStamp, phoneStamp, setPhoneStamp, has };
}

export function Wallpaper() {
  const { id, stamp, phoneStamp } = useWallpaper();
  const picture = id === "own" || id === "phone" ? id : null;
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    if (!picture) return;
    let made: string | null = null;
    let alive = true;
    deskWallpaper(picture)
      .then((bytes) => {
        if (!alive || !bytes.byteLength) return;
        made = URL.createObjectURL(new Blob([bytes]));
        setUrl(made);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
      if (made) URL.revokeObjectURL(made);
    };
  }, [picture, stamp, phoneStamp]);
  if (picture && url) return <img className="desk-wallpaper" src={url} alt="" draggable={false} />;
  return <div className={`desk-wallpaper desk-wallpaper--${picture ? "dusk" : id}`} aria-hidden="true" />;
}

/** A picture from the PC, no bigger than the screen needs. */
export async function shrinkPicture(file: File): Promise<Uint8Array> {
  const picture = await createImageBitmap(file);
  const f = Math.min(1, (3840 / picture.width + 2160 / picture.height) / 2);
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(picture.width * f);
  canvas.height = Math.round(picture.height * f);
  canvas.getContext("2d")?.drawImage(picture, 0, 0, canvas.width, canvas.height);
  const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, "image/jpeg", 0.92));
  if (!blob) throw new Error("That picture couldn't be read.");
  return new Uint8Array(await blob.arrayBuffer());
}
