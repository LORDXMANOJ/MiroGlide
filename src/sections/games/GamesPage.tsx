import { useCallback, useEffect, useMemo, useRef, useState, type MouseEvent } from "react";
import { AppWindow, Ellipsis, Eraser, Gamepad2, Keyboard, LoaderCircle, Play, Plus, RefreshCw, SlidersHorizontal, Smartphone, X } from "lucide-react";
import { Badge, Button, EmptyState, GlassPanel, Modal, PageHeader, Switch } from "../../components";
import { PcGames } from "./PcGames";
import { useNav } from "../../app/router";
import { usePhone } from "../../lib/phone";
import { desktopList, desktopOpen, onDesktopChanged } from "../../lib/ipc";
import { AppIcon } from "../apps/AppTile";
import { AppMenu, type AppMenuEntry } from "../apps/AppMenu";
import { Editor } from "./Editor";
import { PickGames, RiskDialog, type Use } from "./dialogs";
import { hasKeys } from "./gameMap";
import { gamesAcceptRisk, gamesKeyboard, gamesList, gamesMapSet, gamesSet, gamesStatus, onGamesChanged, type GameApp, type GamesStatus } from "./ipc";
import "../apps/apps.css";
import "./games.css";

/** Last list per phone, so coming back shows the games at once. */
let cache: { serial: string; apps: GameApp[] } | null = null;

const NO_STATUS: GamesStatus = { package: null, keyboard: false, controller: false, warned: [] };
const errorText = (e: unknown) => String(e).replace(/^Error:\s*/, "");

interface Toast {
  text: string;
  bad?: boolean;
  action?: { label: string; run: () => void };
}

function useGames(serial: string | null) {
  const [apps, setApps] = useState<GameApp[] | null>(() => (cache?.serial === serial ? cache.apps : null));
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<GamesStatus>(NO_STATUS);
  const [open, setOpen] = useState<ReadonlySet<string>>(() => new Set());
  const asked = useRef(0);

  const refresh = useCallback(async () => {
    if (!serial) return;
    const turn = ++asked.current; // an older answer must not replace a newer one
    const [list, state, windows] = await Promise.allSettled([gamesList(serial), gamesStatus(), desktopList()]);
    if (turn !== asked.current) return;
    if (list.status === "fulfilled") {
      cache = { serial, apps: list.value };
      setApps(list.value);
      setError(null);
    } else setError(errorText(list.reason));
    if (state.status === "fulfilled") setStatus(state.value);
    if (windows.status === "fulfilled") setOpen(new Set(windows.value.filter((w) => w.serial === serial).map((w) => w.packageName)));
  }, [serial]);

  useEffect(() => {
    setApps(cache && cache.serial === serial ? cache.apps : null);
    setStatus(NO_STATUS);
    setOpen(new Set());
    setError(null);
    void refresh();
    const stops = [onGamesChanged(() => void refresh()), onDesktopChanged(() => void refresh())];
    return () => {
      asked.current++;
      stops.forEach((s) => void s.then((stop) => stop()));
    };
  }, [serial, refresh]);

  return { apps, error, status, open, refresh };
}

/** The phone's games: play them in a window, with the phone or keyboard and mouse as controller. */
export function GamesPage() {
  const { phone, online, loaded } = usePhone();
  const { go, params } = useNav();
  const serial = online && phone ? phone.serial : null;
  const { apps, error, status, open, refresh } = useGames(serial);

  const [opening, setOpening] = useState<ReadonlySet<string>>(() => new Set());
  const [editing, setEditing] = useState<GameApp | null>(null);
  const [picking, setPicking] = useState(false);
  const [risk, setRisk] = useState<{ app: GameApp; use: Use } | null>(null);
  const [erase, setErase] = useState<GameApp | null>(null);
  const [menu, setMenu] = useState<{ app: GameApp; at: { x: number; y: number } } | null>(null);
  const [toast, setToast] = useState<Toast | null>(null);
  const showError = useCallback((text: string) => setToast({ text, bad: true }), []);

  useEffect(() => {
    if (!toast) return;
    const id = window.setTimeout(() => setToast(null), toast.action ? 9000 : 5000);
    return () => window.clearTimeout(id);
  }, [toast]);

  const games = useMemo(() => apps?.filter((a) => a.isGame) ?? null, [apps]);
  const now = apps?.find((a) => a.packageName === status.package) ?? null;

  // go("games", { edit: "com.some.game" }) opens the editor.
  const seen = useRef<object | null>(null);
  useEffect(() => {
    if (!apps || !params.edit || seen.current === params) return;
    seen.current = params;
    setEditing(apps.find((a) => a.packageName === params.edit) ?? null);
  }, [apps, params]);

  // Keep what the editor shows up to date; without a phone it keeps the last answer.
  useEffect(() => setEditing((e) => (e && apps?.find((a) => a.packageName === e.packageName)) ?? e), [apps]);

  const attempt = async (what: () => Promise<unknown>) => {
    try {
      await what();
      await refresh();
      return true;
    } catch (e) {
      setToast({ text: errorText(e), bad: true });
      void refresh();
      return false;
    }
  };

  const openGame = async (app: GameApp) => {
    if (!serial) return;
    setOpening((s) => new Set(s).add(app.packageName));
    try {
      await desktopOpen(serial, app.packageName, app.label);
      await refresh();
    } finally {
      setOpening((s) => new Set([...s].filter((p) => p !== app.packageName)));
    }
  };
  const play = (app: GameApp) => void openGame(app).catch((e) => setToast({ text: errorText(e), bad: true }));

  const setKeyboard = (app: GameApp, on: boolean) => {
    if (on && !status.warned.includes(app.packageName)) setRisk({ app, use: "keyboard" });
    else void attempt(() => gamesKeyboard(app.packageName, on));
  };
  const setGame = async (app: GameApp, isGame: boolean, tell = false) => {
    const ok = await attempt(() => gamesSet(app.packageName, isGame));
    if (ok && tell) setToast({ text: `${app.label} is no longer listed as a game.`, action: { label: "Undo", run: () => void setGame(app, true) } });
  };

  const menuItems = (app: GameApp): AppMenuEntry[] => [
    { label: open.has(app.packageName) ? "Show window" : "Play", icon: open.has(app.packageName) ? <AppWindow size={16} /> : <Play size={16} />, onSelect: () => play(app) },
    { label: app.map ? "Edit controls" : "Set controls", icon: <SlidersHorizontal size={16} />, onSelect: () => setEditing(app) },
    "separator",
    { label: "Remove controls…", icon: <Eraser size={16} />, disabled: !app.map, hint: "None are set", onSelect: () => setErase(app) },
    { label: "This is not a game", icon: <X size={16} />, onSelect: () => void setGame(app, false, true) },
  ];

  // ---------- body ----------
  let body;
  if (!loaded) body = null;
  else if (!serial)
    body = (
      <GlassPanel padding="lg" className="games-empty">
        <EmptyState
          icon={<Smartphone />}
          title="Connect your phone to see its games"
          description="Plug your phone in with a USB cable, or connect over Wi-Fi."
          action={<Button onClick={() => go("home")}>How to connect</Button>}
        />
      </GlassPanel>
    );
  else if (!games && error)
    body = (
      <GlassPanel padding="lg" className="games-empty">
        <EmptyState
          icon={<Gamepad2 />}
          title="Couldn't read your phone's games"
          description={error}
          action={
            <Button icon={<RefreshCw size={16} />} onClick={() => void refresh()}>
              Try again
            </Button>
          }
        />
      </GlassPanel>
    );
  else if (!games)
    body = (
      <ul className="games-grid" aria-busy="true" aria-label="Loading your games">
        {Array.from({ length: 6 }, (_, i) => (
          <li key={i} className="games-card games-card--loading" />
        ))}
      </ul>
    );
  else if (!games.length)
    body = (
      <GlassPanel padding="lg" className="games-empty">
        <EmptyState
          icon={<Gamepad2 />}
          title="No games found on your phone"
          description="Install a game on your phone and it shows up here. If one is missing, choose it from your apps."
          action={<Button onClick={() => setPicking(true)}>Choose from my apps</Button>}
        />
      </GlassPanel>
    );
  else
    body = (
      <ul className="games-grid" aria-label={now ? "Your other games" : "Your phone's games"}>
        {games.filter((app) => app !== now).map((app) => (
          <GameCard
            key={app.packageName}
            app={app}
            open={open.has(app.packageName)}
            opening={opening.has(app.packageName)}
            onPlay={() => play(app)}
            onEdit={() => setEditing(app)}
            onKeyboard={(on) => setKeyboard(app, on)}
            onMenu={(at) => setMenu({ app, at })}
          />
        ))}
      </ul>
    );

  return (
    <div className="mg-page games">
      <PageHeader
        title="Games"
        description="Play your phone's games in a window. Use your phone as the controller, or your keyboard and mouse."
        actions={
          games?.length ? (
            <Button icon={<Plus size={16} />} onClick={() => setPicking(true)}>
              Choose games
            </Button>
          ) : undefined
        }
      />

      {serial && now && <NowPlaying app={now} status={status} onShow={() => play(now)} onEdit={() => setEditing(now)} onKeyboard={(on) => setKeyboard(now, on)} onMenu={(at) => setMenu({ app: now, at })} onReadRisk={() => setRisk({ app: now, use: "controller" })} />}
      {body}
      {loaded && <PcGames onError={showError} />}

      {menu && <AppMenu at={menu.at} label={`${menu.app.label} options`} items={menuItems(menu.app)} onClose={() => setMenu(null)} />}
      {picking && apps && <PickGames apps={apps} onSet={(a, on) => void setGame(a, on)} onClose={() => setPicking(false)} />}
      {risk && (
        <RiskDialog
          game={risk.app}
          use={risk.use}
          onClose={() => setRisk(null)}
          onAccept={() => {
            const { app, use } = risk;
            setRisk(null);
            void attempt(async () => {
              await gamesAcceptRisk(app.packageName);
              if (use === "keyboard") await gamesKeyboard(app.packageName, true);
            });
          }}
        />
      )}
      <Modal
        open={erase !== null}
        onClose={() => setErase(null)}
        title={erase ? `Remove the controls for ${erase.label}?` : ""}
        actions={
          <>
            <Button onClick={() => setErase(null)}>Cancel</Button>
            <Button
              destructive
              onClick={() => {
                const app = erase;
                setErase(null);
                if (app) void attempt(() => gamesMapSet(app.packageName, null));
              }}
            >
              Remove
            </Button>
          </>
        }
      >
        <p>The phone controller and keyboard and mouse won't work in this game until you set new ones.</p>
      </Modal>

      {editing && (
        <Editor
          game={editing}
          serial={serial}
          running={open.has(editing.packageName) || status.package === editing.packageName}
          onPlay={() => openGame(editing)}
          onSaved={() => void refresh()}
          onClose={() => setEditing(null)}
        />
      )}

      <div className="apps-toast-region" role="status" aria-live="polite">
        {toast && (
          <div className={toast.bad ? "apps-toast apps-toast--error" : "apps-toast"}>
            <span>{toast.text}</span>
            {toast.action && (
              <button
                type="button"
                className="apps-toast__action"
                onClick={() => {
                  toast.action?.run();
                  setToast(null);
                }}
              >
                {toast.action.label}
              </button>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

function MoreButton({ app, onMenu }: { app: GameApp; onMenu: (at: { x: number; y: number }) => void }) {
  const show = (e: MouseEvent<HTMLButtonElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    onMenu({ x: r.left, y: r.bottom + 4 });
  };
  return (
    <button type="button" className="games-iconbtn" aria-label={`More for ${app.label}`} aria-haspopup="menu" onClick={show}>
      <Ellipsis size={16} aria-hidden="true" />
    </button>
  );
}

const icon = (app: GameApp) => <AppIcon app={{ ...app, isSystem: false }} />;

interface NowProps extends Omit<CardProps, "open" | "opening" | "onPlay"> {
  status: GamesStatus;
  onShow: () => void;
  /** The phone controller is open, but the ban warning wasn't accepted yet. */
  onReadRisk: () => void;
}

/** The game that is open right now, and what controls it. */
function NowPlaying({ app, status, onShow, onEdit, onKeyboard, onMenu, onReadRisk }: NowProps) {
  const ready = hasKeys(app.map);
  const accepted = status.warned.includes(app.packageName);
  const controls = !!app.map?.controls.length;
  const padWorks = status.controller && accepted && controls;
  return (
    <GlassPanel as="section" className="games-now" aria-label={`${app.label} is open`}>
      <div className="games-now__game">
        {icon(app)}
        <div>
          <p className="games-now__eyebrow">Open now</p>
          <h2>{app.label}</h2>
        </div>
        <Button icon={<AppWindow size={16} />} onClick={onShow}>
          Show window
        </Button>
        <Button onClick={onEdit}>{app.map ? "Edit controls" : "Set controls"}</Button>
        <MoreButton app={app} onMenu={onMenu} />
      </div>
      <div className="games-now__signs" role="group" aria-label="What controls the game">
        <div className="games-sign">
          <span className={status.keyboard ? "mg-icon mg-icon--on" : "mg-icon"} aria-hidden="true">
            <Keyboard />
          </span>
          <div role="status">
            <h3>
              Keyboard + mouse <Badge tone={status.keyboard ? "blue" : "neutral"}>{status.keyboard ? "On" : "Off"}</Badge>
            </h3>
            <p>
              {ready ? (
                status.keyboard ? (
                  <>
                    <kbd>F8</kbd> turns it off and on while you play
                  </>
                ) : (
                  <>
                    Turn it on here. <kbd>F8</kbd> pauses it while you play
                  </>
                )
              ) : (
                "Set the controls first"
              )}
            </p>
          </div>
          {ready && <Switch aria-label={`Keyboard and mouse in ${app.label}`} checked={status.keyboard} onCheckedChange={onKeyboard} />}
        </div>
        <div className="games-sign">
          <span className={padWorks ? "mg-icon mg-icon--on" : "mg-icon"} aria-hidden="true">
            <Gamepad2 />
          </span>
          <div role="status">
            <h3>
              Phone controller <Badge tone={padWorks ? "blue" : status.controller ? "amber" : "neutral"}>{padWorks ? "On" : status.controller ? "Waiting" : "Off"}</Badge>
            </h3>
            <p>
              {!controls
                ? "Set the controls first"
                : !status.controller
                  ? "Tap “Play with phone controller” on your phone"
                  : accepted
                    ? "Your phone is the controller now"
                    : "It works after you read about bans in games"}
            </p>
          </div>
          {status.controller && !accepted && <Button onClick={onReadRisk}>Read</Button>}
        </div>
      </div>
    </GlassPanel>
  );
}

interface CardProps {
  app: GameApp;
  open: boolean;
  opening: boolean;
  onPlay: () => void;
  onEdit: () => void;
  onKeyboard: (on: boolean) => void;
  onMenu: (at: { x: number; y: number }) => void;
}

function GameCard({ app, open, opening, onPlay, onEdit, onKeyboard, onMenu }: CardProps) {
  const ready = hasKeys(app.map);
  const count = app.map?.controls.length ?? 0;
  const { keyboard, controller } = app;
  return (
    <li
      className="games-card"
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu({ x: e.clientX, y: e.clientY });
      }}
    >
      <div className="games-card__top">
        {icon(app)}
        <div className="games-card__name">
          <h2 title={app.label}>{app.label}</h2>
          <p>{count ? `${count} ${count === 1 ? "control" : "controls"} set` : "No controls set"}</p>
        </div>
        <MoreButton app={app} onMenu={onMenu} />
      </div>
      <dl className="games-card__signs">
        <div className={ready ? undefined : "games-card__off"}>
          <dt>
            <Keyboard size={16} aria-hidden="true" /> Keyboard + mouse
          </dt>
          <dd>
            <span className={keyboard ? "games-on" : undefined}>{ready ? (keyboard ? "On" : "Off") : "Needs controls"}</span>
            {ready && <Switch aria-label={`Keyboard and mouse in ${app.label}`} checked={keyboard} onCheckedChange={onKeyboard} />}
          </dd>
        </div>
        <div>
          <dt>
            <Gamepad2 size={16} aria-hidden="true" /> Phone controller
          </dt>
          <dd>
            <span className={controller ? "games-on" : undefined}>{controller ? "On" : "Off"}</span>
          </dd>
        </div>
      </dl>
      <div className="games-card__actions">
        <Button icon={opening ? <LoaderCircle size={16} className="games-spin" /> : open ? <AppWindow size={16} /> : <Play size={16} />} disabled={opening} onClick={onPlay} aria-label={`${open ? "Show" : "Play"} ${app.label}`}>
          {opening ? "Opening…" : open ? "Show" : "Play"}
        </Button>
        <Button onClick={onEdit} aria-label={`${count ? "Edit" : "Set"} controls for ${app.label}`}>
          {count ? "Edit controls" : "Set controls"}
        </Button>
      </div>
    </li>
  );
}
