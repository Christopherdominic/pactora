import { HAPPY_PATH, STATUS_LABEL } from "@/lib/lifecycle";
import type { TradeStatus } from "@/types/trade";

/**
 * Shows progress along CREATED → … → COMPLETED. Off-path outcomes
 * (cancelled / disputed / refunded) are shown as a callout instead of
 * pretending they sit on the happy path.
 */
export function LifecycleTimeline({ status }: { status: TradeStatus }) {
  const index = HAPPY_PATH.indexOf(status);
  // For off-path states we can't know exactly where it diverged without event
  // history, so the bar simply isn't advanced.
  const reached = index;

  return (
    <div>
      <ol className="grid grid-cols-5 gap-1.5" aria-label="Trade progress">
        {HAPPY_PATH.map((step, i) => {
          const done = reached >= 0 && i <= reached;
          const current = i === reached;
          return (
            <li key={step} className="flex flex-col gap-2">
              <span
                className={`h-1.5 rounded-full ${done ? "bg-lime-500" : "bg-ivory-300 dark:bg-navy-700"}`}
                aria-hidden="true"
              />
              <span
                className={`text-[11px] font-medium sm:text-xs ${
                  current
                    ? "text-navy-900 dark:text-ivory-50"
                    : done
                      ? "text-navy-700 dark:text-navy-300"
                      : "text-navy-300 dark:text-navy-500"
                }`}
                aria-current={current ? "step" : undefined}
              >
                {STATUS_LABEL[step]}
              </span>
            </li>
          );
        })}
      </ol>
      {index === -1 && (
        <p className="mt-3 rounded-md bg-ivory-200 px-3 py-2 text-sm text-navy-700 dark:bg-navy-800 dark:text-navy-300">
          This trade left the standard path and is{" "}
          <strong>{STATUS_LABEL[status].toLowerCase()}</strong>.
        </p>
      )}
    </div>
  );
}
