import { useEffect, useRef, useState } from "react";
import { ArrowDown, ArrowUp, Play, Plus, Square, Trash2, Workflow } from "lucide-react";
import { Badge, Button, EmptyState, GlassPanel, Modal } from "../../components";
import { useSetting } from "../../lib/settings";
import { toolsRunStep, type AutomationStep } from "../../lib/ipc";

interface Sequence {
  id: string;
  name: string;
  steps: AutomationStep[];
}

type Kind = AutomationStep["kind"];

const KINDS: { kind: Kind; label: string; hint: string }[] = [
  { kind: "tap", label: "Tap", hint: "Tap a point on the screen (in pixels)" },
  { kind: "text", label: "Type text", hint: "Type text into the focused box" },
  { kind: "keyevent", label: "Press a key", hint: "A key number or name, e.g. 3 or KEYCODE_HOME" },
  { kind: "wait", label: "Wait", hint: "Pause before the next step" },
  { kind: "shell", label: "Shell command", hint: "Any adb shell command" },
];

const KEYS = [
  { code: "KEYCODE_HOME", label: "Home" },
  { code: "KEYCODE_BACK", label: "Back" },
  { code: "KEYCODE_APP_SWITCH", label: "Recent apps" },
  { code: "KEYCODE_ENTER", label: "Enter" },
  { code: "KEYCODE_MEDIA_PLAY_PAUSE", label: "Play / pause" },
];

function newStep(kind: Kind): AutomationStep {
  switch (kind) {
    case "tap":
      return { kind, x: 540, y: 1200 };
    case "text":
      return { kind, text: "" };
    case "keyevent":
      return { kind, code: "KEYCODE_HOME" };
    case "wait":
      return { kind, ms: 1000 };
    case "shell":
      return { kind, command: "" };
  }
}

function describe(step: AutomationStep): string {
  switch (step.kind) {
    case "tap":
      return `Tap at ${step.x}, ${step.y}`;
    case "text":
      return step.text ? `Type “${step.text}”` : "Type text";
    case "keyevent":
      return `Press ${KEYS.find((k) => k.code === step.code)?.label ?? step.code}`;
    case "wait":
      return `Wait ${step.ms >= 1000 ? `${step.ms / 1000} s` : `${step.ms} ms`}`;
    case "shell":
      return step.command || "Shell command";
  }
}

const EXAMPLE: Omit<Sequence, "id"> = {
  name: "Go home, then show recent apps",
  steps: [
    { kind: "keyevent", code: "KEYCODE_HOME" },
    { kind: "wait", ms: 800 },
    { kind: "keyevent", code: "KEYCODE_APP_SWITCH" },
  ],
};

const newId = () => `seq-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;

/** Saved step-by-step sequences that run on the phone. */
export function AutomationTab({ serial }: { serial: string | null }) {
  const [sequences, setSequences] = useSetting<Sequence[]>("tools.automations", []);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [run, setRun] = useState<{ id: string; step: number; error?: string; done?: boolean } | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const stopRef = useRef(false);

  const selected = sequences.find((s) => s.id === selectedId) ?? sequences[0] ?? null;
  const running = run !== null && !run.done && !run.error;

  useEffect(() => () => void (stopRef.current = true), []);

  const save = (next: Sequence) => setSequences(sequences.map((s) => (s.id === next.id ? next : s)));

  const create = (from: Omit<Sequence, "id"> = { name: "New sequence", steps: [] }) => {
    const seq = { ...from, id: newId() };
    setSequences([...sequences, seq]);
    setSelectedId(seq.id);
    setRun(null);
  };

  const remove = () => {
    if (!selected) return;
    setSequences(sequences.filter((s) => s.id !== selected.id));
    setSelectedId(null);
    setConfirmDelete(false);
    setRun(null);
  };

  const start = async (seq: Sequence) => {
    if (!serial || running) return;
    stopRef.current = false;
    for (let i = 0; i < seq.steps.length; i++) {
      if (stopRef.current) {
        setRun({ id: seq.id, step: i, error: "Stopped." });
        return;
      }
      setRun({ id: seq.id, step: i });
      const step = seq.steps[i];
      try {
        if (step.kind === "wait") await new Promise((r) => window.setTimeout(r, Math.min(Math.max(step.ms, 0), 60000)));
        else await toolsRunStep(serial, step);
      } catch (e) {
        setRun({ id: seq.id, step: i, error: `Step ${i + 1} did not work: ${String(e)}` });
        return;
      }
    }
    setRun({ id: seq.id, step: seq.steps.length, done: true });
  };

  if (sequences.length === 0) {
    return (
      <GlassPanel className="tools-empty" padding="lg">
        <EmptyState
          icon={<Workflow />}
          title="No sequences yet"
          description="A sequence is a list of steps (taps, typing, key presses, waits) that MiroGlide runs on your phone in order."
          action={
            <div className="tools-row">
              <Button onClick={() => create(EXAMPLE)}>Add an example</Button>
              <Button variant="primary" icon={<Plus size={16} />} onClick={() => create()}>
                New sequence
              </Button>
            </div>
          }
        />
      </GlassPanel>
    );
  }

  return (
    <div className="tools-auto">
      <GlassPanel padding="sm" className="tools-auto__list" aria-label="Saved sequences">
        <ul>
          {sequences.map((s) => (
            <li key={s.id}>
              <button
                type="button"
                className="tools-auto__item"
                aria-current={s.id === selected?.id ? "true" : undefined}
                onClick={() => {
                  setSelectedId(s.id);
                  if (!running) setRun(null);
                }}
              >
                <span className="tools-auto__item-name">{s.name || "Untitled"}</span>
                <span className="tools-auto__item-meta tabular">
                  {s.steps.length} {s.steps.length === 1 ? "step" : "steps"}
                </span>
              </button>
            </li>
          ))}
        </ul>
        <Button icon={<Plus size={16} />} onClick={() => create()} className="tools-auto__new">
          New sequence
        </Button>
      </GlassPanel>

      {selected && (
        <GlassPanel className="tools-auto__editor" aria-label="Edit sequence">
          <div className="tools-auto__head">
            <input
              className="tools-field tools-auto__name"
              value={selected.name}
              onChange={(e) => save({ ...selected, name: e.target.value })}
              aria-label="Sequence name"
              maxLength={80}
            />
            {running && run?.id === selected.id ? (
              <Button icon={<Square size={14} />} onClick={() => (stopRef.current = true)}>
                Stop
              </Button>
            ) : (
              <Button
                variant="accent"
                icon={<Play size={16} />}
                onClick={() => start(selected)}
                disabled={!serial || running || selected.steps.length === 0}
                title={!serial ? "Connect your phone to run sequences" : undefined}
              >
                Run
              </Button>
            )}
            <Button icon={<Trash2 size={16} />} onClick={() => setConfirmDelete(true)} aria-label="Delete sequence" disabled={running} />
          </div>

          <RunStatus run={run?.id === selected.id ? run : null} total={selected.steps.length} online={!!serial} />

          <ol className="tools-steps">
            {selected.steps.map((step, i) => (
              <StepRow
                key={i}
                index={i}
                step={step}
                count={selected.steps.length}
                active={running && run?.id === selected.id && run.step === i}
                disabled={running}
                onChange={(next) => save({ ...selected, steps: selected.steps.map((s, j) => (j === i ? next : s)) })}
                onMove={(dir) => {
                  const steps = [...selected.steps];
                  const j = i + dir;
                  [steps[i], steps[j]] = [steps[j], steps[i]];
                  save({ ...selected, steps });
                }}
                onRemove={() => save({ ...selected, steps: selected.steps.filter((_, j) => j !== i) })}
              />
            ))}
          </ol>

          <div className="tools-add-step" role="group" aria-label="Add a step">
            <span className="tools-add-step__label">Add a step</span>
            {KINDS.map((k) => (
              <button
                key={k.kind}
                type="button"
                className="tools-chip"
                title={k.hint}
                disabled={running || selected.steps.length >= 100}
                onClick={() => save({ ...selected, steps: [...selected.steps, newStep(k.kind)] })}
              >
                <Plus size={13} aria-hidden="true" /> {k.label}
              </button>
            ))}
          </div>
        </GlassPanel>
      )}

      <Modal
        open={confirmDelete}
        onClose={() => setConfirmDelete(false)}
        title="Delete this sequence?"
        actions={
          <>
            <Button onClick={() => setConfirmDelete(false)}>Keep it</Button>
            <Button variant="primary" onClick={remove}>
              Delete
            </Button>
          </>
        }
      >
        “{selected?.name || "Untitled"}” and its steps will be removed. This can’t be undone.
      </Modal>
    </div>
  );
}

function RunStatus({
  run,
  total,
  online,
}: {
  run: { step: number; error?: string; done?: boolean } | null;
  total: number;
  online: boolean;
}) {
  if (!online && !run) return <p className="tools-hint">Connect your phone to run this sequence. You can still edit it.</p>;
  if (!run) return null;
  if (run.error)
    return (
      <p className="tools-error" role="alert">
        {run.error}
      </p>
    );
  return (
    <p className="tools-hint" role="status">
      {run.done ? (
        <Badge tone="green" dot>
          Finished all {total} steps
        </Badge>
      ) : (
        <Badge tone="blue" dot>
          Running step {run.step + 1} of {total}
        </Badge>
      )}
    </p>
  );
}

function StepRow({
  index,
  step,
  count,
  active,
  disabled,
  onChange,
  onMove,
  onRemove,
}: {
  index: number;
  step: AutomationStep;
  count: number;
  active: boolean;
  disabled: boolean;
  onChange: (s: AutomationStep) => void;
  onMove: (dir: -1 | 1) => void;
  onRemove: () => void;
}) {
  const label = `Step ${index + 1}`;
  const num = (v: string, max: number) => Math.max(0, Math.min(max, Math.round(Number(v) || 0)));
  return (
    <li className={["tools-step", active && "tools-step--active"].filter(Boolean).join(" ")} aria-label={`${label}: ${describe(step)}`}>
      <span className="tools-step__num tabular" aria-hidden="true">
        {index + 1}
      </span>
      <select
        className="tools-field tools-step__kind"
        value={step.kind}
        onChange={(e) => onChange(newStep(e.target.value as Kind))}
        aria-label={`${label} type`}
        disabled={disabled}
      >
        {KINDS.map((k) => (
          <option key={k.kind} value={k.kind}>
            {k.label}
          </option>
        ))}
      </select>
      <div className="tools-step__fields">
        {step.kind === "tap" && (
          <>
            <label className="tools-inline">
              <span>X</span>
              <input
                className="tools-field tools-field--num tabular"
                type="number"
                min={0}
                value={step.x}
                onChange={(e) => onChange({ ...step, x: num(e.target.value, 20000) })}
                disabled={disabled}
              />
            </label>
            <label className="tools-inline">
              <span>Y</span>
              <input
                className="tools-field tools-field--num tabular"
                type="number"
                min={0}
                value={step.y}
                onChange={(e) => onChange({ ...step, y: num(e.target.value, 20000) })}
                disabled={disabled}
              />
            </label>
          </>
        )}
        {step.kind === "text" && (
          <input
            className="tools-field tools-field--grow"
            value={step.text}
            placeholder="Text to type"
            maxLength={1000}
            onChange={(e) => onChange({ ...step, text: e.target.value })}
            aria-label={`${label} text`}
            disabled={disabled}
          />
        )}
        {step.kind === "keyevent" && (
          <>
            <select
              className="tools-field"
              value={KEYS.some((k) => k.code === step.code) ? step.code : "custom"}
              onChange={(e) => onChange({ ...step, code: e.target.value === "custom" ? "" : e.target.value })}
              aria-label={`${label} key`}
              disabled={disabled}
            >
              {KEYS.map((k) => (
                <option key={k.code} value={k.code}>
                  {k.label}
                </option>
              ))}
              <option value="custom">Other key…</option>
            </select>
            {!KEYS.some((k) => k.code === step.code) && (
              <input
                className="tools-field tools-field--grow"
                value={step.code}
                placeholder="e.g. 26 or KEYCODE_CAMERA"
                maxLength={48}
                onChange={(e) => onChange({ ...step, code: e.target.value.replace(/[^A-Za-z0-9_]/g, "") })}
                aria-label={`${label} key code`}
                disabled={disabled}
              />
            )}
          </>
        )}
        {step.kind === "wait" && (
          <label className="tools-inline">
            <input
              className="tools-field tools-field--num tabular"
              type="number"
              min={0}
              max={60000}
              step={100}
              value={step.ms}
              onChange={(e) => onChange({ ...step, ms: num(e.target.value, 60000) })}
              aria-label={`${label} wait in milliseconds`}
              disabled={disabled}
            />
            <span>ms</span>
          </label>
        )}
        {step.kind === "shell" && (
          <input
            className="tools-field tools-field--grow tools-field--mono"
            value={step.command}
            placeholder="e.g. am start -a android.intent.action.VIEW -d https://example.com"
            onChange={(e) => onChange({ ...step, command: e.target.value })}
            aria-label={`${label} command`}
            spellCheck={false}
            disabled={disabled}
          />
        )}
      </div>
      <div className="tools-step__actions">
        <button type="button" className="tools-icon-btn" onClick={() => onMove(-1)} disabled={disabled || index === 0} aria-label={`Move ${label.toLowerCase()} up`}>
          <ArrowUp size={15} aria-hidden="true" />
        </button>
        <button
          type="button"
          className="tools-icon-btn"
          onClick={() => onMove(1)}
          disabled={disabled || index === count - 1}
          aria-label={`Move ${label.toLowerCase()} down`}
        >
          <ArrowDown size={15} aria-hidden="true" />
        </button>
        <button type="button" className="tools-icon-btn" onClick={onRemove} disabled={disabled} aria-label={`Remove ${label.toLowerCase()}`}>
          <Trash2 size={15} aria-hidden="true" />
        </button>
      </div>
    </li>
  );
}
