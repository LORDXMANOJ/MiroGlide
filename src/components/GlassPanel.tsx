import { forwardRef, type HTMLAttributes } from "react";

export interface GlassPanelProps extends HTMLAttributes<HTMLElement> {
  /** `strong` is a little brighter, for pop-ups and focus cards. */
  tone?: "default" | "strong";
  /** Inner padding: none, sm (12), md (20, default), lg (28). */
  padding?: "none" | "sm" | "md" | "lg";
  /** Render as a different element, e.g. "section" or "article". */
  as?: "div" | "section" | "article" | "aside";
}

/** Frosted glass surface: the base for cards, panels and pop-ups. */
export const GlassPanel = forwardRef<HTMLElement, GlassPanelProps>(function GlassPanel(
  { tone = "default", padding = "md", as: Tag = "div", className, ...rest },
  ref,
) {
  const cls = ["mg-glass", `mg-glass--pad-${padding}`, tone === "strong" && "mg-glass--strong", className]
    .filter(Boolean)
    .join(" ");
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  return <Tag ref={ref as any} className={cls} {...rest} />;
});
