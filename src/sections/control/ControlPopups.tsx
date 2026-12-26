/**
 * First-run pop-ups driven by the Control controller:
 *  - "Tap Allow on your phone" while the phone shows its "Display over other apps" page,
 *  - "Glide is on" (once ever) after Glide first starts.
 * Rendered by Home and Control (one page is visible at a time).
 */
import { Smartphone } from "lucide-react";
import { Button, Modal } from "../../components";
import { useNav } from "../../app/router";
import { SETTING_KEYS, useSetting } from "../../lib/settings";
import { GlidePopup } from "../home/FirstRunPopups";
import { control, describeEdges, useControl } from "./controller";

export function ControlPopups() {
  const c = useControl();
  const { go, section } = useNav();
  const [seen, setSeen] = useSetting<boolean>(SETTING_KEYS.glidePopupSeen, false);

  const tapAllow = c.setup.kind === "tapAllow" && !control.allowPopupDismissed;
  const glideOn = !tapAllow && c.startedOnce && c.status.running && !seen;

  return (
    <>
      <Modal
        open={tapAllow}
        onClose={() => control.dismissTapAllow()}
        art={
          <span className="popup-icon popup-icon--blue" aria-hidden="true">
            <Smartphone size={28} />
          </span>
        }
        title="Tap Allow on your phone"
        actions={
          <Button variant="primary" onClick={() => control.dismissTapAllow()}>
            OK
          </Button>
        }
      >
        <p>
          Your phone is showing <b>Display over other apps</b>. Turn it on for <b>MirrorForge Companion</b> so Glide can show
          its cursor there. This closes by itself when it&rsquo;s done.
        </p>
      </Modal>
      <GlidePopup
        open={glideOn}
        edge={describeEdges(c.prefs.edges, true).replace(/ edge$/, "")}
        onDone={() => setSeen(true)}
        onChangeSettings={() => {
          setSeen(true);
          if (section !== "control") go("control", { focus: "glide" });
        }}
      />
    </>
  );
}
