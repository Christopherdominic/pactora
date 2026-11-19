import type { Metadata } from "next";
import Link from "next/link";
import { DataSourceBanner } from "@/components/DataSourceBanner";
import { PageHeader } from "@/components/PageHeader";
import { demoTransactions } from "@/lib/demo-data";
import { formatDateTime, formatMoney, shortHash } from "@/lib/format";
import type { TransactionKind, TransactionStatus } from "@/types/transaction";

export const metadata: Metadata = { title: "Transaction history" };

const KIND_LABEL: Record<TransactionKind, string> = {
  ESCROW_FUNDING: "Escrow funding",
  PAYMENT_RELEASE: "Payment release",
  REFUND: "Refund",
};

const STATUS_STYLE: Record<TransactionStatus, string> = {
  CONFIRMED: "text-lime-ink",
  PENDING: "text-amber-700",
  FAILED: "text-rose-700",
};

/**
 * Transaction tracking is not implemented in the backend yet, so this page is
 * demo data only. Hashes are placeholders and intentionally not linked to a
 * block explorer, because they do not exist on-chain.
 */
export default function TransactionsPage() {
  return (
    <div className="mx-auto flex w-full max-w-6xl flex-col gap-8 px-4 py-10 sm:px-6">
      <PageHeader
        title="Transaction history"
        description="On-chain escrow funding, releases and refunds for your trades."
      />
      <DataSourceBanner
        source="demo"
        fallbackReason="On-chain transaction tracking is not implemented yet."
      />

      <div className="overflow-x-auto rounded-xl border border-ivory-300 bg-ivory-50">
        <table className="w-full min-w-[720px] text-left text-sm">
          <thead className="border-b border-ivory-300 bg-ivory-200/60 text-xs uppercase tracking-wide text-navy-500">
            <tr>
              <th scope="col" className="px-4 py-3 font-semibold">
                Type
              </th>
              <th scope="col" className="px-4 py-3 font-semibold">
                Trade
              </th>
              <th scope="col" className="px-4 py-3 text-right font-semibold">
                Amount
              </th>
              <th scope="col" className="px-4 py-3 font-semibold">
                Status
              </th>
              <th scope="col" className="px-4 py-3 font-semibold">
                Tx hash
              </th>
              <th scope="col" className="px-4 py-3 font-semibold">
                Time
              </th>
            </tr>
          </thead>
          <tbody className="divide-y divide-ivory-200">
            {demoTransactions.map((tx) => (
              <tr key={tx.id}>
                <td className="px-4 py-3 font-medium">{KIND_LABEL[tx.kind]}</td>
                <td className="px-4 py-3">
                  <Link
                    href={`/trades/${tx.trade_id}`}
                    className="font-mono text-xs hover:underline"
                  >
                    {tx.trade_id}
                  </Link>
                </td>
                <td className="px-4 py-3 text-right whitespace-nowrap tabular-nums">
                  {formatMoney(tx.amount, tx.asset)}
                </td>
                <td className={`px-4 py-3 text-xs font-semibold ${STATUS_STYLE[tx.status]}`}>
                  {tx.status.charAt(0) + tx.status.slice(1).toLowerCase()}
                </td>
                <td className="px-4 py-3 font-mono text-xs text-navy-600" title={tx.tx_hash}>
                  {shortHash(tx.tx_hash)}
                </td>
                <td className="px-4 py-3 whitespace-nowrap text-navy-500">
                  {formatDateTime(tx.created_at)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
