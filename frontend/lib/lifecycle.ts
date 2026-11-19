/**
 * Trade lifecycle presentation. The rules mirror
 * `backend/src/models/trade.rs` (TradeStatus::allowed_next) and the escrow
 * contract. The UI never decides what is allowed; it only explains it.
 */
import type { TradeStatus } from "@/types/trade";

export const HAPPY_PATH: TradeStatus[] = ["CREATED", "ACCEPTED", "FUNDED", "SHIPPED", "COMPLETED"];

export const ACTIVE_STATUSES: TradeStatus[] = [
  "CREATED",
  "ACCEPTED",
  "FUNDED",
  "SHIPPED",
  "DISPUTED",
];

/** Statuses where the buyer's money has entered escrow at some point. */
export const FUNDED_STATUSES: TradeStatus[] = [
  "FUNDED",
  "SHIPPED",
  "COMPLETED",
  "DISPUTED",
  "REFUNDED",
];

export const STATUS_LABEL: Record<TradeStatus, string> = {
  CREATED: "Created",
  ACCEPTED: "Accepted",
  FUNDED: "Funded",
  SHIPPED: "Shipped",
  COMPLETED: "Completed",
  CANCELLED: "Cancelled",
  DISPUTED: "Disputed",
  REFUNDED: "Refunded",
};

export const STATUS_DESCRIPTION: Record<TradeStatus, string> = {
  CREATED: "Buyer has proposed terms. Waiting for the seller to accept.",
  ACCEPTED: "Both parties agreed. Waiting for the buyer to fund escrow.",
  FUNDED: "Payment is held in escrow. Waiting for the seller to ship.",
  SHIPPED: "Goods dispatched. Waiting for the buyer to confirm delivery.",
  COMPLETED: "Delivery confirmed and payment released to the seller.",
  CANCELLED: "Trade abandoned before any funds were deposited.",
  DISPUTED: "Escrow is frozen while the arbiter reviews the dispute.",
  REFUNDED: "Escrowed payment was returned to the buyer.",
};

export interface NextStep {
  label: string;
  actor: string;
  contractFunction: string;
}

export const NEXT_STEPS: Record<TradeStatus, NextStep[]> = {
  CREATED: [
    { label: "Accept trade", actor: "Seller", contractFunction: "accept_trade" },
    { label: "Cancel trade", actor: "Buyer or seller", contractFunction: "cancel_trade" },
  ],
  ACCEPTED: [
    { label: "Fund escrow", actor: "Buyer", contractFunction: "fund_trade" },
    { label: "Cancel trade", actor: "Buyer or seller", contractFunction: "cancel_trade" },
  ],
  FUNDED: [
    { label: "Mark as shipped", actor: "Seller", contractFunction: "mark_shipped" },
    { label: "Open dispute", actor: "Buyer or seller", contractFunction: "initiate_dispute" },
    {
      label: "Refund buyer",
      actor: "Seller, or buyer after deadline",
      contractFunction: "refund_trade",
    },
  ],
  SHIPPED: [
    {
      label: "Confirm delivery, then release payment",
      actor: "Buyer",
      contractFunction: "confirm_delivery → release_payment",
    },
    { label: "Open dispute", actor: "Buyer or seller", contractFunction: "initiate_dispute" },
  ],
  DISPUTED: [
    { label: "Release to seller", actor: "Arbiter", contractFunction: "release_payment" },
    { label: "Refund buyer", actor: "Arbiter", contractFunction: "refund_trade" },
  ],
  COMPLETED: [],
  CANCELLED: [],
  REFUNDED: [],
};
