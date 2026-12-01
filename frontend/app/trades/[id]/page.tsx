import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { Suspense, type ReactNode } from "react";
import { Address } from "@/components/Address";
import { ButtonLink } from "@/components/ButtonLink";
import { DataSourceBanner } from "@/components/DataSourceBanner";
import { LifecycleTimeline } from "@/components/LifecycleTimeline";
import { SignedOutNotice } from "@/components/SignedOutNotice";
import { StatusBadge } from "@/components/StatusBadge";
import { TradeActions } from "@/components/TradeActions";
import { formatDate, formatDateTime, formatMoney, shortHash } from "@/lib/format";
import { NEXT_STEPS, STATUS_DESCRIPTION } from "@/lib/lifecycle";
import { loadTrade, loadTradeTransactions } from "@/lib/trades";
import type { TransactionKind, TransactionStatus } from "@/types/transaction";

export const metadata: Metadata = { title: "Trade details" };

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
  CONFIRMED: "text-lime-ink",
  PENDING: "text-amber-700",
  FAILED: "text-rose-700",
};

export default function TradeDetailPage({ params }: PageProps<"/trades/[id]">) {
  return (
    <div className="mx-auto flex w-full max-w-5xl flex-col gap-6 px-4 py-10 sm:px-6">
      <ButtonLink href="/dashboard" variant="secondary" className="self-start">
        ← Back to dashboard
      </ButtonLink>
      <Suspense fallback={<div className="h-96 animate-pulse rounded-2xl bg-ivory-200" />}>
        <TradeDetail params={params} />
      </Suspense>
    </div>
  );
}

async function TradeDetail({ params }: { params: PageProps<"/trades/[id]">["params"] }) {
  const { id } = await params;
  const result = await loadTrade(id);

  if (result.kind === "not_found") notFound();
  if (result.kind === "signed_out") {
    return <SignedOutNotice what="this trade" />;
  }
  if (result.kind === "unavailable") {
    return (
      <div
        role="alert"
        className="rounded-xl border border-amber-300 bg-amber-50 p-6 text-amber-900"
      >
        <p className="font-semibold">Trade could not be loaded</p>
        <p className="mt-1 text-sm">{result.message}</p>
      </div>
    );
  }

  const { trade, source } = result;
  const steps = NEXT_STEPS[trade.status];
  const history = source === "live" ? await loadTradeTransactions(trade.id) : { transactions: [] };
  const explorer = trade.network === "mainnet" ? "public" : "testnet";
  const registered = trade.on_chain_trade_id !== null && trade.on_chain_trade_id !== undefined;

  return (
    <>
      <DataSourceBanner source={source} />

      <section className="rounded-2xl border border-ivory-300 bg-ivory-50 p-6 sm:p-8">
        <div className="flex flex-col gap-4 sm:flex-row sm:items-start sm:justify-between">
          <div>
            <p className="font-mono text-xs text-navy-500">Trade {trade.id}</p>
            <h1 className="mt-1 text-2xl font-semibold tracking-tight">{trade.description}</h1>
          </div>
          <StatusBadge status={trade.status} />
        </div>
        <p className="mt-6 text-4xl font-semibold tracking-tight tabular-nums">
          {formatMoney(trade.amount, trade.asset)}
        </p>
        <p className="mt-1 text-sm text-navy-500">
          on Stellar {trade.network.charAt(0).toUpperCase() + trade.network.slice(1)}
        </p>
        <div className="mt-8">
          <LifecycleTimeline status={trade.status} />
          <p className="mt-4 text-sm text-navy-700">{STATUS_DESCRIPTION[trade.status]}</p>
        </div>
      </section>

      <div className="grid gap-6 lg:grid-cols-[1.4fr_1fr]">
        <section className="rounded-2xl border border-ivory-300 bg-ivory-50 p-6">
          <h2 className="font-semibold">Agreement</h2>
          <dl className="mt-4 divide-y divide-ivory-200 text-sm">
            <Row label="Buyer">
              <Address value={trade.buyer_id} full />
            </Row>
            <Row label="Seller">
              <Address value={trade.seller_id} full />
            </Row>
            <Row label="Arbiter">
              {trade.arbiter_id ? <Address value={trade.arbiter_id} full /> : "Not configured"}
            </Row>
            <Row label="Delivery deadline">{formatDate(trade.delivery_deadline)}</Row>
            <Row label="Created">{formatDateTime(trade.created_at)}</Row>
            <Row label="Last updated">{formatDateTime(trade.updated_at)}</Row>
          </dl>
        </section>

        <section className="flex flex-col gap-4 rounded-2xl border border-ivory-300 bg-ivory-50 p-6">
          <h2 className="font-semibold">What happens next</h2>
          {steps.length ? (
            <ul className="flex flex-col gap-3">
              {steps.map((s) => (
                <li
                  key={s.contractFunction + s.label}
                  className="rounded-lg border border-ivory-300 bg-ivory-100 p-3"
                >
                  <p className="text-sm font-medium">{s.label}</p>
                  <p className="mt-0.5 text-xs text-navy-500">
                    Signed by: {s.actor} · Contract call:{" "}
                    <code className="font-mono">{s.contractFunction}</code>
                  </p>
                </li>
              ))}
            </ul>
          ) : (
            <p className="text-sm text-navy-600">
              This trade is final. No further actions are possible.
            </p>
          )}
          <p className="rounded-lg bg-ivory-200 px-3 py-2 text-xs leading-relaxed text-navy-700">
            Every state change is a Soroban contract call signed by the responsible wallet in
            Freighter or LOBSTR. Pactora never holds your keys and only records a status after the
            transaction is confirmed on-chain.
          </p>
        </section>
      </div>

      {source === "live" ? (
        <TradeActions trade={trade} />
      ) : (
        <section className="rounded-2xl border border-ivory-300 bg-ivory-50 p-6">
          <h2 className="font-semibold">Escrow actions</h2>
          <p className="mt-2 text-sm text-navy-600">
            This is demo data. Connect a wallet and open a live trade to sign escrow transactions.
          </p>
        </section>
      )}

      <section className="rounded-2xl border border-ivory-300 bg-ivory-50 p-6">
        <div className="flex flex-col gap-1 sm:flex-row sm:items-center sm:justify-between">
          <h2 className="font-semibold">Escrow &amp; transactions</h2>
          {registered && (
            <span className="font-mono text-xs text-navy-500">
              Soroban trade #{trade.on_chain_trade_id}
            </span>
          )}
        </div>
        <dl className="mt-4 divide-y divide-ivory-200 text-sm">
          <Row label="Escrow contract">
            {trade.escrow_contract_id ? (
              <ExplorerValue
                value={trade.escrow_contract_id}
                href={`https://stellar.expert/explorer/${explorer}/contract/${trade.escrow_contract_id}`}
              />
            ) : (
              "Not registered yet"
            )}
          </Row>
          <Row label="Escrow token">
            {trade.token_contract_id ? (
              <ExplorerValue
                value={trade.token_contract_id}
                href={`https://stellar.expert/explorer/${explorer}/contract/${trade.token_contract_id}`}
              />
            ) : (
              "Not registered yet"
            )}
          </Row>
          <Row label="Delivery confirmed">{trade.delivery_confirmed ? "Yes" : "No"}</Row>
          <Row label="Chain state updated">
            {trade.chain_updated_at ? formatDateTime(trade.chain_updated_at) : "Never"}
          </Row>
        </dl>

        {history.error && <p className="mt-4 text-xs text-rose-700">{history.error}</p>}
        {history.transactions.length ? (
          <div className="mt-6 overflow-x-auto">
            <table className="w-full min-w-[620px] text-left text-sm">
              <thead className="border-b border-ivory-300 text-xs uppercase tracking-wide text-navy-500">
                <tr>
                  <th scope="col" className="py-2 pr-4 font-semibold">
                    Action
                  </th>
                  <th scope="col" className="px-4 py-2 font-semibold">
                    Status
                  </th>
                  <th scope="col" className="px-4 py-2 font-semibold">
                    Transaction
                  </th>
                  <th scope="col" className="px-4 py-2 font-semibold">
                    Updated
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y divide-ivory-200">
                {history.transactions.map((tx) => (
                  <tr key={tx.id}>
                    <td className="py-3 pr-4 font-medium">{KIND_LABEL[tx.kind]}</td>
                    <td
                      className={`px-4 py-3 text-xs font-semibold ${STATUS_STYLE[tx.status]}`}
                      title={tx.error_message ?? undefined}
                    >
                      {tx.status.charAt(0) + tx.status.slice(1).toLowerCase()}
                    </td>
                    <td className="px-4 py-3 font-mono text-xs">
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
                        <span className="text-navy-500">Not submitted</span>
                      )}
                    </td>
                    <td className="px-4 py-3 whitespace-nowrap text-navy-500">
                      {formatDateTime(tx.updated_at ?? tx.created_at)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : (
          !history.error && (
            <p className="mt-4 text-sm text-navy-500">
              No escrow transactions have been prepared for this trade yet.
            </p>
          )
        )}
      </section>
    </>
  );
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-1 py-3 sm:flex-row sm:gap-6">
      <dt className="w-40 shrink-0 text-navy-500">{label}</dt>
      <dd className="min-w-0 text-navy-900">{children}</dd>
    </div>
  );
}

function ExplorerValue({ value, href }: { value: string; href: string }) {
  return (
    <Link
      href={href}
      target="_blank"
      rel="noreferrer"
      className="break-all font-mono text-xs underline"
      title={value}
    >
      {value} ↗
    </Link>
  );
}
