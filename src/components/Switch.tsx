import { forwardRef } from "react";
import { Switch as GlisseSwitch, type SwitchProps as GlisseSwitchProps } from "glisse";

export interface SwitchProps extends GlisseSwitchProps {
  /** Required: what the switch turns on, e.g. "Glide". Read by screen readers. */
  "aria-label": string;
}

/** On/off switch (glisse Liquid Glass switch). Controlled with `checked` + `onCheckedChange`. */
export const Switch = forwardRef<HTMLButtonElement, SwitchProps>(function Switch({ className, ...rest }, ref) {
  return <GlisseSwitch ref={ref} className={["mg-switch", className].filter(Boolean).join(" ")} {...rest} />;
});
