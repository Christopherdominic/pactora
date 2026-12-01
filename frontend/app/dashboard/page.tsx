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
    <div className="mx-auto flex w-full max-w-6xl flex-col gap-10 px-4 py-8 sm:px-6 sm:py-10">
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
    ? volume.map(([asset, n]) => `${formatAmount(String(n))} ${asset}`).join(", ")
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

      <dl className="grid divide-y divide-ivory-300 border-y border-ivory-300 md:grid-cols-3 md:divide-x md:divide-y-0 dark:divide-navy-700 dark:border-navy-700">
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
      </dl>

      <section className="flex flex-col gap-5">
        <h2 className="font-heading text-xl font-semibold text-navy-900 dark:text-ivory-50">
          Recent trade activity
        </h2>
        {recent.length ? (
          <TradeTable trades={recent} />
        ) : (
          <div className="border-y border-ivory-300 py-10 text-center dark:border-navy-700">
            <p className="font-medium">No trades yet</p>
            <p className="mt-1 text-sm text-navy-500 dark:text-navy-300">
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
      <div className="h-10 bg-ivory-200 dark:bg-navy-800" />
      <div className="grid gap-4 sm:grid-cols-3">
        {[0, 1, 2].map((i) => (
          <div key={i} className="h-28 bg-ivory-200 dark:bg-navy-800" />
        ))}
      </div>
      <div className="h-64 bg-ivory-200 dark:bg-navy-800" />
    </div>
  );
}
