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
      <div className="hidden overflow-x-auto border-y border-ivory-300 md:block dark:border-navy-700">
        <table className="w-full text-left text-sm">
          <thead className="border-b border-ivory-300 text-xs text-navy-500 dark:border-navy-700 dark:text-navy-300">
            <tr>
              <th scope="col" className="px-4 py-3 font-semibold">
                Trade
              </th>
              <th scope="col" className="px-4 py-3 font-semibold">
                Buyer / Seller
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
          <tbody className="divide-y divide-ivory-200 dark:divide-navy-700">
            {trades.map((t) => (
              <tr
                key={t.id}
                className="transition-colors hover:bg-ivory-100 dark:hover:bg-navy-900"
              >
                <td className="px-4 py-3">
                  <Link
                    href={`/trades/${t.id}`}
                    className="line-clamp-2 font-medium text-navy-900 hover:underline dark:text-ivory-50"
                  >
                    {t.description}
                  </Link>
                </td>
                <td className="px-4 py-3 whitespace-nowrap">
                  <Address value={t.buyer_id} /> <span className="text-navy-300">to</span>{" "}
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
      <ul className="flex flex-col divide-y divide-ivory-300 border-y border-ivory-300 md:hidden dark:divide-navy-700 dark:border-navy-700">
        {trades.map((t) => (
          <li key={t.id} className="flex flex-col py-4">
            <Link
              href={`/trades/${t.id}`}
              className="block rounded-sm focus-visible:outline-offset-4"
            >
              <div className="flex items-start justify-between gap-3">
                <div className="min-w-0 flex-1">
                  <p className="font-medium text-navy-900 dark:text-ivory-50">{t.description}</p>
                  <StatusBadge status={t.status} />
                </div>
                <div className="shrink-0 text-right">
                  <p className="text-base font-semibold tabular-nums text-navy-900 dark:text-ivory-50">
                    {formatMoney(t.amount, t.asset)}
                  </p>
                  <p className="mt-1 text-xs text-navy-500 dark:text-navy-300">
                    Updated {formatDate(t.updated_at)}
                  </p>
                </div>
              </div>
            </Link>
          </li>
        ))}
      </ul>
    </>
  );
}
