import { STATUS_LABEL } from "@/lib/lifecycle";
import type { TradeStatus } from "@/types/trade";

const STYLES: Record<TradeStatus, string> = {
  CREATED: "bg-ivory-200 text-navy-700 ring-ivory-300",
  ACCEPTED: "bg-sky-50 text-sky-800 ring-sky-200",
  FUNDED: "bg-indigo-50 text-indigo-800 ring-indigo-200",
  SHIPPED: "bg-amber-50 text-amber-800 ring-amber-200",
  COMPLETED: "bg-lime-300/50 text-lime-ink ring-lime-500/40",
  CANCELLED: "bg-stone-100 text-stone-600 ring-stone-200",
  DISPUTED: "bg-rose-50 text-rose-800 ring-rose-200",
  REFUNDED: "bg-violet-50 text-violet-800 ring-violet-200",
};

export function StatusBadge({ status }: { status: TradeStatus }) {
  return (
    <span
      className={`inline-flex items-center rounded-full px-2.5 py-0.5 text-xs font-semibold ring-1 ring-inset ${STYLES[status]}`}
    >
      {STATUS_LABEL[status]}
    </span>
  );
}
