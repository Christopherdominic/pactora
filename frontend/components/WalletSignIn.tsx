"use client";

import { getNetworkDetails, isConnected, requestAccess, signMessage } from "@stellar/freighter-api";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { buttonClasses } from "@/components/ButtonLink";

type Challenge = { nonce: string; message: string; expires_at: string };

export function WalletSignIn() {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [status, setStatus] = useState("");

  async function signIn() {
    setBusy(true);
    setError("");
    setStatus("Waiting for wallet approval…");
    try {
      const connection = await withTimeout(
        isConnected(),
        "Freighter did not respond. Check that the extension is installed and enabled.",
        8_000,
      );
      if (connection.error) throw new Error(String(connection.error));
      if (!connection.isConnected) {
        throw new Error("Freighter was not detected. Install or enable the Freighter extension.");
      }

      const wallet = await withTimeout(
        requestAccess(),
        "Freighter did not respond to the account-access request.",
      );
      if (wallet.error) throw new Error(String(wallet.error));
      if (!wallet.address.startsWith("G")) {
        throw new Error("This sign-in flow currently supports Stellar G… accounts only.");
      }

      const network = await withTimeout(
        getNetworkDetails(),
        "Freighter did not return its active network.",
      );
      if (network.error) throw new Error(String(network.error));

      const challengeResponse = await fetch("/api/auth/challenge", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ address: wallet.address }),
        cache: "no-store",
      });
      const challengeBody = await challengeResponse.json();
      if (!challengeResponse.ok) {
        throw new Error(
          challengeBody.error?.message ?? "The server could not issue a sign-in challenge.",
        );
      }
      const challenge = challengeBody as Challenge;
      if (!challenge.message.endsWith(`Network: ${network.networkPassphrase}`)) {
        throw new Error("Freighter is connected to a different Stellar network than Pactora.");
      }

      setStatus("Review and approve the sign-in message in Freighter.");
      const signed = await withTimeout(
        signMessage(challenge.message, {
          address: wallet.address,
          networkPassphrase: network.networkPassphrase,
        }),
        "Freighter did not return the sign-in signature.",
      );
      if (signed.error) throw new Error(String(signed.error));
      if (!signed.signedMessage || signed.signerAddress !== wallet.address) {
        throw new Error("Freighter did not return a signature for the selected account.");
      }

      const signature =
        typeof signed.signedMessage === "string"
          ? signed.signedMessage
          : signed.signedMessage.toString("base64");
      const loginResponse = await fetch("/api/auth/login", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          address: wallet.address,
          nonce: challenge.nonce,
          signature,
        }),
        cache: "no-store",
      });
      const loginBody = await loginResponse.json();
      if (!loginResponse.ok) {
        throw new Error(loginBody.error?.message ?? "Wallet sign-in failed.");
      }

      setStatus("Wallet connected.");
      window.dispatchEvent(new Event("pactora-session-changed"));
      router.replace("/dashboard");
      router.refresh();
    } catch (reason) {
      setError(
        reason instanceof Error
          ? reason.message
          : "Wallet sign-in failed. Check Freighter and try again.",
      );
      setStatus("");
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex flex-col gap-4">
      {error && (
        <p
          role="alert"
          className="rounded-lg border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-800"
        >
          {error}
        </p>
      )}
      {status && (
        <p role="status" aria-live="polite" className="text-sm text-navy-600">
          {status}
        </p>
      )}
      <button
        type="button"
        onClick={signIn}
        disabled={busy}
        className={buttonClasses("primary") + " w-full"}
      >
        {busy ? "Connecting wallet…" : "Continue with Freighter"}
      </button>
    </div>
  );
}

function withTimeout<T>(pending: Promise<T>, message: string, timeoutMs = 120_000): Promise<T> {
  let timeout: ReturnType<typeof setTimeout> | undefined;
  return Promise.race([
    pending,
    new Promise<T>((_, reject) => {
      timeout = setTimeout(() => reject(new Error(message)), timeoutMs);
    }),
  ]).finally(() => {
    if (timeout) clearTimeout(timeout);
  });
}
