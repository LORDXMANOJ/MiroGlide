/**
 * The 8 sections of MiroGlide (see docs/DESIGN.md). The sidebar and router read this list.
 * To change a section's page, edit its folder under src/sections/<id>/.
 */
import type { ComponentType } from "react";
import { FolderOpen, Gamepad2, House, LayoutGrid, Link2, MousePointer2, Settings, Wrench, type LucideIcon } from "lucide-react";
import { HomePage } from "../sections/home/HomePage";
import { AppsPage } from "../sections/apps/AppsPage";
import { GamesPage } from "../sections/games/GamesPage";
import { ControlPage } from "../sections/control/ControlPage";
import { FilesPage } from "../sections/files/FilesPage";
import { ConnectPage } from "../sections/connect/ConnectPage";
import { ToolsPage } from "../sections/tools/ToolsPage";
import { SettingsPage } from "../sections/settings/SettingsPage";

export type SectionId = "home" | "apps" | "games" | "control" | "files" | "connect" | "tools" | "settings";

export interface SectionDef {
  id: SectionId;
  label: string;
  icon: LucideIcon;
  page: ComponentType;
  /** Developer area: shown smaller and quieter in the sidebar. */
  quiet?: boolean;
  /** Pinned to the bottom group of the sidebar. */
  bottom?: boolean;
}

export const SECTIONS: SectionDef[] = [
  { id: "home", label: "Home", icon: House, page: HomePage },
  { id: "apps", label: "Apps", icon: LayoutGrid, page: AppsPage },
  { id: "games", label: "Games", icon: Gamepad2, page: GamesPage },
  { id: "control", label: "Control", icon: MousePointer2, page: ControlPage },
  { id: "files", label: "Files & Media", icon: FolderOpen, page: FilesPage },
  { id: "connect", label: "Connect", icon: Link2, page: ConnectPage },
  { id: "tools", label: "Tools", icon: Wrench, page: ToolsPage, quiet: true, bottom: true },
  { id: "settings", label: "Settings", icon: Settings, page: SettingsPage, bottom: true },
];
