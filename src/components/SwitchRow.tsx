import type { ReactNode } from "react";
import { Switch } from "./Switch";

export interface SwitchRowProps {
  icon: ReactNode;
  title: string;
  /** Where it stands right now, in a few words. */
  status?: ReactNode;
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  disabled?: boolean;
}

/** One feature with its on/off switch, for short lists (Home). */
export function SwitchRow({ icon, title, status, checked, onCheckedChange, disabled }: SwitchRowProps) {
  return (
    <div className="mg-switch-row">
      <span className={["mg-icon", checked && "mg-icon--on"].filter(Boolean).join(" ")} aria-hidden="true">
        {icon}
      </span>
      <div className="mg-switch-row__text">
        <h3>{title}</h3>
        {status && <p>{status}</p>}
      </div>
      <Switch aria-label={title} checked={checked} onCheckedChange={onCheckedChange} disabled={disabled} />
    </div>
  );
}
