import type { HTMLAttributes, ReactNode } from "react";

export type BadgeTone = "neutral" | "green" | "blue" | "amber" | "red";

export interface BadgeProps extends HTMLAttributes<HTMLSpanElement> {
  tone?: BadgeTone;
  /** Small dot before the label (for live states like "Connected"). */
  dot?: boolean;
  icon?: ReactNode;
}

/** Small pill label for states: "Connected by USB", "Coming next", "Wi-Fi ready". */
export function Badge({ tone = "neutral", dot, icon, className, children, ...rest }: BadgeProps) {
  return (
    <span className={["mg-badge", `mg-badge--${tone}`, className].filter(Boolean).join(" ")} {...rest}>
      {dot && <span className="mg-badge__dot" aria-hidden="true" />}
      {icon && (
        <span className="mg-badge__icon" aria-hidden="true">
          {icon}
        </span>
      )}
      {children}
    </span>
  );
}

/** Red count bubble, e.g. unread notifications. Hidden when count is 0. */
export function CountBadge({ count, label }: { count: number; label: string }) {
  if (count <= 0) return null;
  return (
    <span className="mg-count tabular" aria-label={`${count} ${label}`}>
      {count > 99 ? "99+" : count}
    </span>
  );
}
