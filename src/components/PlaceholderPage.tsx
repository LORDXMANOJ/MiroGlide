import type { ReactNode } from "react";
import { PageHeader } from "./PageHeader";
import { GlassPanel } from "./GlassPanel";
import { EmptyState } from "./EmptyState";

export interface PlaceholderPageProps {
  title: string;
  description: string;
  icon: ReactNode;
  /** Plain-language list of what will live on this page. */
  planned: string[];
}

/** Temporary page body for sections that are not built yet. Replace when building the section. */
export function PlaceholderPage({ title, description, icon, planned }: PlaceholderPageProps) {
  return (
    <div className="mg-page">
      <PageHeader title={title} description={description} />
      <GlassPanel className="mg-placeholder" padding="lg">
        <EmptyState icon={icon} title="Being built" description="This part of MiroGlide is on its way. Here is what will live here:">
          <ul className="mg-placeholder__list">
            {planned.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </EmptyState>
      </GlassPanel>
    </div>
  );
}
