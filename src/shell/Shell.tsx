import { useCallback, useEffect, useRef, useState } from "react";
import { useNav } from "../app/router";
import { SECTIONS } from "../app/sections";
import { TitleBar } from "./TitleBar";
import { Sidebar } from "./Sidebar";
import { InfoBar, type InfoPanel } from "./InfoBar";
import { NotificationsPanel } from "./NotificationsPanel";
import { SoundPanel } from "./SoundPanel";
import { CommandPalette } from "./CommandPalette";
import { deskOpen } from "../lib/ipc";

/** App frame: title bar, sidebar, the current section, and the right info bar. */
export function Shell() {
  const { section, go } = useNav();
  const [panel, setPanel] = useState<InfoPanel | null>(null);
  const [palette, setPalette] = useState(false);
  const hidePanel = useCallback(() => setPanel(null), []);
  const togglePanel = useCallback((p: InfoPanel) => setPanel((open) => (open === p ? null : p)), []);
  const mainRef = useRef<HTMLElement>(null);
  const current = SECTIONS.find((s) => s.id === section) ?? SECTIONS[0];
  const Page = current.page;

  // New section: scroll to top and move focus to the content for keyboard/screen-reader users.
  const first = useRef(true);
  useEffect(() => {
    mainRef.current?.scrollTo({ top: 0 });
    if (first.current) {
      first.current = false;
      return;
    }
    mainRef.current?.focus({ preventScroll: true });
  }, [section]);

  // Ctrl+K search, Ctrl+D desktop, Ctrl+I notifications, Ctrl+M sound, Ctrl+1..8 sections.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey || e.shiftKey || e.metaKey) return;
      const key = e.key.toLowerCase();
      const target = SECTIONS[Number(key) - 1];
      if (!["k", "d", "i", "m"].includes(key) && !target) return;
      e.preventDefault();
      if (key === "k" && document.querySelector(".palette")) return setPalette(false);
      if (document.querySelector('[aria-modal="true"]')) return; // a pop-up is open
      if (key === "k") setPalette(true);
      else if (key === "d") void deskOpen();
      else if (key === "i") togglePanel("inbox");
      else if (key === "m") togglePanel("sound");
      else go(target.id);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [go, togglePanel]);

  return (
    <div className="app">
      <TitleBar />
      <div className="app__body">
        <Sidebar onSearch={() => setPalette(true)} />
        <main ref={mainRef} className="app__main" tabIndex={-1} aria-label={current.label}>
          <div className="app__page" key={current.id}>
            <Page />
          </div>
        </main>
      </div>
      {panel === "inbox" && <NotificationsPanel onClose={hidePanel} />}
      {panel === "sound" && <SoundPanel onClose={hidePanel} />}
      <InfoBar panel={panel} onToggle={togglePanel} />
      {palette && <CommandPalette onClose={() => setPalette(false)} onShowPanel={setPanel} />}
    </div>
  );
}
