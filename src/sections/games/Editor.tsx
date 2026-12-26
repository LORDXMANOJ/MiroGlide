import { useCallback, useEffect, useMemo, useReducer, useRef, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { ArrowLeft, Camera, Gamepad2, LoaderCircle, Play, Redo2, RotateCcw, Undo2 } from "lucide-react";
import { Button, EmptyState, Modal, SegmentedControl } from "../../components";
import { AppIcon } from "../apps/AppTile";
import { ControlPanel } from "./ControlPanel";
import { Stage, type CapView } from "./Stage";
import { conflicts, editorReducer, isDirty, openEditor, sameMap, unfinishedSticks, type ControlKind, type GameMap } from "./gameMap";
import { gamesMapSet, gamesPicture, type GameApp } from "./ipc";

interface EditorProps {
  game: GameApp;
  serial: string | null;
  /** The game has a window on this PC now. */
  running: boolean;
  onPlay: () => Promise<void>;
  onSaved: () => void;
  onClose: () => void;
}

const PICTURE_RETRY_MS = 2000;
const PICTURE_TRIES = 8;
const FOCUSABLE = 'button:not([disabled]), input:not([disabled]), [tabindex="0"]';
const errorText = (e: unknown) => String(e).replace(/^Error:\s*/, "");

/** The game's picture as a URL. While a game starts it is asked for again until it is there. */
function usePicture(serial: string | null, packageName: string, running: boolean) {
  const [url, setUrl] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const alive = useRef(true);
  const last = useRef<string | null>(null);

  const take = useCallback(async () => {
    if (!serial) return false;
    setBusy(true);
    try {
      const blob = await gamesPicture(serial, packageName);
      if (!alive.current) return false;
      const next = URL.createObjectURL(blob);
      if (last.current) URL.revokeObjectURL(last.current);
      last.current = next;
      setUrl(next);
      setError(null);
      return true;
    } catch (e) {
      if (alive.current) setError(errorText(e));
      return false;
    } finally {
      if (alive.current) setBusy(false);
    }
  }, [serial, packageName]);

  const [gaveUp, setGaveUp] = useState(false);
  const [round, setRound] = useState(0);
  useEffect(() => {
    if (!running) return;
    let on = true;
    void (async () => {
      for (let i = 0; on && i < PICTURE_TRIES; i++) {
        if (last.current || (await take())) return;
        await new Promise((r) => setTimeout(r, PICTURE_RETRY_MS));
      }
      if (on) setGaveUp(true);
    })();
    return () => {
      on = false;
    };
  }, [running, take, round]);

  const retry = () => {
    setGaveUp(false);
    setRound((n) => n + 1);
  };

  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
      if (last.current) URL.revokeObjectURL(last.current);
      last.current = null;
    };
  }, []);
  return { url, busy, error, take, gaveUp, retry };
}

/**
 * Puts keys and phone buttons on a game's picture. It covers the whole window, like a pop-up,
 * so there is room for the picture and nobody leaves unsaved controls by accident.
 */
export function Editor({ game, serial, running, onPlay, onSaved, onClose }: EditorProps) {
  const [state, dispatch] = useReducer(editorReducer, game.map, (m) => openEditor(m));
  const picture = usePicture(serial, game.packageName, running);
  const [blank, setBlank] = useState(false);
  const [view, setView] = useState<CapView>("keys");
  const [starting, setStarting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [note, setNote] = useState<{ text: string; bad?: boolean } | null>(null);
  const [leaving, setLeaving] = useState(false);
  const [newer, setNewer] = useState<GameMap | null>(null);
  const root = useRef<HTMLDivElement>(null);
  /** Control that gets the keyboard after the next change. */
  const focusNext = useRef<string | null>(null);
  /** Control whose key is chosen from the picture: the keyboard goes back to it. */
  const cameFrom = useRef<string | null>(null);

  const dirty = isDirty(state);
  const twice = useMemo(() => conflicts(state.map), [state.map]);
  const half = useMemo(() => unfinishedSticks(state.map), [state.map]);
  const open = picture.url !== null || blank || state.map.controls.length > 0;

  // The phone can change the same controls.
  const now = useRef(state);
  now.current = state;
  useEffect(() => {
    if (sameMap(game.map, now.current.saved)) return;
    if (isDirty(now.current)) setNewer(game.map);
    else dispatch({ type: "load", map: game.map });
  }, [game.map]);

  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    root.current?.focus();
    return () => opener?.focus?.({ preventScroll: true });
  }, []);

  useEffect(() => {
    const id = focusNext.current;
    if (!id) return;
    focusNext.current = null;
    root.current?.querySelector<HTMLElement>(`[data-control="${CSS.escape(id)}"]`)?.focus({ preventScroll: true });
  });

  const save = async (): Promise<boolean> => {
    if (!dirty) return true;
    const map = state.map;
    setSaving(true);
    try {
      await gamesMapSet(game.packageName, map.controls.length ? map : null);
      dispatch({ type: "saved", map });
      setNewer(null);
      setNote({ text: "Saved" });
      onSaved();
      return true;
    } catch (e) {
      setNote({ text: errorText(e), bad: true });
      return false;
    } finally {
      setSaving(false);
    }
  };
  useEffect(() => {
    if (dirty) setNote((n) => (n && !n.bad ? null : n));
  }, [dirty]);

  const leave = () => (dirty ? setLeaving(true) : onClose());
  const pick = (id: string) => {
    focusNext.current = id;
    dispatch({ type: "select", id });
  };
  const add = (kind: ControlKind) => {
    const next = editorReducer(state, { type: "add", kind });
    focusNext.current = next.selected;
    dispatch({ type: "add", kind });
  };
  const remove = (id: string) => {
    dispatch({ type: "remove", id });
    root.current?.focus();
  };
  const play = async () => {
    setStarting(true);
    setNote(null);
    try {
      await onPlay();
    } catch (e) {
      setNote({ text: errorText(e), bad: true });
    } finally {
      setStarting(false);
    }
  };
  const editKey = (id: string) => {
    cameFrom.current = id;
    root.current?.querySelector<HTMLElement>("[data-keyfield]")?.click();
  };
  const keyDone = () => {
    if (cameFrom.current) focusNext.current = cameFrom.current;
    cameFrom.current = null;
  };

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const target = e.target as HTMLElement;
    const c = state.map.controls.find((o) => o.id === state.selected);
    const ctrl = e.ctrlKey && !e.altKey;
    const key = e.key.toLowerCase();
    if (ctrl && key === "z") dispatch({ type: e.shiftKey ? "redo" : "undo" });
    else if (ctrl && key === "y") dispatch({ type: "redo" });
    else if (ctrl && key === "s") void save();
    else if (key === "escape") {
      if (c) {
        dispatch({ type: "select", id: null });
        root.current?.focus();
      } else leave();
    } else if (key === "tab") {
      // Stay in here: what lies behind is covered.
      const all = Array.from(root.current?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? []).filter((el) => el.offsetParent);
      const edge = e.shiftKey ? all[0] : all[all.length - 1];
      if (target !== edge && !(e.shiftKey && target === root.current)) return;
      (e.shiftKey ? all[all.length - 1] : all[0])?.focus();
    } else if (!c || e.ctrlKey || e.altKey || e.metaKey || target.closest("input, [role=radiogroup], [role=tablist]")) return;
    else if (key.startsWith("arrow")) {
      const by = e.shiftKey ? 0.05 : 0.01;
      const dx = key === "arrowleft" ? -by : key === "arrowright" ? by : 0;
      const dy = key === "arrowup" ? -by : key === "arrowdown" ? by : 0;
      dispatch({ type: "nudge", id: c.id, dx: dx / state.aspect, dy });
    } else if (key === "+" || key === "=") dispatch({ type: "grow", id: c.id, by: 0.01 });
    else if (key === "-" || key === "_") dispatch({ type: "grow", id: c.id, by: -0.01 });
    else if (key === "delete" || key === "backspace") remove(c.id);
    else return;
    e.preventDefault();
    // The "Save your changes?" pop-up listens on the document at once: the same Escape would close it.
    e.stopPropagation();
  };

  const waiting = running && !picture.url && !picture.gaveUp;
  const pictureButton = !serial ? null : running ? (
    <Button icon={picture.busy ? <LoaderCircle size={16} className="games-spin" /> : <Camera size={16} />} disabled={picture.busy} onClick={() => void picture.take()}>
      New picture
    </Button>
  ) : (
    <Button icon={<Play size={16} />} disabled={starting} onClick={() => void play()}>
      {starting ? "Opening…" : `Open ${game.label}`}
    </Button>
  );

  return createPortal(
    <>
      <div ref={root} className="games-editor" role="dialog" aria-modal="true" aria-labelledby="games-editor-title" tabIndex={-1} onKeyDown={onKeyDown}>
        <header className="games-editor__bar">
          <button type="button" className="games-iconbtn" aria-label="Back to games" title="Back to games (Esc)" onClick={leave}>
            <ArrowLeft size={18} aria-hidden="true" />
          </button>
          <AppIcon app={{ ...game, isSystem: false }} size="sm" />
          <h1 id="games-editor-title">Controls for {game.label}</h1>
          <span className={note?.bad ? "games-editor__note games-editor__note--bad" : "games-editor__note"} role="status" title={note?.bad ? note.text : undefined}>
            {note?.text ?? (dirty ? "Not saved yet" : "")}
          </span>
          <button type="button" className="games-iconbtn" aria-label="Undo" title="Undo (Ctrl Z)" disabled={!state.past.length} onClick={() => dispatch({ type: "undo" })}>
            <Undo2 size={18} aria-hidden="true" />
          </button>
          <button type="button" className="games-iconbtn" aria-label="Redo" title="Redo (Ctrl Y)" disabled={!state.future.length} onClick={() => dispatch({ type: "redo" })}>
            <Redo2 size={18} aria-hidden="true" />
          </button>
          <button type="button" className="games-iconbtn" aria-label="Reset to the saved controls" title="Reset to the saved controls" disabled={!dirty} onClick={() => dispatch({ type: "reset" })}>
            <RotateCcw size={18} aria-hidden="true" />
          </button>
          <Button variant="primary" disabled={!dirty || saving} onClick={() => void save()}>
            {saving ? "Saving…" : "Save"}
          </Button>
        </header>

        {newer && (
          <div className="games-editor__newer" role="alert">
            <span>These controls were just changed on your phone too.</span>
            <Button
              onClick={() => {
                dispatch({ type: "load", map: newer });
                setNewer(null);
              }}
            >
              Use the phone's
            </Button>
            <Button onClick={() => setNewer(null)}>Keep mine</Button>
          </div>
        )}

        <div className="games-editor__body">
          <div className="games-editor__main">
            {open ? (
              <>
                <Stage state={state} dispatch={dispatch} picture={picture.url} view={view} twice={twice} onEditKey={editKey} />
                <footer className="games-editor__foot">
                  <SegmentedControl
                    aria-label="Show on the picture"
                    items={[
                      { value: "keys", label: "Keys" },
                      { value: "pad", label: "Phone buttons" },
                    ]}
                    value={view}
                    onValueChange={(v) => setView(v as CapView)}
                  />
                  <p role="status">
                    {half.length > 0
                      ? "A stick needs a key for all four directions."
                      : picture.url
                        ? "Take a new picture when the game shows other buttons."
                        : waiting
                          ? "Waiting for the picture of the game…"
                          : picture.gaveUp
                            ? "The picture of the game didn't come."
                            : !serial
                              ? "Connect your phone to see the game here."
                              : "Open the game to see its picture here."}
                  </p>
                  {pictureButton}
                </footer>
              </>
            ) : (
              <div className="games-editor__empty">
                <EmptyState
                  icon={waiting ? <LoaderCircle className="games-spin" /> : <Gamepad2 />}
                  title={waiting ? "Waiting for the picture…" : picture.gaveUp ? "The picture didn't come" : serial ? `Open ${game.label} first` : "Connect your phone first"}
                  description={
                    waiting
                      ? "Go to the part of the game where you play. You can take a new picture at any time."
                      : picture.gaveUp
                        ? picture.error
                        : "You put the controls on a picture of the running game. Open it and go to the part where you play."
                  }
                  action={
                    <div className="games-editor__actions">
                      <Button onClick={() => setBlank(true)}>Go on without a picture</Button>
                      {picture.gaveUp ? (
                        <Button onClick={picture.retry}>Try again</Button>
                      ) : (
                        !waiting && serial && pictureButton
                      )}
                    </div>
                  }
                />
              </div>
            )}
            {open && (
              <p id="games-stage-help" className="games-editor__help">
                Drag to move, pull the dot to resize. With the keyboard: <kbd>Tab</kbd> next control, <kbd>←</kbd> <kbd>→</kbd> <kbd>↑</kbd> <kbd>↓</kbd> move, <kbd>+</kbd>{" "}
                <kbd>−</kbd> resize, <kbd>Enter</kbd> choose the key, <kbd>Del</kbd> remove.
              </p>
            )}
          </div>
          {open && <ControlPanel state={state} dispatch={dispatch} twice={twice} onAdd={add} onPick={pick} onRemove={remove} onKeyDone={keyDone} />}
        </div>
      </div>

      <Modal
        open={leaving}
        onClose={() => setLeaving(false)}
        title="Save your changes?"
        width={440}
        actions={
          <>
            <Button onClick={() => setLeaving(false)}>Keep editing</Button>
            <Button onClick={onClose}>Don't save</Button>
            <Button
              variant="primary"
              disabled={saving}
              onClick={() =>
                void save().then((ok) => {
                  setLeaving(false);
                  if (ok) onClose();
                })
              }
            >
              Save
            </Button>
          </>
        }
      >
        <p>You changed the controls for {game.label} and haven't saved them.</p>
      </Modal>
    </>,
    document.body,
  );
}
