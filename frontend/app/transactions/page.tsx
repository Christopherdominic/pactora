import type { Metadata } from "next";
import Link from "next/link";
import { Suspense } from "react";
import { DataSourceBanner } from "@/components/DataSourceBanner";
import { PageHeader } from "@/components/PageHeader";
import { SignedOutNotice } from "@/components/SignedOutNotice";
import { formatDateTime, formatMoney, shortHash } from "@/lib/format";
import { loadTransactions } from "@/lib/trades";
import type { TransactionKind, TransactionStatus } from "@/types/transaction";

export const metadata: Metadata = { title: "Transaction history" };

const KIND_LABEL: Record<TransactionKind, string> = {
  TRADE_CREATION: "Escrow creation",
  ACCEPTANCE: "Seller acceptance",
  ESCROW_FUNDING: "Escrow funding",
  SHIPMENT: "Shipment",
  DELIVERY_CONFIRMATION: "Delivery confirmation",
  DISPUTE: "Dispute",
  PAYMENT_RELEASE: "Payment release",
  REFUND: "Refund",
  CANCELLATION: "Cancellation",
};

const STATUS_STYLE: Record<TransactionStatus, string> = {
  CONFIRMED: "text-lime-ink dark:text-lime-300",
  PENDING: "text-amber-700 dark:text-amber-300",
  FAILED: "text-rose-700 dark:text-rose-300",
};

/**
 * Live transaction history for the signed-in wallet. Falls back to clearly
 * labelled demo data when the API is unavailable, never mixing the two.
 */
export default function TransactionsPage() {
  return (
    <div className="mx-auto flex w-full max-w-6xl flex-col gap-8 px-4 py-10 sm:px-6">
      <PageHeader
        title="Transaction history"
        description="On-chain escrow funding, releases and refunds for your trades."
      />
      <Suspense fallback={<div className="h-64 animate-pulse rounded-xl bg-ivory-200 dark:bg-navy-800" />}>
        <TransactionsContent />
      </Suspense>
    </div>
  );
}

async function TransactionsContent() {
  const result = await loadTransactions();
  if (result.source === "signed_out") {
    return <SignedOutNotice what="your escrow transactions" />;
  }
  const { source, transactions, fallbackReason } = result;
  const explorer = "testnet";

  return (
    <>
      {source === "demo" && <DataSourceBanner source="demo" fallbackReason={fallbackReason} />}

      {transactions.length === 0 ? (
        <div className="rounded-xl border border-ivory-300 bg-ivory-50 p-8 text-sm text-navy-600 dark:border-navy-700 dark:bg-navy-900 dark:text-navy-300">
          No transactions yet. Open a trade and sign its first escrow action to see it here.
        </div>
      ) : (
        <div className="overflow-x-auto rounded-xl border border-ivory-300 bg-ivory-50 dark:border-navy-700 dark:bg-navy-900">
          <table className="w-full min-w-[720px] text-left text-sm">
            <thead className="border-b border-ivory-300 bg-ivory-200/60 text-xs uppercase tracking-wide text-navy-500 dark:border-navy-700 dark:bg-navy-800 dark:text-navy-300">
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
            <tbody className="divide-y divide-ivory-200 dark:divide-navy-700">
              {transactions.map((tx) => (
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
                    {tx.amount ? formatMoney(tx.amount, tx.asset ?? "USDC") : "—"}
                  </td>
                  <td
                    className={`px-4 py-3 text-xs font-semibold ${STATUS_STYLE[tx.status]}`}
                    title={tx.error_message ?? undefined}
                  >
                    {tx.status.charAt(0) + tx.status.slice(1).toLowerCase()}
                  </td>
                  <td className="px-4 py-3 font-mono text-xs text-navy-600 dark:text-navy-300">
                    {tx.tx_hash ? (
                      <Link
                        href={`https://stellar.expert/explorer/${explorer}/tx/${tx.tx_hash}`}
                        target="_blank"
                        rel="noreferrer"
                        className="underline"
                        title={tx.tx_hash}
                      >
                        {shortHash(tx.tx_hash)} ↗
                      </Link>
                    ) : (
                      <span className="text-navy-500 dark:text-navy-300">Not submitted</span>
                    )}
                  </td>
                  <td className="px-4 py-3 whitespace-nowrap text-navy-500 dark:text-navy-300">
                    {formatDateTime(tx.updated_at ?? tx.created_at)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}
