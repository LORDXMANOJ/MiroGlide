import { Blocks } from "lucide-react";
import { EmptyState, GlassPanel } from "../../components";

/** Plugins are not built yet. Say so plainly; no made-up listings. */
export function PluginsTab() {
  return (
    <GlassPanel className="tools-empty" padding="lg">
      <EmptyState
        icon={<Blocks />}
        title="Plugins are coming later"
        description="Plugins will let you add your own tools to MiroGlide. They are not available yet, so there is nothing to install here for now."
      />
    </GlassPanel>
  );
}
