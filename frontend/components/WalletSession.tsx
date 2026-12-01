"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import { buttonClasses } from "@/components/ButtonLink";

type SessionState = { address: string } | null;

export function WalletSession() {
  const [session, setSession] = useState<SessionState>(null);
  const [checked, setChecked] = useState(false);
  const [signingOut, setSigningOut] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    let active = true;
    const refreshSession = () => {
      fetch("/api/auth/session", { cache: "no-store" })
        .then(async (response) => {
          if (!response.ok) return null;
          return (await response.json()) as SessionState;
        })
        .then((value) => {
          if (active) setSession(value);
        })
        .catch(() => {
          if (active) setError("Wallet status is unavailable.");
        })
        .finally(() => {
          if (active) setChecked(true);
        });
    };
    const handleSessionChange = () => refreshSession();
    window.addEventListener("pactora-session-changed", handleSessionChange);
    refreshSession();
    return () => {
      active = false;
      window.removeEventListener("pactora-session-changed", handleSessionChange);
    };
  }, []);

  async function logout() {
    setSigningOut(true);
    setError("");
    try {
      const response = await fetch("/api/auth/logout", { method: "POST" });
      if (!response.ok) throw new Error("Could not end the wallet session.");
      setSession(null);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "Could not end the wallet session.");
    } finally {
      setSigningOut(false);
    }
  }

  if (!checked) {
    return <span className="px-3 py-2 text-xs text-navy-500 dark:text-navy-300">Checking wallet…</span>;
  }

  if (!session) {
    return (
      <div className="flex flex-col items-end gap-1">
        <Link href="/login" className={buttonClasses("secondary")}>
          Connect wallet
        </Link>
        {error && <span className="text-xs text-rose-700 dark:text-rose-300">{error}</span>}
      </div>
    );
  }

  return (
    <div className="flex flex-col items-end gap-1 sm:flex-row sm:items-center">
      <span className="max-w-36 truncate rounded-md bg-ivory-200 px-3 py-2 font-mono text-xs text-navy-700 dark:bg-navy-800 dark:text-navy-300">
        {session.address}
      </span>
      <button
        type="button"
        onClick={logout}
        disabled={signingOut}
        className={buttonClasses("secondary")}
      >
        {signingOut ? "Signing out…" : "Sign out"}
      </button>
      {error && (
        <span role="alert" className="text-xs text-rose-700 dark:text-rose-300">
          {error}
        </span>
      )}
    </div>
  );
}
