/**
 * First-run pop-ups (DESIGN.md "First run" step 4). UI only - wiring comes later:
 * the caller decides when to open them (after the phone connects and the companion app
 * is installed) and saves SETTING_KEYS.glidePopupSeen / wirelessPopupSeen.
 */
import { Wifi } from "lucide-react";
import { Button, Modal } from "../../components";

/** Small PC → phone drawing for the Glide pop-up. */
function GlideArt() {
  return (
    <svg width="150" height="62" viewBox="0 0 150 62" aria-hidden="true" className="popup-art">
      <rect x="2" y="6" width="80" height="50" rx="7" fill="rgba(255,255,255,.08)" stroke="rgba(255,255,255,.5)" strokeWidth="2" />
      <path className="popup-art__arrow" d="M58 31 h40 m-7 -7 l7 7 l-7 7" fill="none" stroke="var(--accent)" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" />
      <path d="M50 22 v16 l4.5 -4 l3 6.5 l3 -1.4 l-3 -6.3 h6 z" fill="#fff" />
      <rect x="114" y="4" width="32" height="54" rx="7" fill="var(--accent-soft)" stroke="var(--accent)" strokeWidth="2" />
    </svg>
  );
}

export interface GlidePopupProps {
  open: boolean;
  /** "Got it". */
  onDone: () => void;
  /** "Change settings": open Control › Glide. */
  onChangeSettings: () => void;
  /** Which edge Glide uses, in words: "right". */
  edge?: string;
}

export function GlidePopup({ open, onDone, onChangeSettings, edge = "right" }: GlidePopupProps) {
  return (
    <Modal
      open={open}
      onClose={onDone}
      eyebrow="Step 1 of 2"
      art={<GlideArt />}
      title="Glide is on"
      actions={
        <>
          <Button onClick={onChangeSettings}>Change settings</Button>
          <Button variant="primary" onClick={onDone}>
            Got it
          </Button>
        </>
      }
    >
      <p>
        Push your mouse off the <b>{edge} edge</b> of the screen to use your phone. Press <b>Ctrl+Alt+Esc</b> anytime to get
        your mouse back.
      </p>
    </Modal>
  );
}

export interface WirelessPopupProps {
  open: boolean;
  /** "Turn on". */
  onTurnOn: () => void;
  /** "Skip": leave it off (can be turned on later from the Home tile). */
  onSkip: () => void;
  /** Disable "Turn on" while it is being set up. */
  busy?: boolean;
}

export function WirelessPopup({ open, onTurnOn, onSkip, busy }: WirelessPopupProps) {
  return (
    <Modal
      open={open}
      onClose={onSkip}
      eyebrow="Step 2 of 2"
      art={
        <span className="popup-icon popup-icon--blue" aria-hidden="true">
          <Wifi size={28} />
        </span>
      }
      title="Wireless is ready"
      actions={
        <>
          <Button onClick={onSkip}>Skip</Button>
          <Button variant="primary" onClick={onTurnOn} disabled={busy}>
            {busy ? "Turning on…" : "Turn on"}
          </Button>
        </>
      }
    >
      <p>Unplug the cable anytime. Your phone keeps working over Wi-Fi while it and this PC share a network.</p>
    </Modal>
  );
}
