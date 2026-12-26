import { Search } from "lucide-react";
import { useNav } from "../app/router";
import { SECTIONS, type SectionDef } from "../app/sections";

function NavItem({ s }: { s: SectionDef }) {
  const { section, go } = useNav();
  const active = section === s.id;
  const Icon = s.icon;
  return (
    <li>
      <button
        type="button"
        className={["nav-item", active && "nav-item--active", s.quiet && "nav-item--quiet"].filter(Boolean).join(" ")}
        aria-current={active ? "page" : undefined}
        onClick={() => go(s.id)}
      >
        <Icon className="nav-item__icon" aria-hidden="true" strokeWidth={active ? 2.1 : 1.8} />
        <span>{s.label}</span>
      </button>
    </li>
  );
}

/** Left navigation: search (Ctrl+K), then the 8 sections. Tools and Settings sit at the bottom; Tools is quieter. */
export function Sidebar({ onSearch }: { onSearch: () => void }) {
  const main = SECTIONS.filter((s) => !s.bottom);
  const bottom = SECTIONS.filter((s) => s.bottom);
  return (
    <nav className="sidebar" aria-label="Sections">
      <button type="button" className="sidebar__search" onClick={onSearch} aria-keyshortcuts="Control+K">
        <Search aria-hidden="true" />
        <span>Search</span>
        <kbd>Ctrl K</kbd>
      </button>
      <ul className="sidebar__list">
        {main.map((s) => (
          <NavItem key={s.id} s={s} />
        ))}
      </ul>
      <ul className="sidebar__list sidebar__list--bottom">
        {bottom.map((s) => (
          <NavItem key={s.id} s={s} />
        ))}
      </ul>
    </nav>
  );
}
