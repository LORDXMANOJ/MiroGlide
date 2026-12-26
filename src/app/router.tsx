/**
 * Tiny state-based router. No URLs: the app has one window and seven sections.
 *
 *   const { section, go } = useNav();
 *   go("control");                 // open a section
 *   go("files", { tab: "photos" }); // with an optional parameter the page can read
 */
import { createContext, useCallback, useContext, useMemo, useState, type ReactNode } from "react";
import type { SectionId } from "./sections";

export type NavParams = Record<string, string>;

interface NavContextValue {
  section: SectionId;
  params: NavParams;
  go: (section: SectionId, params?: NavParams) => void;
}

const NavContext = createContext<NavContextValue | null>(null);

export function NavProvider({ initial = "home", children }: { initial?: SectionId; children: ReactNode }) {
  const [state, setState] = useState<{ section: SectionId; params: NavParams }>({ section: initial, params: {} });
  const go = useCallback((section: SectionId, params: NavParams = {}) => setState({ section, params }), []);
  const value = useMemo(() => ({ ...state, go }), [state, go]);
  return <NavContext.Provider value={value}>{children}</NavContext.Provider>;
}

export function useNav(): NavContextValue {
  const ctx = useContext(NavContext);
  if (!ctx) throw new Error("useNav must be used inside <NavProvider>");
  return ctx;
}
