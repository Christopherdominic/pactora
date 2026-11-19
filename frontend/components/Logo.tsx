import Link from "next/link";

/** Pactora wordmark: a single-stroke "P". */
export function Logo({ inverted = false }: { inverted?: boolean }) {
  return (
    <Link href="/" className="flex items-center gap-2.5" aria-label="Pactora home">
      <svg width="30" height="30" viewBox="0 0 32 32" aria-hidden="true">
        <rect
          width="32"
          height="32"
          rx="8"
          className={inverted ? "fill-lime-400" : "fill-navy-900"}
        />
        <path
          d="M11 25V7h6.5a5.5 5.5 0 0 1 0 11H11"
          fill="none"
          strokeWidth="3"
          strokeLinecap="round"
          strokeLinejoin="round"
          className={inverted ? "stroke-navy-900" : "stroke-lime-400"}
        />
      </svg>
      <span
        className={`text-lg font-semibold tracking-tight ${inverted ? "text-ivory-50" : "text-navy-900"}`}
      >
        Pactora
      </span>
    </Link>
  );
}
