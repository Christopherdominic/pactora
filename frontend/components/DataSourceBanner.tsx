import Link from "next/link";
import type { DataSource } from "@/lib/trades";

interface Props {
  source: DataSource;
  fallbackReason?: string;
  /** Path of the current page, used to build the live/demo toggle link. */
  togglePath?: string;
}

/** Always tells the user whether they are looking at real API data or demo data. */
export function DataSourceBanner({ source, fallbackReason, togglePath }: Props) {
  if (source === "live") {
    return (
      <div
        className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-lime-500/40 bg-lime-300/25 px-4 py-2.5 text-sm text-navy-800 dark:border-lime-700 dark:bg-lime-950 dark:text-lime-300"
        aria-live="polite"
      >
        <span>
          <span className="mr-2 inline-block size-2 rounded-full bg-lime-500" aria-hidden="true" />
          Live data from the Pactora API.
        </span>
        {togglePath && (
          <Link
            href={`${togglePath}?source=demo`}
            className="font-medium underline underline-offset-2"
          >
            Switch to demo data
          </Link>
        )}
      </div>
    );
  }

  return (
    <div
      role="status"
      className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-amber-300/40 bg-amber-50/50 px-4 py-2.5 text-sm text-amber-900 dark:border-amber-800 dark:bg-amber-950 dark:text-amber-300"
      aria-live="polite"
    >
      <span>
        <strong>Demo data.</strong> {fallbackReason ? `${fallbackReason} ` : ""}
        These trades are fictional illustrations.
      </span>
      {togglePath && !fallbackReason && (
        <Link href={togglePath} className="font-medium underline underline-offset-2">
          Return to live data
        </Link>
      )}
    </div>
  );
}

export function DemoPill() {
  return (
    <span className="rounded-full bg-amber-100 px-2 py-0.5 text-[11px] font-semibold uppercase tracking-wide text-amber-800">
      Demo
    </span>
  );
}
