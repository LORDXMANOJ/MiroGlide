import type { ReactNode } from "react";

export interface EmptyStateProps {
  icon?: ReactNode;
  title: string;
  description?: ReactNode;
  /** Optional button(s), e.g. a single "Connect a phone". */
  action?: ReactNode;
  /** Extra list of what will appear here (used by placeholder pages). */
  children?: ReactNode;
}

/** Calm, centred message for "nothing here yet" and "not built yet" states. */
export function EmptyState({ icon, title, description, action, children }: EmptyStateProps) {
  return (
    <div className="mg-empty">
      {icon && (
        <div className="mg-empty__icon" aria-hidden="true">
          {icon}
        </div>
      )}
      <h2 className="mg-empty__title">{title}</h2>
      {description && <p className="mg-empty__desc">{description}</p>}
      {children}
      {action && <div className="mg-empty__action">{action}</div>}
    </div>
  );
}
