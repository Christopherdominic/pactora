import type { Metadata } from "next";
import { Suspense } from "react";
import { ButtonLink } from "@/components/ButtonLink";
import { DataSourceBanner } from "@/components/DataSourceBanner";
import { PageHeader } from "@/components/PageHeader";
import { SignedOutNotice } from "@/components/SignedOutNotice";
import { StatCard } from "@/components/StatCard";
import { TradeTable } from "@/components/TradeTable";
import { formatAmount } from "@/lib/format";
import { computeStats, loadTrades } from "@/lib/trades";

export const metadata: Metadata = { title: "Dashboard" };

export default function DashboardPage({ searchParams }: PageProps<"/dashboard">) {
  return (
    <div className="mx-auto flex w-full max-w-6xl flex-col gap-8 px-4 py-10 sm:px-6">
      <PageHeader
        title="Dashboard"
        description="Your trades, escrow volume and what needs attention."
        actions={<ButtonLink href="/trades/new">New trade</ButtonLink>}
      />
      {/* Trade data is fetched per request, so it streams in behind a fallback. */}
      <Suspense fallback={<DashboardSkeleton />}>
        <DashboardData searchParams={searchParams} />
      </Suspense>
    </div>
  );
}

async function DashboardData({
  searchParams,
}: {
  searchParams: PageProps<"/dashboard">["searchParams"];
}) {
  const { source } = await searchParams;
  const result = await loadTrades({ forceDemo: source === "demo" });

  if (result.source === "signed_out") {
    return (
      <SignedOutNotice what="your trades and escrow activity" demoHref="/dashboard?source=demo" />
    );
  }

  const stats = computeStats(result.trades);

  const volume = Object.entries(stats.volumeByAsset);
  const volumeText = volume.length
    ? volume.map(([asset, n]) => `${formatAmount(String(n))} ${asset}`).join(" · ")
    : "0.00 USDC";

  const recent = [...result.trades]
    .sort((a, b) => b.updated_at.localeCompare(a.updated_at))
    .slice(0, 8);

  return (
    <>
      <DataSourceBanner
        source={result.source}
        fallbackReason={result.fallbackReason}
        togglePath="/dashboard"
      />

      <div className="grid gap-4 sm:grid-cols-3">
        <StatCard
          label="Active trades"
          value={String(stats.activeTrades)}
          hint="Created, accepted, funded, shipped or disputed"
        />
        <StatCard
          label="Transaction volume"
          value={volumeText}
          hint="Trades whose payment entered escrow"
          accent
        />
        <StatCard
          label="Pending confirmations"
          value={String(stats.pendingConfirmations)}
          hint="Shipped, awaiting buyer delivery confirmation"
        />
      </div>

      <section className="flex flex-col gap-4">
        <h2 className="text-lg font-semibold">Recent trade activity</h2>
        {recent.length ? (
          <TradeTable trades={recent} />
        ) : (
          <div className="rounded-xl border border-dashed border-ivory-300 bg-ivory-50 p-10 text-center">
            <p className="font-medium">No trades yet</p>
            <p className="mt-1 text-sm text-navy-500">
              Create your first trade, or look around with demo data.
            </p>
            <div className="mt-4 flex justify-center gap-3">
              <ButtonLink href="/trades/new">Create a trade</ButtonLink>
              <ButtonLink href="/dashboard?source=demo" variant="secondary">
                View demo data
              </ButtonLink>
            </div>
          </div>
        )}
      </section>
    </>
  );
}

function DashboardSkeleton() {
  return (
    <div className="flex animate-pulse flex-col gap-8" aria-label="Loading dashboard">
      <div className="h-10 rounded-lg bg-ivory-200" />
      <div className="grid gap-4 sm:grid-cols-3">
        {[0, 1, 2].map((i) => (
          <div key={i} className="h-28 rounded-xl bg-ivory-200" />
        ))}
      </div>
      <div className="h-64 rounded-xl bg-ivory-200" />
    </div>
  );
}
