import type { ReactNode } from "react";

export interface PageHeaderProps {
  title: string;
  /** One plain sentence about what this page is for. */
  description?: ReactNode;
  /** Buttons shown on the right (keep to one or two). */
  actions?: ReactNode;
}

/** Title row at the top of every section page. Renders the page's single <h1>. */
export function PageHeader({ title, description, actions }: PageHeaderProps) {
  return (
    <header className="mg-page-header">
      <div className="mg-page-header__text">
        <h1>{title}</h1>
        {description && <p>{description}</p>}
      </div>
      {actions && <div className="mg-page-header__actions">{actions}</div>}
    </header>
  );
}
