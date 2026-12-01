"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import { buttonClasses } from "@/components/ButtonLink";
import { ApiError, ApiUnreachableError, createTrade } from "@/lib/api";
import { DEMO_ADDRESSES } from "@/lib/demo-data";
import type { CreateTradeInput } from "@/types/trade";

type FieldName = "buyer_id" | "seller_id" | "description" | "amount" | "delivery_deadline";
type Errors = Partial<Record<FieldName | "form", string>>;

const ADDRESS_RE = /^[GC][A-Z2-7]{55}$/;
const ACCOUNT_RE = /^G[A-Z2-7]{55}$/;

/** Quick client-side checks for fast feedback. The API remains the source of truth. */
function validate(v: Record<FieldName, string>): Errors {
  const e: Errors = {};
  if (!ACCOUNT_RE.test(v.buyer_id.trim()))
    e.buyer_id = "Sign in with a Stellar G… account to create a trade.";
  if (!ADDRESS_RE.test(v.seller_id.trim()))
    e.seller_id = "Enter a Stellar address starting with G or C (56 characters).";
  if (!e.seller_id && v.buyer_id.trim() === v.seller_id.trim())
    e.seller_id = "Buyer and seller must be different.";
  if (!v.description.trim()) e.description = "Describe the goods being traded.";
  if (!/^\d+(\.\d{1,7})?$/.test(v.amount.trim()) || Number(v.amount) <= 0)
    e.amount = "Enter a positive amount with at most 7 decimal places.";
  if (!v.delivery_deadline) e.delivery_deadline = "Choose a delivery deadline.";
  return e;
}

/** `defaultDeadline` (YYYY-MM-DD) is computed per request by the server page. */
export function CreateTradeForm({ defaultDeadline }: { defaultDeadline: string }) {
  const router = useRouter();
  const [values, setValues] = useState<Record<FieldName, string>>({
    buyer_id: "",
    seller_id: "",
    description: "",
    amount: "",
    delivery_deadline: defaultDeadline,
  });
  const [errors, setErrors] = useState<Errors>({});
  const [submitting, setSubmitting] = useState(false);
  const [walletAddress, setWalletAddress] = useState("");
  const [sessionChecked, setSessionChecked] = useState(false);

  useEffect(() => {
    let active = true;
    fetch("/api/auth/session", { cache: "no-store" })
      .then(async (response) => {
        if (!response.ok) return null;
        return (await response.json()) as { address?: string };
      })
      .then((session) => {
        const address = session?.address;
        if (!active || !address) return;
        setWalletAddress(address);
        setValues((current) => ({ ...current, buyer_id: address }));
      })
      .catch(() => undefined)
      .finally(() => {
        if (active) setSessionChecked(true);
      });
    return () => {
      active = false;
    };
  }, []);

  const set = (name: FieldName) => (e: { target: { value: string } }) =>
    setValues((v) => ({ ...v, [name]: e.target.value }));

  function fillSample() {
    setValues((v) => ({
      ...v,
      // The authenticated wallet is always the buyer. Keep it when signed in so
      // the sample data matches the session; fall back to the demo buyer only
      // when there is no connected wallet.
      buyer_id: walletAddress || DEMO_ADDRESSES.buyer,
      seller_id: DEMO_ADDRESSES.seller,
      description: v.description || "250 bags of dried hibiscus (zobo) leaves, Kano to Accra",
      amount: v.amount || "3250.00",
      delivery_deadline: v.delivery_deadline || defaultDeadline,
    }));
    setErrors({});
  }

  async function onSubmit(e: FormEvent) {
    e.preventDefault();
    if (!walletAddress) {
      setErrors({ form: "Connect a Stellar wallet before creating a trade." });
      return;
    }
    const clientErrors = validate(values);
    setErrors(clientErrors);
    if (Object.keys(clientErrors).length) return;

    // Deadline is the end of the chosen day in UTC.
    const input: CreateTradeInput = {
      buyer_id: values.buyer_id.trim(),
      seller_id: values.seller_id.trim(),
      description: values.description.trim(),
      amount: values.amount.trim(),
      asset: "USDC",
      network: "testnet",
      delivery_deadline: `${values.delivery_deadline}T23:59:59Z`,
    };

    setSubmitting(true);
    try {
      const trade = await createTrade(input);
      router.push(`/trades/${trade.id}`);
    } catch (err) {
      if (err instanceof ApiError && err.details.length) {
        const next: Errors = {};
        for (const d of err.details) {
          const key = (d.field in values ? d.field : "form") as FieldName | "form";
          next[key] = next[key] ? `${next[key]} ${d.message}` : capitalise(d.message);
        }
        setErrors(next);
      } else if (err instanceof ApiUnreachableError) {
        setErrors({
          form: "Could not reach the Pactora API. Start the backend (make backend-run) and try again.",
        });
      } else {
        setErrors({ form: err instanceof Error ? err.message : "Something went wrong." });
      }
      setSubmitting(false);
    }
  }

  return (
    <form onSubmit={onSubmit} noValidate className="flex flex-col gap-6">
      {errors.form && (
        <p
          role="alert"
          className="rounded-lg border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-800"
        >
          {errors.form}
        </p>
      )}
      {!walletAddress && sessionChecked && (
        <p className="text-sm text-navy-600">
          Your connected wallet is the buyer for new trades.{" "}
          <Link href="/login" className="font-semibold underline">
            Connect a wallet
          </Link>
          .
        </p>
      )}

      <div className="grid gap-6 md:grid-cols-2">
        <Field
          label="Buyer address"
          name="buyer_id"
          error={errors.buyer_id}
          hint="The party paying into escrow."
        >
          <input
            id="buyer_id"
            value={values.buyer_id}
            onChange={set("buyer_id")}
            readOnly={Boolean(walletAddress)}
            placeholder={walletAddress || "Connect a Stellar wallet"}
            autoComplete="off"
            spellCheck={false}
            className={inputClass(errors.buyer_id) + " font-mono text-sm"}
          />
        </Field>
        <Field
          label="Seller address"
          name="seller_id"
          error={errors.seller_id}
          hint="The party receiving payment on release."
        >
          <input
            id="seller_id"
            value={values.seller_id}
            onChange={set("seller_id")}
            placeholder="G… or C…"
            autoComplete="off"
            spellCheck={false}
            className={inputClass(errors.seller_id) + " font-mono text-sm"}
          />
        </Field>
      </div>

      <Field
        label="Goods and terms"
        name="description"
        error={errors.description}
        hint="What is being traded, quantity, origin and destination."
      >
        <textarea
          id="description"
          rows={3}
          maxLength={1000}
          value={values.description}
          onChange={set("description")}
          className={inputClass(errors.description)}
        />
      </Field>

      <div className="grid gap-6 md:grid-cols-3">
        <Field label="Amount" name="amount" error={errors.amount}>
          <div className="relative">
            <input
              id="amount"
              inputMode="decimal"
              value={values.amount}
              onChange={set("amount")}
              placeholder="0.00"
              className={inputClass(errors.amount) + " pr-16 tabular-nums"}
            />
            <span className="pointer-events-none absolute inset-y-0 right-3 flex items-center text-sm font-semibold text-navy-500">
              USDC
            </span>
          </div>
        </Field>
        <Field
          label="Delivery deadline"
          name="delivery_deadline"
          error={errors.delivery_deadline}
          hint="End of day, UTC."
        >
          <input
            id="delivery_deadline"
            type="date"
            value={values.delivery_deadline}
            onChange={set("delivery_deadline")}
            className={inputClass(errors.delivery_deadline)}
          />
        </Field>
        <div className="flex flex-col gap-1.5">
          <span className="text-sm font-medium text-navy-800">Asset &amp; network</span>
          <p className="rounded-lg border border-ivory-300 bg-ivory-200/60 px-3 py-2.5 text-sm text-navy-700">
            USDC on Stellar Testnet
          </p>
          <p className="text-xs text-navy-500">Only testnet USDC is supported in this version.</p>
        </div>
      </div>

      <div className="rounded-lg border border-ivory-300 bg-ivory-50 px-4 py-3 text-sm text-navy-700">
        Creating a trade records the agreement in Pactora with status <strong>Created</strong>. No
        funds move yet. On the next screen you will sign the escrow registration in your connected
        wallet; the seller then accepts and you fund the exact amount into the contract.
      </div>

      <div className="flex flex-col-reverse gap-3 sm:flex-row sm:justify-between">
        <button type="button" onClick={fillSample} className={buttonClasses("secondary")}>
          Fill sample values
        </button>
        <button type="submit" disabled={submitting} className={buttonClasses("primary")}>
          {submitting ? "Creating…" : "Create trade"}
        </button>
      </div>
    </form>
  );
}

function capitalise(s: string) {
  return s.charAt(0).toUpperCase() + s.slice(1) + (s.endsWith(".") ? "" : ".");
}

function inputClass(error?: string) {
  return `w-full rounded-lg border bg-ivory-50 px-3 py-2.5 text-navy-900 placeholder:text-navy-300 focus:outline-none focus:ring-2 ${
    error
      ? "border-rose-400 focus:ring-rose-200"
      : "border-ivory-300 focus:border-navy-500 focus:ring-lime-300"
  }`;
}

function Field({
  label,
  name,
  error,
  hint,
  children,
}: {
  label: string;
  name: string;
  error?: string;
  hint?: string;
  children: ReactNode;
}) {
  return (
    <div className="flex flex-col gap-1.5">
      <label htmlFor={name} className="text-sm font-medium text-navy-800">
        {label}
      </label>
      {children}
      {error ? (
        <p className="text-xs text-rose-700">{error}</p>
      ) : (
        hint && <p className="text-xs text-navy-500">{hint}</p>
      )}
    </div>
  );
}
