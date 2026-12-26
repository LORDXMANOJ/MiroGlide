import { forwardRef, type ReactNode } from "react";
import { Button as GlisseButton, type ButtonProps as GlisseButtonProps } from "glisse";

export interface ButtonProps extends Omit<GlisseButtonProps, "variant"> {
  /**
   * primary: white pill, the one main action on a screen.
   * secondary: clear glass (default).
   * accent: blue fill, for an action that turns something on.
   */
  variant?: "primary" | "secondary" | "accent";
  size?: "md" | "lg";
  icon?: ReactNode;
}

/**
 * Button built on glisse's Liquid Glass button. Icon-only buttons must have `aria-label`.
 */
export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { variant = "secondary", size = "md", className, type = "button", ...rest },
  ref,
) {
  const cls = ["mg-btn", `mg-btn--${variant}`, size === "lg" && "mg-btn--lg", className].filter(Boolean).join(" ");
  return (
    <GlisseButton
      ref={ref}
      type={type}
      variant={variant === "secondary" ? "glass" : "filled"}
      tint={variant === "primary" ? "#ffffff" : undefined}
      className={cls}
      {...rest}
    />
  );
});
