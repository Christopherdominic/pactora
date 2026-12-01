"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { buttonClasses } from "@/components/ButtonLink";
import {
  connectWallet,
  saveWalletProvider,
  signWalletMessage,
  type WalletProvider,
} from "@/lib/wallet";

type Challenge = { nonce: string; message: string; expires_at: string };

export function WalletSignIn() {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [status, setStatus] = useState("");

  async function signIn(provider: WalletProvider) {
    setBusy(true);
    setError("");
    const walletName = provider === "lobstr" ? "LOBSTR" : "Freighter";
    setStatus(`Waiting for ${walletName} approval…`);
    try {
      const wallet = await connectWallet(provider);
      if (!wallet.address.startsWith("G")) {
        throw new Error("This sign-in flow currently supports Stellar G… accounts only.");
      }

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
      if (
        wallet.networkPassphrase &&
        !challenge.message.endsWith(`Network: ${wallet.networkPassphrase}`)
      ) {
        throw new Error(`${walletName} is connected to a different Stellar network than Pactora.`);
      }

      setStatus(`Review and approve the sign-in message in ${walletName}.`);
      const signature = await signWalletMessage(
        provider,
        challenge.message,
        wallet.address,
        wallet.networkPassphrase,
      );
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
      saveWalletProvider(provider);
      window.dispatchEvent(new Event("pactora-session-changed"));
      router.replace("/dashboard");
      router.refresh();
    } catch (reason) {
      setError(
        reason instanceof Error
          ? reason.message
          : `Wallet sign-in failed. Check ${walletName} and try again.`,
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
        onClick={() => signIn("freighter")}
        disabled={busy}
        className={buttonClasses("primary") + " w-full"}
      >
        {busy ? "Connecting wallet…" : "Continue with Freighter"}
      </button>
      <button
        type="button"
        onClick={() => signIn("lobstr")}
        disabled={busy}
        className={buttonClasses("secondary") + " w-full"}
      >
        {busy ? "Connecting wallet…" : "Continue with LOBSTR"}
      </button>
    </div>
  );
}
