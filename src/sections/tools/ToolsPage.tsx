import { useRef, type KeyboardEvent, type ReactNode } from "react";
import { Blocks, Cpu, ScrollText, Smartphone, SquareTerminal, Workflow } from "lucide-react";
import { PageHeader } from "../../components";
import { useSetting } from "../../lib/settings";
import { usePhone } from "../../lib/phone";
import { LogsTab } from "./LogsTab";
import { TerminalTab } from "./TerminalTab";
import { InspectorTab } from "./InspectorTab";
import { AutomationTab } from "./AutomationTab";
import { PhoneControlsTab } from "./PhoneControlsTab";
import { PluginsTab } from "./PluginsTab";
import { NeedsPhone } from "./NeedsPhone";
import "./tools.css";

type TabId = "logs" | "terminal" | "inspector" | "automation" | "controls" | "plugins";

const TABS: { id: TabId; label: string; icon: ReactNode; needsPhone: boolean }[] = [
  { id: "logs", label: "Logs", icon: <ScrollText />, needsPhone: true },
  { id: "terminal", label: "Terminal", icon: <SquareTerminal />, needsPhone: true },
  { id: "inspector", label: "Inspector", icon: <Cpu />, needsPhone: true },
  { id: "automation", label: "Automation", icon: <Workflow />, needsPhone: false },
  { id: "controls", label: "Phone controls", icon: <Smartphone />, needsPhone: true },
  { id: "plugins", label: "Plugins", icon: <Blocks />, needsPhone: false },
];

/** Tools: the developer area. Calm tabs, one tool at a time. */
export function ToolsPage() {
  const [saved, setTab] = useSetting<string>("tools.tab", "logs");
  const tab = (TABS.find((t) => t.id === saved) ?? TABS[0]).id;
  const { phone, online } = usePhone();
  const serial = online && phone ? phone.serial : null;
  const tabRefs = useRef<(HTMLButtonElement | null)[]>([]);

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const i = TABS.findIndex((t) => t.id === tab);
    let next = -1;
    if (e.key === "ArrowRight") next = (i + 1) % TABS.length;
    else if (e.key === "ArrowLeft") next = (i - 1 + TABS.length) % TABS.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = TABS.length - 1;
    if (next < 0) return;
    e.preventDefault();
    setTab(TABS[next].id);
    tabRefs.current[next]?.focus();
  };

  const current = TABS.find((t) => t.id === tab)!;
  let body: ReactNode;
  if (current.needsPhone && !serial) body = <NeedsPhone tool={current.label} />;
  else if (tab === "logs") body = <LogsTab serial={serial!} />;
  else if (tab === "terminal") body = <TerminalTab serial={serial!} />;
  else if (tab === "inspector") body = <InspectorTab serial={serial!} />;
  else if (tab === "automation") body = <AutomationTab serial={serial} />;
  else if (tab === "controls") body = <PhoneControlsTab serial={serial!} />;
  else body = <PluginsTab />;

  return (
    <div className="mg-page tools">
      <PageHeader title="Tools" description="Developer tools for people who want to look under the hood of their phone." />
      <div className="tools-tabs" role="tablist" aria-label="Tools" onKeyDown={onKeyDown}>
        {TABS.map((t, i) => (
          <button
            key={t.id}
            ref={(el) => {
              tabRefs.current[i] = el;
            }}
            type="button"
            role="tab"
            id={`tools-tab-${t.id}`}
            aria-selected={t.id === tab}
            aria-controls="tools-panel"
            tabIndex={t.id === tab ? 0 : -1}
            className="tools-tab"
            onClick={() => setTab(t.id)}
          >
            <span className="tools-tab__icon" aria-hidden="true">
              {t.icon}
            </span>
            {t.label}
          </button>
        ))}
      </div>
      <div id="tools-panel" className="tools-panel" role="tabpanel" aria-labelledby={`tools-tab-${tab}`} key={tab}>
        {body}
      </div>
    </div>
  );
}
