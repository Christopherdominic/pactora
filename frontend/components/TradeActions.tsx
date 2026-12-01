"use client";

import { useRouter } from "next/navigation";
import { useCallback, useEffect, useState } from "react";
import { buttonClasses } from "@/components/ButtonLink";
import {
  ApiError,
  getTrade,
  getTradeChain,
  prepareChainAction,
  prepareEscrowCreation,
  submitTransaction,
  type ChainAction,
} from "@/lib/api";
import { formatDateTime, shortHash } from "@/lib/format";
import { getSavedWalletProvider, signWalletTransaction } from "@/lib/wallet";
import type { ChainStateResponse, Trade } from "@/types/trade";

type Phase = "idle" | "preparing" | "signing" | "submitting" | "success" | "error";

interface Outcome {
  phase: Phase;
  message: string;
  txHash?: string;
  kind?: "create-escrow" | ChainAction;
}

interface ActionDef {
  action: "create-escrow" | ChainAction;
  label: string;
  description: string;
  /** Shown when the signed-in wallet may not perform this action. */
  actor: string;
  /** Whether the signed-in wallet is the required signer. */
  allowed: boolean;
  primary?: boolean;
}

const PHASE_LABEL: Record<Phase, string> = {
  idle: "",
  preparing: "Preparing transaction…",
  signing: "Waiting for wallet approval…",
  submitting: "Submitting to Stellar Testnet…",
  success: "Confirmed on-chain.",
  error: "Action failed.",
};

function actionsFor(trade: Trade, address: string): ActionDef[] {
  const isBuyer = address === trade.buyer_id;
  const isSeller = address === trade.seller_id;
  const isArbiter = Boolean(trade.arbiter_id) && address === trade.arbiter_id;
  const registered = trade.on_chain_trade_id !== null && trade.on_chain_trade_id !== undefined;
  const deadlinePassed = Date.now() > Date.parse(trade.delivery_deadline);

  const actions: ActionDef[] = [];
  const add = (def: Omit<ActionDef, "allowed"> & { allowed: boolean }) => actions.push(def);

  switch (trade.status) {
    case "CREATED":
      if (!registered) {
        add({
          action: "create-escrow",
          label: "Register in escrow",
          description:
            "Simulate and sign the create_trade call that records the agreement on Stellar.",
          actor: "Buyer",
          allowed: isBuyer,
          primary: true,
        });
      }
      add({
        action: "accept",
        label: "Accept trade",
        description: "Seller signs accept_trade to agree to the recorded terms.",
        actor: "Seller",
        allowed: isSeller && registered,
        primary: registered,
      });
      if (registered) {
        add({
          action: "cancel",
          label: "Cancel trade",
          description: "Either party can cancel before any funds enter escrow.",
          actor: "Buyer or seller",
          allowed: isBuyer || isSeller,
        });
      }
      break;
    case "ACCEPTED":
      add({
        action: "fund",
        label: "Fund escrow",
        description:
          "Buyer signs fund_trade; the exact USDC amount moves into the escrow contract.",
        actor: "Buyer",
        allowed: isBuyer,
        primary: true,
      });
      add({
        action: "cancel",
        label: "Cancel trade",
        description: "Either party can cancel before the escrow is funded.",
        actor: "Buyer or seller",
        allowed: isBuyer || isSeller,
      });
      break;
    case "FUNDED":
      add({
        action: "ship",
        label: "Mark as shipped",
        description: "Seller signs mark_shipped once the goods are dispatched.",
        actor: "Seller",
        allowed: isSeller,
        primary: true,
      });
      add({
        action: "dispute",
        label: "Open dispute",
        description: "Either party can freeze the escrow for the arbiter to review.",
        actor: "Buyer or seller",
        allowed: isBuyer || isSeller,
      });
      add({
        action: "refund",
        label: deadlinePassed ? "Refund buyer (deadline passed)" : "Refund buyer",
        description: deadlinePassed
          ? "The delivery deadline has passed, so the buyer or seller can return the escrow."
          : "The seller can voluntarily return the escrow before shipping; the buyer can only refund after the delivery deadline.",
        actor: deadlinePassed ? "Buyer or seller" : "Seller",
        allowed: isSeller || (isBuyer && deadlinePassed),
      });
      break;
    case "SHIPPED":
      if (!trade.delivery_confirmed) {
        add({
          action: "confirm-delivery",
          label: "Confirm delivery",
          description: "Buyer signs confirm_delivery after receiving the goods.",
          actor: "Buyer",
          allowed: isBuyer,
          primary: true,
        });
        add({
          action: "dispute",
          label: "Open dispute",
          description: "Either party can still freeze the escrow before release.",
          actor: "Buyer or seller",
          allowed: isBuyer || isSeller,
        });
      }
      if (trade.delivery_confirmed) {
        add({
          action: "release",
          label: "Release payment to seller",
          description: "Buyer or seller signs release_payment after delivery is confirmed.",
          actor: "Buyer or seller",
          allowed: isBuyer || isSeller,
          primary: true,
        });
      }
      break;
    case "DISPUTED":
      add({
        action: "release",
        label: "Release to seller",
        description: "Arbiter resolves the dispute in the seller's favour.",
        actor: "Arbiter",
        allowed: isArbiter,
        primary: true,
      });
      add({
        action: "refund",
        label: "Refund buyer",
        description: "Arbiter resolves the dispute in the buyer's favour.",
        actor: "Arbiter",
        allowed: isArbiter,
      });
      break;
    default:
      break;
  }

  return actions;
}

/**
 * Wallet-driven lifecycle controls. The backend prepares every transaction;
 * this component only asks the selected wallet to sign the exact prepared XDR, then
 * hands the signed envelope back for verification and submission.
 */
export function TradeActions({ trade }: { trade: Trade }) {
  const router = useRouter();
  const [address, setAddress] = useState<string | null>(null);
  const [sessionError, setSessionError] = useState("");
  const [outcome, setOutcome] = useState<Outcome>({ phase: "idle", message: "" });
  const [registeredTrade, setRegisteredTrade] = useState<Trade | null>(null);
  const [tradeRefreshError, setTradeRefreshError] = useState("");
  const [chain, setChain] = useState<ChainStateResponse | null>(null);
  const [chainError, setChainError] = useState("");

  useEffect(() => {
    if (
      registeredTrade ||
      trade.status !== "CREATED" ||
      (trade.on_chain_trade_id !== null && trade.on_chain_trade_id !== undefined)
    ) {
      return;
    }

    let active = true;
    let checking = false;
    const refreshRegistration = async () => {
      if (!active || document.visibilityState !== "visible" || checking) return;
      checking = true;
      try {
        const latest = await getTrade(trade.id);
        if (!active) return;
        setTradeRefreshError("");
        if (latest.on_chain_trade_id !== null && latest.on_chain_trade_id !== undefined) {
          setRegisteredTrade(latest);
          router.refresh();
        }
      } catch (err) {
        if (active) {
          setTradeRefreshError(
            err instanceof Error ? err.message : "Could not check escrow registration status.",
          );
        }
      } finally {
        checking = false;
      }
    };

    void refreshRegistration();
    const interval = window.setInterval(() => void refreshRegistration(), 5_000);
    document.addEventListener("visibilitychange", refreshRegistration);
    return () => {
      active = false;
      window.clearInterval(interval);
      document.removeEventListener("visibilitychange", refreshRegistration);
    };
  }, [registeredTrade, router, trade.id, trade.on_chain_trade_id, trade.status]);

  const loadChain = useCallback(async () => {
    try {
      setChain(await getTradeChain(trade.id));
      setChainError("");
    } catch (err) {
      setChainError(err instanceof ApiError ? err.message : "Could not read contract state.");
    }
  }, [trade.id]);

  useEffect(() => {
    let active = true;
    fetch("/api/auth/session", { cache: "no-store" })
      .then(async (response) => {
        if (!response.ok) return null;
        return (await response.json()) as { address?: string };
      })
      .then((session) => {
        if (active) setAddress(session?.address ?? null);
      })
      .catch(() => {
        if (active) setSessionError("Wallet session is unavailable.");
      });

    getTradeChain(trade.id)
      .then((value) => {
        if (!active) return;
        setChain(value);
        setChainError("");
      })
      .catch((err) => {
        if (active) {
          setChainError(err instanceof ApiError ? err.message : "Could not read contract state.");
        }
      });

    return () => {
      active = false;
    };
  }, [trade.id]);

  async function run(action: "create-escrow" | ChainAction) {
    if (!address) {
      setOutcome({ phase: "error", message: "Connect your wallet before signing." });
      return;
    }
    setOutcome({
      phase: "preparing",
      message: "",
      kind: action,
    });

    try {
      // 1. Backend simulates and assembles the exact unsigned transaction.
      const prepared =
        action === "create-escrow"
          ? await prepareEscrowCreation(trade.id)
          : await prepareChainAction(trade.id, action);

      // 2. The selected wallet signs the prepared envelope for the connected account.
      setOutcome({
        phase: "signing",
        message: "",
        kind: action,
      });
      const signedXdr = await signWalletTransaction(
        getSavedWalletProvider(),
        prepared.unsigned_xdr,
        address,
        prepared.network_passphrase,
      );

      // 3. Backend verifies the signature/body and submits to Soroban RPC.
      setOutcome({
        phase: "submitting",
        message: "",
        kind: action,
      });
      const result = await submitTransaction(prepared.transaction.id, signedXdr);

      if (result.transaction.status !== "CONFIRMED") {
        const detail =
          result.transaction.error_message ??
          "The transaction was submitted but has not been confirmed yet.";
        setOutcome({ phase: "error", message: detail, kind: action });
        return;
      }

      setOutcome({
        phase: "success",
        message: `${prepared.contract_function} confirmed on-chain.`,
        txHash: result.transaction.tx_hash ?? undefined,
        kind: action,
      });
      await loadChain();
      router.refresh();
    } catch (err) {
      setOutcome({
        phase: "error",
        message: err instanceof Error ? err.message : "The action could not be completed.",
        kind: action,
      });
      await loadChain();
    }
  }

  const displayTrade =
    trade.on_chain_trade_id !== null && trade.on_chain_trade_id !== undefined
      ? trade
      : (registeredTrade ?? trade);
  const actions = address ? actionsFor(displayTrade, address) : [];
  const busy =
    outcome.phase === "preparing" || outcome.phase === "signing" || outcome.phase === "submitting";
  const registered =
    displayTrade.on_chain_trade_id !== null && displayTrade.on_chain_trade_id !== undefined;
  const explorer = displayTrade.network === "mainnet" ? "public" : "testnet";

  return (
    <section className="rounded-2xl border border-ivory-300 bg-ivory-50 p-6">
      <div className="flex flex-col gap-1 sm:flex-row sm:items-center sm:justify-between">
        <h2 className="font-semibold">Escrow actions</h2>
        <span className="text-xs text-navy-500">
          {registered
            ? `On-chain trade #${displayTrade.on_chain_trade_id}`
            : "Not registered on-chain"}
        </span>
      </div>

      {sessionError && <p className="mt-3 text-sm text-rose-700">{sessionError}</p>}
      {!registered && !tradeRefreshError && (
        <p role="status" className="mt-3 text-xs text-navy-500">
          Checking for escrow registration automatically…
        </p>
      )}
      {tradeRefreshError && (
        <p role="alert" className="mt-3 text-xs text-rose-700">
          Could not check for escrow registration: {tradeRefreshError}
        </p>
      )}

      {!address ? (
        <p className="mt-4 text-sm text-navy-600">Checking your wallet session…</p>
      ) : actions.length === 0 ? (
        <p className="mt-4 text-sm text-navy-600">
          This trade is final. No further escrow actions are possible.
        </p>
      ) : (
        <ul className="mt-4 flex flex-col gap-3">
          {actions.map((def) => {
            const active = outcome.kind === def.action && busy;
            return (
              <li
                key={def.action}
                className="flex flex-col gap-2 rounded-lg border border-ivory-300 bg-ivory-100 p-3 sm:flex-row sm:items-center sm:justify-between"
              >
                <div className="min-w-0">
                  <p className="text-sm font-medium">{def.label}</p>
                  <p className="mt-0.5 text-xs leading-relaxed text-navy-500">{def.description}</p>
                  <p className="mt-1 text-xs text-navy-500">
                    Signed by: {def.actor}
                    {!def.allowed && " · your wallet cannot sign this action right now"}
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => run(def.action)}
                  disabled={busy || !def.allowed}
                  className={
                    buttonClasses(def.primary ? "primary" : "secondary") +
                    " shrink-0 sm:self-center"
                  }
                >
                  {active ? PHASE_LABEL[outcome.phase] : def.label}
                </button>
              </li>
            );
          })}
        </ul>
      )}

      {outcome.phase !== "idle" && (
        <div
          role={outcome.phase === "error" ? "alert" : "status"}
          aria-live="polite"
          className={`mt-4 rounded-lg border px-4 py-3 text-sm ${
            outcome.phase === "error"
              ? "border-rose-200 bg-rose-50 text-rose-800"
              : outcome.phase === "success"
                ? "border-lime-300 bg-lime-50 text-navy-900"
                : "border-amber-200 bg-amber-50 text-amber-900"
          }`}
        >
          <p>{outcome.phase === "success" ? outcome.message : PHASE_LABEL[outcome.phase]}</p>
          {outcome.phase === "error" && outcome.message && (
            <p className="mt-1 text-xs">{outcome.message}</p>
          )}
          {outcome.phase === "success" && outcome.txHash && (
            <p className="mt-1 font-mono text-xs">
              <a
                href={`https://stellar.expert/explorer/${explorer}/tx/${outcome.txHash}`}
                target="_blank"
                rel="noreferrer"
                className="underline"
              >
                {shortHash(outcome.txHash)} ↗
              </a>
            </p>
          )}
        </div>
      )}

      <div className="mt-6 border-t border-ivory-200 pt-4">
        <div className="flex items-center justify-between gap-3">
          <h3 className="text-sm font-semibold">Verified contract state</h3>
          <button
            type="button"
            onClick={loadChain}
            className="text-xs font-semibold text-navy-600 underline"
          >
            Refresh
          </button>
        </div>
        {chainError && <p className="mt-2 text-xs text-rose-700">{chainError}</p>}
        {chain?.on_chain ? (
          <dl className="mt-3 grid grid-cols-2 gap-x-4 gap-y-2 text-xs sm:grid-cols-4">
            <ChainFact label="Status" value={chain.on_chain.status} />
            <ChainFact
              label="Amount (base units)"
              value={chain.on_chain.amount_stroops.toLocaleString("en-US")}
            />
            <ChainFact
              label="Delivery confirmed"
              value={chain.on_chain.delivery_confirmed ? "Yes" : "No"}
            />
            <ChainFact label="Arbiter" value={shortAddress(chain.on_chain.arbiter)} mono />
            <ChainFact label="Token contract" value={shortAddress(chain.on_chain.token)} mono />
            <ChainFact
              label="Deadline"
              value={formatDateTime(
                new Date(chain.on_chain.delivery_deadline * 1000).toISOString(),
              )}
            />
          </dl>
        ) : (
          <p className="mt-2 text-xs text-navy-500">
            {registered
              ? "Reading contract storage…"
              : "The agreement has not been registered in the escrow contract yet."}
          </p>
        )}
      </div>
    </section>
  );
}

function ChainFact({
  label,
  value,
  mono = false,
}: {
  label: string;
  value: string;
  mono?: boolean;
}) {
  return (
    <div>
      <dt className="text-navy-500">{label}</dt>
      <dd className={mono ? "font-mono text-navy-900" : "font-medium text-navy-900"}>{value}</dd>
    </div>
  );
}

function shortAddress(value: string): string {
  return value.length > 12 ? `${value.slice(0, 6)}…${value.slice(-4)}` : value;
}
