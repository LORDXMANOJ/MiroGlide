import { useRef, type CSSProperties, type Dispatch, type PointerEvent } from "react";
import { Move } from "lucide-react";
import { controlName, keyCap, padCap, padName, type Conflict, type Control, type EditorAction, type EditorState } from "./gameMap";

/** What the caps on the picture show. */
export type CapView = "keys" | "pad";

interface StageProps {
  state: EditorState;
  dispatch: Dispatch<EditorAction>;
  /** URL of the game's picture, or null: an empty field in the same shape. */
  picture: string | null;
  view: CapView;
  twice: Conflict[];
  /** Enter on a control: choose its key. */
  onEditKey: (id: string) => void;
}

const DRAG_START_PX = 3;
let drags = 0;

/** The game's picture with its controls on top. They are moved, resized and picked here. */
export function Stage({ state, dispatch, picture, view, twice, onEditKey }: StageProps) {
  const field = useRef<HTMLDivElement>(null);
  const drag = useRef<{ pointer: number; how: "move" | "size"; c: Control; x: number; y: number; step: string; moving: boolean } | null>(null);

  const start = (e: PointerEvent<HTMLElement>, c: Control, how: "move" | "size") => {
    if (e.button !== 0 || drag.current) return;
    e.stopPropagation();
    dispatch({ type: "select", id: c.id });
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { pointer: e.pointerId, how, c, x: e.clientX, y: e.clientY, step: `drag ${++drags}`, moving: false };
  };
  const move = (e: PointerEvent<HTMLElement>) => {
    const d = drag.current;
    const box = field.current?.getBoundingClientRect();
    if (!d || !box || e.pointerId !== d.pointer) return;
    const dx = e.clientX - d.x;
    const dy = e.clientY - d.y;
    if (!d.moving && Math.hypot(dx, dy) < DRAG_START_PX) return;
    d.moving = true;
    if (d.how === "move") {
      dispatch({ type: "place", id: d.c.id, x: d.c.x + dx / box.width, y: d.c.y + dy / box.height, step: d.step });
    } else {
      // Distance from the centre: the circle's edge follows the pointer.
      const reach = Math.hypot(e.clientX - box.left - d.c.x * box.width, e.clientY - box.top - d.c.y * box.height);
      dispatch({ type: "place", id: d.c.id, x: d.c.x, y: d.c.y, r: reach / box.height, step: d.step });
    }
  };
  const end = (e: PointerEvent<HTMLElement>) => {
    if (drag.current?.pointer !== e.pointerId) return;
    drag.current = null;
    dispatch({ type: "endStep" });
  };
  const dragging = { onPointerMove: move, onPointerUp: end, onPointerCancel: end };

  const bad = (c: Control, what: string | null, by: Conflict["by"]) => !!what && twice.some((t) => t.by === by && t.ids.includes(c.id) && (t.what === what || what === "dpad"));
  const cap = (c: Control, code: string, at?: string) => (
    <span key={at ?? "key"} className={["games-cap", at && `games-cap--${at}`, !code && "games-cap--none", bad(c, code, "key") && "games-cap--twice"].filter(Boolean).join(" ")}>
      {code ? keyCap(code) : "?"}
    </span>
  );
  const caps = (c: Control) => {
    if (view === "pad")
      return <span className={["games-cap", !c.pad && "games-cap--none", bad(c, c.pad, "pad") && "games-cap--twice"].filter(Boolean).join(" ")}>{c.pad ? padCap(c.pad) : "?"}</span>;
    if (c.kind === "look") return <span className="games-cap games-cap--look"><Move size={12} /> Mouse</span>;
    if (c.kind === "stick") return ["up", "left", "down", "right"].map((at, i) => cap(c, c.keys[i] ?? "", at));
    return cap(c, c.keys[0] ?? "");
  };

  return (
    <div className="games-stage">
      <div
        ref={field}
        className={picture ? "games-field" : "games-field games-field--blank"}
        style={{ "--ratio": state.aspect } as CSSProperties}
        role="group"
        aria-label="The game with its controls"
        aria-describedby="games-stage-help"
        onPointerDown={() => dispatch({ type: "select", id: null })}
      >
        {picture && (
          <img
            src={picture}
            alt=""
            draggable={false}
            onLoad={(e) => dispatch({ type: "aspect", aspect: e.currentTarget.naturalWidth / e.currentTarget.naturalHeight })}
          />
        )}
        {state.map.controls.map((c) => {
          const selected = c.id === state.selected;
          return (
            <div
              key={c.id}
              className={["games-ctl", `games-ctl--${c.kind}`, selected && "games-ctl--selected"].filter(Boolean).join(" ")}
              style={{ "--x": c.x, "--y": c.y, "--r": c.r } as CSSProperties}
            >
              <button
                type="button"
                className="games-ctl__main"
                data-control={c.id}
                aria-label={`${controlName(c)}, phone button: ${padName(c.pad)}`}
                aria-pressed={selected}
                onPointerDown={(e) => start(e, c, "move")}
                {...dragging}
                onFocus={(e) => e.currentTarget.matches(":focus-visible") && dispatch({ type: "select", id: c.id })}
                // A real click has a count; Enter and Space have none.
                onClick={(e) => e.detail === 0 && onEditKey(c.id)}
              >
                {caps(c)}
              </button>
              {selected && <span className="games-ctl__grip" aria-hidden="true" onPointerDown={(e) => start(e, c, "size")} {...dragging} />}
            </div>
          );
        })}
      </div>
    </div>
  );
}
