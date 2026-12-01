import { STATUS_LABEL } from "@/lib/lifecycle";
import type { TradeStatus } from "@/types/trade";

const STATUS_STYLE: Record<TradeStatus, string> = {
  CREATED:
    "bg-ivory-200 text-navy-700 ring-ivory-300 dark:bg-navy-800 dark:text-navy-300 dark:ring-navy-600",
  ACCEPTED:
    "bg-sky-50 text-sky-800 ring-sky-200 dark:bg-sky-950 dark:text-sky-300 dark:ring-sky-800",
  FUNDED:
    "bg-indigo-50 text-indigo-800 ring-indigo-200 dark:bg-indigo-950 dark:text-indigo-300 dark:ring-indigo-800",
  SHIPPED:
    "bg-amber-50 text-amber-800 ring-amber-200 dark:bg-amber-950 dark:text-amber-300 dark:ring-amber-800",
  COMPLETED:
    "bg-lime-300/50 text-lime-ink ring-lime-500/40 dark:bg-lime-950 dark:text-lime-300 dark:ring-lime-700",
  CANCELLED:
    "bg-stone-100 text-stone-600 ring-stone-200 dark:bg-stone-900 dark:text-stone-300 dark:ring-stone-700",
  DISPUTED:
    "bg-rose-50 text-rose-800 ring-rose-200 dark:bg-rose-950 dark:text-rose-300 dark:ring-rose-800",
  REFUNDED:
    "bg-violet-50 text-violet-800 ring-violet-200 dark:bg-violet-950 dark:text-violet-300 dark:ring-violet-800",
};

export function StatusBadge({ status }: { status: TradeStatus }) {
  return (
    <span
      className={`inline-flex items-center rounded px-2 py-1 text-xs font-semibold ring-1 ring-inset ${STATUS_STYLE[status]}`}
    >
      {STATUS_LABEL[status]}
    </span>
  );
}
