import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { BellOff, BellRing, LoaderCircle, Phone, PhoneOff, Reply, SendHorizontal, Smartphone, X } from "lucide-react";
import { Button } from "../components";
import { formatShortTime } from "../lib/format";
import {
  notificationsCall,
  notificationsDismiss,
  notificationsMarkRead,
  notificationsOpen,
  notificationsReply,
  notificationsRetry,
} from "../lib/ipc";
import { useNotifications, type PhoneCall, type PhoneNotification } from "../lib/notifications";
import { usePhone } from "../lib/phone";
import { SETTING_KEYS, useSetting } from "../lib/settings";
import { AppIcon } from "../sections/apps/AppTile";
import "./inbox.css";

/** How long new notifications keep their dot once they are on screen. */
const READ_AFTER_MS = 3000;

const errorText = (e: unknown) => String(e).replace(/^Error:\s*/, "");

function groupByApp(items: PhoneNotification[]): PhoneNotification[][] {
  const groups = new Map<string, PhoneNotification[]>();
  for (const n of items) groups.set(n.packageName, [...(groups.get(n.packageName) ?? []), n]);
  return [...groups.values()];
}

function useNow(everyMs: number): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), everyMs);
    return () => window.clearInterval(id);
  }, [everyMs]);
  return now;
}

function ReplyBox({ note, onDone }: { note: PhoneNotification; onDone: () => void }) {
  const [text, setText] = useState("");
  const [state, setState] = useState<"idle" | "sending" | "sent">("idle");
  const [error, setError] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const done = useRef(onDone);
  done.current = onDone;

  useEffect(() => {
    input.current?.focus();
  }, []);
  useEffect(() => {
    if (state !== "sent") return;
    const id = window.setTimeout(() => done.current(), 1400);
    return () => window.clearTimeout(id);
  }, [state]);

  const send = async (e: FormEvent) => {
    e.preventDefault();
    if (!text.trim() || state !== "idle") return;
    setState("sending");
    setError(null);
    try {
      await notificationsReply(note.id, text);
      setState("sent");
    } catch (err) {
      setError(errorText(err));
      setState("idle");
    }
  };

  if (state === "sent")
    return (
      <p className="inbox-reply__sent" role="status">
        Reply sent
      </p>
    );
  return (
    <form className="inbox-reply" onSubmit={send}>
      <input
        ref={input}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key !== "Escape") return;
          e.stopPropagation(); // closes the reply, not the whole panel
          onDone();
        }}
        readOnly={state === "sending"}
        placeholder={`Reply to ${note.title || note.app}`}
        aria-label={`Reply to ${note.title || note.app}`}
        autoComplete="off"
      />
      <button type="submit" aria-label="Send" disabled={!text.trim() || state === "sending"}>
        {state === "sending" ? <LoaderCircle className="inbox-spin" aria-hidden="true" /> : <SendHorizontal aria-hidden="true" />}
      </button>
      {error && (
        <p className="inbox-error" role="alert">
          {error}
        </p>
      )}
    </form>
  );
}

function Note({ n, now }: { n: PhoneNotification; now: number }) {
  const [replying, setReplying] = useState(false);
  const [opening, setOpening] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const replyButton = useRef<HTMLButtonElement>(null);
  const title = n.title || n.app;

  const run = async (action: () => Promise<void>) => {
    setError(null);
    try {
      await action();
    } catch (e) {
      setError(errorText(e));
    }
  };
  const open = async () => {
    if (opening) return;
    setOpening(true);
    await run(() => notificationsOpen(n.id));
    setOpening(false);
  };

  return (
    <li className={["inbox-note", n.unread && "inbox-note--unread"].filter(Boolean).join(" ")}>
      <button type="button" className="inbox-note__open" onClick={() => void open()} aria-busy={opening} title={`Open ${n.app} on this PC`}>
        <span className="inbox-note__head">
          <span className="inbox-note__title">
            {n.unread && <span className="visually-hidden">New: </span>}
            {title}
          </span>
          <time className="inbox-note__time tabular" dateTime={new Date(n.time).toISOString()}>
            {formatShortTime(n.time, now)}
          </time>
        </span>
        <span className="inbox-note__text">{opening ? `Opening ${n.app}…` : n.text}</span>
      </button>
      <span className="inbox-note__actions">
        {n.canReply && (
          <button ref={replyButton} type="button" aria-label={`Reply to ${title}`} title="Reply" aria-expanded={replying} onClick={() => setReplying(true)}>
            <Reply aria-hidden="true" />
          </button>
        )}
        <button type="button" aria-label={`Dismiss ${title}`} title="Dismiss here and on your phone" onClick={() => void run(() => notificationsDismiss([n.id]))}>
          <X aria-hidden="true" />
        </button>
      </span>
      {replying && (
        <ReplyBox
          note={n}
          onDone={() => {
            setReplying(false);
            replyButton.current?.focus();
          }}
        />
      )}
      {error && (
        <p className="inbox-error" role="alert">
          {error}
        </p>
      )}
    </li>
  );
}

function Call({ call }: { call: PhoneCall }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const act = async (action: "answer" | "decline" | "hangUp") => {
    setBusy(true);
    setError(null);
    try {
      await notificationsCall(call.id, action);
    } catch (e) {
      setError(errorText(e));
    }
    setBusy(false);
  };
  const name = call.name || "Unknown caller";
  return (
    <section className={call.ringing ? "inbox-call inbox-call--ringing" : "inbox-call"} aria-label={`Call, ${name}`}>
      <AppIcon app={{ packageName: call.packageName, label: call.app, isSystem: false }} size="sm" />
      <div className="inbox-call__text">
        <h3>{name}</h3>
        <p>{call.ringing ? `Calling you on ${call.app}` : `In a call on ${call.app}`}. You talk on your phone.</p>
      </div>
      <div className="inbox-call__actions">
        {call.ringing && (
          <button type="button" className="inbox-call__answer" disabled={busy} onClick={() => void act("answer")}>
            <Phone aria-hidden="true" /> Answer
          </button>
        )}
        <button type="button" className="inbox-call__end" disabled={busy} onClick={() => void act(call.ringing ? "decline" : "hangUp")}>
          <PhoneOff aria-hidden="true" /> {call.ringing ? "Decline" : "Hang up"}
        </button>
      </div>
      {error && (
        <p className="inbox-error" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}

const NO_MUTED: Record<string, string> = {};

/** What to show when there is nothing to list: why, and what to do about it. */
function Nothing() {
  const { online } = usePhone();
  const { link, message } = useNotifications();
  if (!online)
    return <Blank icon={<Smartphone />} title="No phone connected" text="Notifications show here when your phone is connected." />;
  if (link === "needsAccess" || link === "needsApp")
    return (
      <Blank icon={<BellRing />} title={link === "needsAccess" ? "Allow notification access" : "Update the phone app"} text={message}>
        <Button onClick={() => void notificationsRetry()}>Try again</Button>
      </Blank>
    );
  if (link === "installing") return <Blank icon={<LoaderCircle className="inbox-spin" />} title="Installing the phone app" text={message} />;
  if (link === "waiting") return <Blank icon={<LoaderCircle className="inbox-spin" />} title="Getting your notifications" text="This takes a few seconds." />;
  return <Blank icon={<BellOff />} title="All caught up" text="New notifications from your phone show here." />;
}

function Blank({ icon, title, text, children }: { icon: React.ReactNode; title: string; text?: string | null; children?: React.ReactNode }) {
  return (
    <div className="inbox-blank" role="status">
      <span aria-hidden="true">{icon}</span>
      <h3>{title}</h3>
      {text && <p>{text}</p>}
      {children}
    </div>
  );
}

/** Phone notifications grouped by app: open, reply and dismiss in place. */
export function Inbox({ titleId, children }: { titleId: string; children?: React.ReactNode }) {
  const { items, calls, unread, link } = useNotifications();
  const [quiet, setQuiet] = useSetting(SETTING_KEYS.doNotDisturb, false);
  const [muted, setMuted] = useSetting(SETTING_KEYS.mutedApps, NO_MUTED);
  const { online } = usePhone();
  const now = useNow(30_000);
  const groups = useMemo(() => groupByApp(items), [items]);
  const [error, setError] = useState<string | null>(null);

  // Seen once they have been on screen for a moment, in the window the user is looking at.
  useEffect(() => {
    if (!unread) return;
    const id = window.setInterval(() => {
      if (document.hasFocus() && document.visibilityState === "visible") void notificationsMarkRead();
    }, READ_AFTER_MS);
    return () => window.clearInterval(id);
  }, [unread]);

  const clear = (ids: string[]) => {
    setError(null);
    notificationsDismiss(ids).catch((e) => setError(errorText(e)));
  };

  const toggleMute = (packageName: string, app: string) => {
    const { [packageName]: was, ...others } = muted;
    setMuted(was === undefined ? { ...muted, [packageName]: app } : others);
  };

  return (
    <div className="inbox">
      <header className="inbox__head">
        <h2 id={titleId}>Notifications</h2>
        {items.length > 0 && (
          <button type="button" className="inbox__clear" onClick={() => clear(items.map((n) => n.id))} title="Clears them on your phone too">
            Clear all
          </button>
        )}
        <button
          type="button"
          className="inbox__close"
          aria-label="Do not disturb"
          aria-pressed={quiet}
          title={quiet ? "Pop-ups are off. Click to turn them on." : "Turn off all pop-ups on this PC"}
          onClick={() => setQuiet(!quiet)}
        >
          {quiet ? <BellOff aria-hidden="true" /> : <BellRing aria-hidden="true" />}
        </button>
        {children}
      </header>
      {quiet && <p className="inbox__quiet">Do not disturb is on. Notifications and calls only show in this list.</p>}
      {calls.map((c) => (
        <Call key={c.id} call={c} />
      ))}
      {error && (
        <p className="inbox-error" role="alert">
          {error}
        </p>
      )}
      {items.length > 0 && (link !== "connected" || !online) && (
        <p className="inbox__away" role="status">
          Your phone is away. This list updates when it&rsquo;s back.
        </p>
      )}
      {groups.length === 0 ? (
        <Nothing />
      ) : (
        <div className="inbox__groups">
          {groups.map((notes) => {
            const { packageName, app } = notes[0];
            return (
              <section key={packageName} className="inbox-group" aria-label={app}>
                <header className="inbox-group__head">
                  <AppIcon app={{ packageName, label: app, isSystem: false }} size="xs" />
                  <h3>{app}</h3>
                  {notes.length > 1 && <span className="inbox-group__count tabular">{notes.length}</span>}
                  <button
                    type="button"
                    className="inbox-group__mute"
                    aria-label={`Mute ${app}`}
                    aria-pressed={packageName in muted}
                    title={packageName in muted ? `${app} is muted. Click to allow pop-ups.` : `Mute ${app}: no pop-ups, still in this list`}
                    onClick={() => toggleMute(packageName, app)}
                  >
                    {packageName in muted ? <BellOff aria-hidden="true" /> : <BellRing aria-hidden="true" />}
                  </button>
                </header>
                <ul>
                  {notes.map((n) => (
                    <Note key={n.id} n={n} now={now} />
                  ))}
                </ul>
              </section>
            );
          })}
        </div>
      )}
    </div>
  );
}
