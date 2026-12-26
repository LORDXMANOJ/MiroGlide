import { Smartphone } from "lucide-react";
import { Button, EmptyState, GlassPanel } from "../../components";
import { useNav } from "../../app/router";

/** Shown in a tool tab when no phone is connected. */
export function NeedsPhone({ tool }: { tool: string }) {
  const { go } = useNav();
  return (
    <GlassPanel className="tools-empty" padding="lg">
      <EmptyState
        icon={<Smartphone />}
        title="Connect your phone first"
        description={`${tool} works with a connected phone. Plug it in with a USB cable, or connect over Wi-Fi.`}
        action={<Button onClick={() => go("connect")}>Open Connect</Button>}
      />
    </GlassPanel>
  );
}
