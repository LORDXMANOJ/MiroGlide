import { useEffect, useMemo, useRef, useState } from "react";
import { Button, Modal, SearchField, Switch } from "../../components";
import { AppIcon } from "../apps/AppTile";
import type { GameApp } from "./ipc";

export type Use = "keyboard" | "controller";

/** Shown once per game, before keyboard and mouse or the phone controller work in it. The user decides. */
export function RiskDialog({ game, use, onAccept, onClose }: { game: GameApp; use: Use; onAccept: () => void; onClose: () => void }) {
  const cancel = useRef<HTMLButtonElement>(null);
  // Modal puts the keyboard on the last button; here it belongs on Cancel.
  useEffect(() => cancel.current?.focus(), []);
  return (
    <Modal
      open
      onClose={onClose}
      width={480}
      art={<AppIcon app={{ ...game, isSystem: false }} />}
      title={`${use === "keyboard" ? "Keyboard and mouse" : "Phone controller"} in ${game.label}?`}
      actions={
        <>
          <Button ref={cancel} onClick={onClose}>
            Cancel
          </Button>
          <Button onClick={onAccept}>Turn on for this game</Button>
        </>
      }
    >
      <p>Some online games don't allow this, and could ban your account or phone. Here is what we know:</p>
      <ul className="games-facts">
        <li>Players write in forums that PUBG Mobile and BGMI don't allow a keyboard and mouse on a phone.</li>
        <li>Krafton, the company behind them, bans devices for using third-party tools. MiroGlide may count as one.</li>
        <li>We didn't find an official page for every game, so check the rules of yours.</li>
        <li>Games you play offline are safer.</li>
      </ul>
      <p>It is your choice, and it counts for {use === "keyboard" ? "the phone controller" : "keyboard and mouse"} too.</p>
    </Modal>
  );
}

/** Every app of the phone with a switch: is this a game? */
export function PickGames({ apps, onSet, onClose }: { apps: GameApp[]; onSet: (app: GameApp, isGame: boolean) => void; onClose: () => void }) {
  const [query, setQuery] = useState("");
  const search = useRef<HTMLInputElement>(null);
  useEffect(() => search.current?.focus(), []);
  const q = query.trim().toLowerCase();
  const shown = useMemo(
    () => apps.filter((a) => a.label.toLowerCase().includes(q)).sort((a, b) => a.label.localeCompare(b.label)),
    [apps, q],
  );
  return (
    <Modal open onClose={onClose} width={480} title="Which apps are games?" actions={<Button onClick={onClose}>Done</Button>}>
      <p>Android tells us about most games. Switch on the ones it missed.</p>
      <div className="games-pick__search">
        <SearchField ref={search} value={query} onValueChange={setQuery} placeholder="Search your apps" aria-label="Search your apps" />
      </div>
      <ul className="games-pick" aria-label="Your apps">
        {shown.map((a) => (
          <li key={a.packageName}>
            <AppIcon app={{ ...a, isSystem: false }} size="sm" />
            <span>{a.label}</span>
            <Switch aria-label={`${a.label} is a game`} checked={a.isGame} onCheckedChange={(on) => onSet(a, on)} />
          </li>
        ))}
        {shown.length === 0 && <li className="games-pick__none">No app is called “{query.trim()}”.</li>}
      </ul>
    </Modal>
  );
}
