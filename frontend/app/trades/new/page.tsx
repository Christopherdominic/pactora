import type { Metadata } from "next";
import { connection } from "next/server";
import { Suspense } from "react";
import { CreateTradeForm } from "@/components/CreateTradeForm";
import { PageHeader } from "@/components/PageHeader";

export const metadata: Metadata = { title: "Create trade" };

export default function NewTradePage() {
  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-8 px-4 py-10 sm:px-6">
      <PageHeader
        title="Create a trade"
        description="Record the terms both parties are agreeing to. The seller will be asked to accept before any payment is made."
      />
      <div className="rounded-2xl border border-ivory-300 bg-ivory-50/60 p-5 sm:p-8">
        <Suspense fallback={<div className="h-96 animate-pulse rounded-xl bg-ivory-200" />}>
          <FormWithDefaults />
        </Suspense>
      </div>
    </div>
  );
}

/** Computes "today + 14 days" at request time, not at build time. */
async function FormWithDefaults() {
  await connection();
  const d = new Date();
  d.setUTCDate(d.getUTCDate() + 14);
  return <CreateTradeForm defaultDeadline={d.toISOString().slice(0, 10)} />;
}
