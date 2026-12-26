/** The phone's widgets on the desktop: live pictures from the phone, clicks go back. */
import { useEffect, useMemo, useState } from "react";
import { CloudOff } from "lucide-react";
import { deskWidgets, onDeskWidget, onDeskWidgetOpens, type DeskWidget } from "../lib/ipc";
import { sizeOf, type DeskLayout } from "./layout";

/** One place of the grid is this wide on the phone, so a widget looks the way its maker meant it. */
export const DP_PER_COLUMN = 100;
/** Free space around a widget: `--space-2` on both sides, see `.desk-widget`. */
const PADDING = 16;

export type WidgetPicture = { src: string } | { error: string };

export function useWidgets(layout: DeskLayout | null, cell: { w: number; h: number } | null, onOpen: (packageName: string) => void) {
  const [pictures, setPictures] = useState<Record<string, WidgetPicture>>({});

  const wanted = useMemo(() => {
    if (!layout || !cell) return null;
    const list = layout.pages.flat().flatMap((item): DeskWidget[] => {
      if (item.kind !== "widget") return [];
      const { w, h } = sizeOf(item);
      const width = w * DP_PER_COLUMN;
      return [{ key: item.id, provider: item.provider, width, height: Math.round((width * (h * cell.h - PADDING)) / (w * cell.w - PADDING)) }];
    });
    return JSON.stringify(list);
  }, [layout, cell]);

  useEffect(() => {
    const stop = onDeskWidget(({ key, webp, error }) =>
      setPictures((all) => ({ ...all, [key]: webp ? { src: `data:image/webp;base64,${webp}` } : { error: error ?? "failed" } })),
    );
    // Only ask when the answers will be heard.
    if (wanted) void stop.then(() => deskWidgets(JSON.parse(wanted) as DeskWidget[])).catch(() => undefined);
    return () => void stop.then((f) => f());
  }, [wanted]);

  useEffect(() => {
    const stop = onDeskWidgetOpens(onOpen);
    return () => void stop.then((f) => f());
  }, [onOpen]);

  return pictures;
}

export function WidgetCard({ picture, name }: { picture: WidgetPicture | undefined; name: string }) {
  if (picture && "src" in picture) return <img src={picture.src} alt="" draggable={false} />;
  return (
    <span className="desk-widget__empty">
      {picture ? (
        <>
          <CloudOff size={18} aria-hidden="true" />
          {picture.error === "gone"
            ? `${name} has no such widget any more.`
            : picture.error === "setup"
              ? `This ${name} widget has to be set up first, which only works on the phone's own home screen.`
              : `The ${name} widget can't be shown.`}
        </>
      ) : (
        name
      )}
    </span>
  );
}
