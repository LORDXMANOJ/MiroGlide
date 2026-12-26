import { useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { keyCap, keyName, keyRefused } from "./gameMap";

interface KeyFieldProps {
  /** What the key does: "Key", "Up", "Left"… */
  label: string;
  code: string;
  /** The key is used somewhere else too. */
  twice: boolean;
  onChange: (code: string | null) => void;
  /** Listening ended, with or without a new key. */
  onDone?: () => void;
  wide?: boolean;
}

/** Two clicks this close together are a double click, not "use the left mouse button". */
const DOUBLE_CLICK_MS = 400;

/** Shows a key; press it, then press the key, mouse button or wheel to use. Escape keeps the old one. */
export function KeyField({ label, code, twice, onChange, onDone, wide }: KeyFieldProps) {
  const [since, setSince] = useState<number | null>(null);
  const [refused, setRefused] = useState<string | null>(null);
  const button = useRef<HTMLButtonElement>(null);
  const skipClick = useRef(false);
  const listening = since !== null;

  const handlers = useRef({ onChange, onDone });
  handlers.current = { onChange, onDone };

  useEffect(() => {
    if (since === null) return;
    const el = button.current;
    const end = () => {
      setSince(null);
      handlers.current.onDone?.();
    };
    const take = (next: string) => {
      const why = keyRefused(next);
      setRefused(why);
      if (why) return;
      handlers.current.onChange(next);
      end();
    };
    // First in line, so no shortcut of the app reacts to the key.
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.repeat) return;
      if (e.code === "Escape") {
        setRefused(null);
        end();
      } else take(e.code);
    };
    const onDown = (e: MouseEvent) => {
      if (!el?.contains(e.target as Node)) {
        setRefused(null);
        setSince(null);
        return;
      }
      e.preventDefault();
      if (e.button > 2 || Date.now() - since < DOUBLE_CLICK_MS) return;
      skipClick.current = e.button === 0;
      take(`Mouse${e.button}`);
    };
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      if (e.deltaY) take(e.deltaY < 0 ? "WheelUp" : "WheelDown");
    };
    const onBlur = () => setSince(null);
    window.addEventListener("keydown", onKey, true);
    document.addEventListener("mousedown", onDown, true);
    window.addEventListener("blur", onBlur);
    el?.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      window.removeEventListener("keydown", onKey, true);
      document.removeEventListener("mousedown", onDown, true);
      window.removeEventListener("blur", onBlur);
      el?.removeEventListener("wheel", onWheel);
    };
  }, [since]);

  const cls = ["games-key", wide && "games-key--wide", listening && "games-key--listening", !code && "games-key--empty", twice && "games-key--twice"];
  return (
    <div className={wide ? "games-keyfield games-keyfield--wide" : "games-keyfield"}>
      <button
        ref={button}
        type="button"
        data-keyfield
        className={cls.filter(Boolean).join(" ")}
        aria-label={listening ? `${label}: press a key now` : `${label}: ${keyName(code)}${twice ? ", used twice" : ""}. Change`}
        title={code ? keyName(code) : undefined}
        onClick={() => {
          if (skipClick.current) skipClick.current = false;
          else if (!listening) {
            setRefused(null);
            setSince(Date.now());
          }
        }}
        onContextMenu={(e) => e.preventDefault()}
        onKeyDown={(e) => {
          if (listening || !code || (e.key !== "Delete" && e.key !== "Backspace")) return;
          e.preventDefault();
          e.stopPropagation();
          onChange(null);
        }}
      >
        {listening ? (wide ? "Press a key, or click here" : "Press") : code ? (wide ? keyName(code) : keyCap(code)) : wide ? "Choose a key" : label}
      </button>
      {wide && code && !listening && (
        <button type="button" className="games-key__clear" aria-label={`Remove the key ${keyName(code)}`} onClick={() => onChange(null)}>
          <X size={14} aria-hidden="true" />
        </button>
      )}
      <span className={refused ? "games-key__refused" : "visually-hidden"} role="status">
        {refused ?? (listening ? "Press a key. Escape keeps the old one." : "")}
      </span>
    </div>
  );
}
