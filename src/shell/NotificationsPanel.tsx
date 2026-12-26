import { Inbox } from "./Inbox";
import { SidePanel } from "./SidePanel";

/** All phone notifications, beside the info bar. */
export function NotificationsPanel({ onClose }: { onClose: () => void }) {
  return (
    <SidePanel titleId="inbox-panel-title" opener=".infobar__bell" closeLabel="Close notifications" onClose={onClose}>
      {(closeButton) => <Inbox titleId="inbox-panel-title">{closeButton}</Inbox>}
    </SidePanel>
  );
}
