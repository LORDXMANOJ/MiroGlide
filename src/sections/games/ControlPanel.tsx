import type { Dispatch } from "react";
import { ArrowLeft, CircleDot, Joystick, Move, Trash2, TriangleAlert, type LucideIcon } from "lucide-react";
import { Slider } from "../../components";
import { KeyField } from "./KeyField";
import {
  ARROWS,
  MAX_CONTROLS,
  MIN_RADIUS,
  MOUSE_KEYS,
  SPEED,
  STICK_DIRECTIONS,
  WASD,
  controlName,
  keyCap,
  keyName,
  maxRadius,
  padCap,
  padName,
  padsFor,
  type Conflict,
  type Control,
  type ControlKind,
  type EditorAction,
  type EditorState,
} from "./gameMap";

const KIND_ICON: Record<ControlKind, LucideIcon> = { button: CircleDot, stick: Joystick, look: Move };

interface PanelProps {
  state: EditorState;
  dispatch: Dispatch<EditorAction>;
  twice: Conflict[];
  onAdd: (kind: ControlKind) => void;
  /** Select a control and put the keyboard on it. */
  onPick: (id: string) => void;
  onRemove: (id: string) => void;
  onKeyDone: () => void;
}

/** Right side of the editor: every control in a list, or the one that is selected. */
export function ControlPanel(props: PanelProps) {
  const { state, twice, onPick } = props;
  const selected = state.map.controls.find((c) => c.id === state.selected);
  const byId = (id: string) => state.map.controls.find((c) => c.id === id);
  return (
    <aside className="games-panel" aria-label="Controls">
      {twice.length > 0 && (
        <div className="games-twice" role="status">
          <TriangleAlert size={16} aria-hidden="true" />
          <ul>
            {twice.map((t) => (
              <li key={`${t.by}-${t.what}`}>
                <strong>{t.by === "key" ? keyName(t.what) : `Phone button ${padName(t.what as Control["pad"])}`}</strong> is used {t.ids.length === 2 ? "twice" : `${t.ids.length} times`}:{" "}
                {[...new Set(t.ids)].map((id, i) => {
                  const c = byId(id);
                  return (
                    c && (
                      <span key={id}>
                        {i > 0 && ", "}
                        <button type="button" className="games-link" onClick={() => onPick(id)}>
                          {controlName(c)}
                        </button>
                      </span>
                    )
                  );
                })}
              </li>
            ))}
          </ul>
        </div>
      )}
      {selected ? <OneControl key={selected.id} {...props} c={selected} /> : <AllControls {...props} />}
    </aside>
  );
}

function AllControls({ state, onAdd, onPick }: PanelProps) {
  const { controls } = state.map;
  const add: { kind: ControlKind; label: string; about: string }[] = [
    { kind: "button", label: "Button", about: "Jump, shoot, reload" },
    { kind: "stick", label: "Stick", about: controls.some((c) => c.keys.includes(WASD[0])) ? "Walk or steer" : "Walk with W A S D" },
    { kind: "look", label: "Look area", about: "Look around with the mouse" },
  ];
  return (
    <>
      <section>
        <h3>Add</h3>
        <ul className="games-add">
          {add.map(({ kind, label, about }) => {
            const Icon = KIND_ICON[kind];
            const there = kind === "look" && controls.some((c) => c.kind === "look");
            return (
              <li key={kind}>
                <button type="button" disabled={there || controls.length >= MAX_CONTROLS} onClick={() => onAdd(kind)}>
                  <span className="mg-icon" aria-hidden="true">
                    <Icon />
                  </span>
                  <span>
                    <b>{label}</b>
                    <small>{there ? "Already there" : about}</small>
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      </section>
      {controls.length > 0 && (
        <section>
          <h3>On the picture</h3>
          <ul className="games-list">
            {controls.map((c) => {
              const Icon = KIND_ICON[c.kind];
              return (
                <li key={c.id}>
                  <button type="button" onClick={() => onPick(c.id)}>
                    <Icon size={16} aria-hidden="true" />
                    <span>{controlName(c)}</span>
                    {c.pad && <kbd title="Phone button">{padCap(c.pad)}</kbd>}
                  </button>
                </li>
              );
            })}
          </ul>
        </section>
      )}
    </>
  );
}

function OneControl({ c, state, dispatch, twice, onRemove, onKeyDone }: PanelProps & { c: Control }) {
  const isTwice = (code: string) => !!code && twice.some((t) => t.by === "key" && t.what === code);
  const usedPads = new Set(state.map.controls.filter((o) => o.id !== c.id).map((o) => o.pad));
  const setKey = (index: number) => (code: string | null) => dispatch({ type: "key", id: c.id, index, code });
  const kind = { button: "Button", stick: "Stick", look: "Look area" }[c.kind];
  return (
    <>
      <header className="games-panel__head">
        <button type="button" className="games-iconbtn" aria-label="All controls" title="All controls" onClick={() => dispatch({ type: "select", id: null })}>
          <ArrowLeft size={16} aria-hidden="true" />
        </button>
        <h3>{kind}</h3>
        <button type="button" className="games-iconbtn games-iconbtn--danger" aria-label={`Remove this ${kind.toLowerCase()}`} title="Remove (Delete)" onClick={() => onRemove(c.id)}>
          <Trash2 size={16} aria-hidden="true" />
        </button>
      </header>

      {c.kind === "button" && (
        <section>
          <h4>Key</h4>
          <KeyField label="Key" code={c.keys[0] ?? ""} twice={isTwice(c.keys[0] ?? "")} onChange={setKey(0)} onDone={onKeyDone} wide />
          <ul className="games-chips" aria-label="Or use the mouse">
            {MOUSE_KEYS.map((k) => (
              <li key={k}>
                <button type="button" className="games-chip" aria-pressed={c.keys[0] === k} onClick={() => setKey(0)(c.keys[0] === k ? null : k)}>
                  {keyName(k)}
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}

      {c.kind === "stick" && (
        <section>
          <h4>Keys</h4>
          <div className="games-cluster">
            {STICK_DIRECTIONS.map((label, i) => (
              <KeyField key={label} label={label} code={c.keys[i] ?? ""} twice={isTwice(c.keys[i] ?? "")} onChange={setKey(i)} onDone={onKeyDone} />
            ))}
          </div>
          <ul className="games-chips" aria-label="Ready-made">
            {[WASD, ARROWS].map((set) => (
              <li key={set[0]}>
                <button type="button" className="games-chip" aria-pressed={set.every((k, i) => c.keys[i] === k)} onClick={() => dispatch({ type: "stickKeys", id: c.id, keys: set })}>
                  {set === WASD ? set.map(keyCap).join(" ") : "Arrow keys"}
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}

      {c.kind === "look" && (
        <section>
          <h4 id="games-speed">Mouse speed</h4>
          <div className="games-slider">
            <Slider aria-labelledby="games-speed" min={SPEED.min} max={SPEED.max} step={SPEED.step} value={state.map.look.speed} onValueChange={(speed) => dispatch({ type: "speed", speed })} onPointerUp={() => dispatch({ type: "endStep" })} />
            <output className="tabular">{state.map.look.speed.toFixed(1)}×</output>
          </div>
          <p>Moving the mouse drags a finger inside this area. Keep it away from the game's own buttons.</p>
        </section>
      )}

      <section>
        <h4>Phone controller</h4>
        <ul className={c.kind === "button" ? "games-pads" : "games-chips"} aria-label="Button of the phone controller">
          {padsFor(c.kind).map((p) => (
            <li key={p}>
              <button
                type="button"
                className={["games-chip", usedPads.has(p) && "games-chip--used"].filter(Boolean).join(" ")}
                aria-pressed={c.pad === p}
                aria-label={`${padName(p)}${usedPads.has(p) ? ", used by another control" : ""}`}
                title={`${padName(p)}${usedPads.has(p) ? " (used by another control)" : ""}`}
                onClick={() => dispatch({ type: "pad", id: c.id, pad: c.pad === p ? null : p })}
              >
                {c.kind === "button" ? padCap(p) : padName(p)}
              </button>
            </li>
          ))}
        </ul>
      </section>

      <section>
        <h4 id="games-size">Size</h4>
        <div className="games-slider">
          <Slider
            aria-labelledby="games-size"
            min={MIN_RADIUS * 100}
            max={maxRadius(state.aspect) * 100}
            step={0.5}
            value={c.r * 100}
            onValueChange={(v) => dispatch({ type: "place", id: c.id, r: v / 100, step: `size ${c.id}` })}
            onPointerUp={() => dispatch({ type: "endStep" })}
          />
        </div>
      </section>
    </>
  );
}
