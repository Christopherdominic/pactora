import type { Metadata } from "next";
import Link from "next/link";
import { WalletSignIn } from "@/components/WalletSignIn";

export const metadata: Metadata = { title: "Connect wallet" };

export default function LoginPage() {
  return (
    <div className="mx-auto flex w-full max-w-xl flex-1 items-center px-4 py-12 sm:px-6">
      <section className="w-full border border-ivory-300 bg-ivory-50 p-6 sm:p-8">
        <p className="text-xs font-semibold uppercase tracking-[0.16em] text-navy-500">
          Secure wallet sign-in
        </p>
        <h1 className="mt-3 text-3xl font-semibold tracking-tight text-navy-950">
          Connect your Stellar account
        </h1>
        <p className="mt-3 text-sm leading-6 text-navy-600">
          Freighter signs a short-lived sign-in challenge. Pactora receives your public address and
          signature, never your secret key. Contract wallets and passkeys are not supported yet.
        </p>
        <div className="mt-6">
          <WalletSignIn />
        </div>
        <p className="mt-6 text-xs leading-5 text-navy-500">
          By connecting, you authorize this browser to access your Pactora trade data. Sign out to
          revoke the backend session.
        </p>
        <Link href="/" className="mt-5 inline-block text-sm font-medium text-navy-800 underline">
          Back to Pactora
        </Link>
      </section>
    </div>
  );
}
