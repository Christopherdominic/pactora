import Link from "next/link";
import { Address } from "@/components/Address";
import { StatusBadge } from "@/components/StatusBadge";
import { formatDate, formatMoney } from "@/lib/format";
import type { Trade } from "@/types/trade";

/** Responsive trade list: table on wide screens, card on mobile. */
export function TradeTable({ trades }: { trades: Trade[] }) {
  return (
    <>
      {/* Desktop: compact table */}
      <div className="overflow-hidden rounded-xl border border-ivory-300 bg-ivory-50 md:block">
        <table className="w-full text-left text-sm">
          <thead className="border-b border-ivory-300 bg-ivory-200/60 text-xs uppercase tracking-wide text-navy-500">
            <tr>
              <th scope="col" className="px-4 py-3 font-semibold">
                Trade
              </th>
              <th scope="col" className="px-4 py-3 font-semibold">
                Buyer → Seller
              </th>
              <th scope="col" className="px-4 py-3 text-right font-semibold">
                Amount
              </th>
              <th scope="col" className="px-4 py-3 font-semibold">
                Status
              </th>
              <th scope="col" className="px-4 py-3 font-semibold">
                Updated
              </th>
            </tr>
          </thead>
          <tbody className="divide-y divide-ivory-200">
            {trades.map((t) => (
              <tr key={t.id} className="transition-colors hover:bg-ivory-100" role="row">
                <td className="px-4 py-3">
                  <Link
                    href={`/trades/${t.id}`}
                    className="line-clamp-2 font-medium text-navy-900 hover:underline"
                  >
                    {t.description}
                  </Link>
                </td>
                <td className="px-4 py-3 whitespace-nowrap">
                  <Address value={t.buyer_id} /> <span className="text-navy-300">→</span>{" "}
                  <Address value={t.seller_id} />
                </td>
                <td className="px-4 py-3 text-right font-medium whitespace-nowrap tabular-nums">
                  {formatMoney(t.amount, t.asset)}
                </td>
                <td className="px-4 py-3">
                  <StatusBadge status={t.status} />
                </td>
                <td className="px-4 py-3 whitespace-nowrap text-navy-500">
                  {formatDate(t.updated_at)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      {/* Mobile: full-width cards */}
      <ul className="flex flex-col gap-2 md:hidden">
        {trades.map((t) => (
          <li
            key={t.id}
            className="rounded-xl border border-ivory-300 bg-ivory-50 p-4 flex flex-col active:bg-ivory-200"
            role="article"
          >
            <Link
              href={`/trades/${t.id}`}
              className="w-full h-full text-decoration-none text-reset"
            >
              <div className="flex items-start justify-between gap-3 h-full">
                <div className="flex-1">
                  <p className="font-medium text-navy-900">{t.description}</p>
                  <StatusBadge status={t.status} />
                </div>
                <div className="self-end">
                  <p className="mt-2 text-lg font-semibold tabular-nums">
                    {formatMoney(t.amount, t.asset)}
                  </p>
                  <p className="mt-1 text-xs text-navy-500">Updated {formatDate(t.updated_at)}</p>
                </div>
              </div>
            </Link>
          </li>
        ))}
      </ul>
    </>
  );
}
