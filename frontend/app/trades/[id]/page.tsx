import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { Suspense, type ReactNode } from "react";
import { Address } from "@/components/Address";
import { ButtonLink } from "@/components/ButtonLink";
import { DataSourceBanner } from "@/components/DataSourceBanner";
import { LifecycleTimeline } from "@/components/LifecycleTimeline";
import { StatusBadge } from "@/components/StatusBadge";
import { formatDate, formatDateTime, formatMoney } from "@/lib/format";
import { NEXT_STEPS, STATUS_DESCRIPTION } from "@/lib/lifecycle";
import { loadTrade } from "@/lib/trades";

export const metadata: Metadata = { title: "Trade details" };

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
            Wallet signing and on-chain escrow calls are not connected yet, so these steps cannot be
            performed from the app. Status changes will come from verified escrow-contract events.
          </p>
        </section>
      </div>

      <section className="rounded-2xl border border-ivory-300 bg-ivory-50 p-6">
        <h2 className="font-semibold">Escrow &amp; transactions</h2>
        <dl className="mt-4 divide-y divide-ivory-200 text-sm">
          <Row label="Escrow contract">Not deployed for this trade</Row>
          <Row label="Funding transaction">None recorded</Row>
          <Row label="Settlement transaction">None recorded</Row>
        </dl>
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
