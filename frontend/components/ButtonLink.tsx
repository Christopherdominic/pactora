import Link from "next/link";
import type { ComponentProps } from "react";

type Variant = "primary" | "accent" | "secondary" | "inverse";

const VARIANTS: Record<Variant, string> = {
  primary: "bg-navy-900 text-ivory-50 hover:bg-navy-800",
  accent: "bg-lime-400 text-navy-950 hover:bg-lime-500",
  secondary:
    "border border-navy-300 text-navy-800 hover:bg-ivory-200 dark:border-navy-600 dark:text-ivory-50 dark:hover:bg-navy-800",
  /** Outline button for dark (navy) backgrounds. */
  inverse: "border border-navy-500 text-ivory-50 hover:bg-navy-800",
};

export const buttonClasses = (variant: Variant = "primary") =>
  `inline-flex items-center justify-center gap-2 rounded-lg px-4 py-2.5 text-sm font-semibold transition-colors disabled:cursor-not-allowed disabled:opacity-60 ${VARIANTS[variant]}`;

/** A navigation link styled as a button. Every instance goes somewhere real. */
export function ButtonLink({
  variant = "primary",
  className = "",
  ...props
}: ComponentProps<typeof Link> & { variant?: Variant }) {
  return <Link {...props} className={`${buttonClasses(variant)} ${className}`} />;
}
