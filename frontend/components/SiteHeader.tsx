"use client";

import Link from "next/link";
import { useState, useEffect } from "react";
import { Logo } from "@/components/Logo";
import { WalletSession } from "@/components/WalletSession";

const NAV = [
  { href: "/dashboard", label: "Dashboard" },
  { href: "/trades/new", label: "New trade" },
  { href: "/transactions", label: "Transactions" },
] as const;

export function SiteHeader() {
  // Initialize dark mode from localStorage or system preference
  const [isDark, setIsDark] = useState(() => {
    const saved = typeof window !== "undefined" && localStorage.getItem("pactora-dark-mode");
    const systemDark =
      typeof window !== "undefined" && window.matchMedia("(prefers-color-scheme: dark)").matches;

    if (saved) return saved === "true";
    return systemDark;
  });

  useEffect(() => {
    const html = window.document.documentElement;
    if (isDark) {
      html.classList.add("dark");
      localStorage.setItem("pactora-dark-mode", "true");
    } else {
      html.classList.remove("dark");
      localStorage.setItem("pactora-dark-mode", "false");
    }
  }, [isDark]);

  return (
    <header className="sticky top-0 z-20 border-b border-ivory-300/70 bg-ivory-100/90 backdrop-blur">
      <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-x-6 gap-y-2 px-4 py-3 sm:px-6">
        <Logo inverted={!isDark} />

        <div className="flex flex-wrap items-center justify-end gap-2">
          <nav aria-label="Main" className="flex flex-wrap items-center gap-1 text-sm">
            {NAV.map((item) => (
              <Link
                key={item.href}
                href={item.href}
                className="rounded-md px-3 py-1.5 font-medium text-navy-700 transition-colors hover:bg-ivory-200 hover:text-navy-900"
              >
                {item.label}
              </Link>
            ))}
            <span className="ml-2 hidden rounded-full border border-navy-300/60 px-2.5 py-0.5 text-xs font-medium text-navy-500 sm:inline">
              Testnet · Experimental
            </span>
          </nav>
          <WalletSession />

          {/* Dark mode toggle */}
          <button
            onClick={() => setIsDark((prev) => !prev)}
            className="rounded-full bg-ivory-200 p-1.5 hover:bg-ivory-100 transition-colors opacity-70 group-hover:opacity-100"
            aria-label="Toggle dark mode"
          >
            <svg
              className={`size-4 ${isDark ? "text-lime-400" : "text-navy-600"}`}
              viewBox="0 0 20 20"
              fill="currentColor"
              aria-hidden="true"
            >
              <path d="M17.293 13.293a8 8 0 01-1.414-9.414 8 8 0 009.193 9.193Z" />
              <path d="M10 18a8 8 0 100-16 8 8 0 000 16ZM7.713 7.713a1 1 0 011.414 0l1.414 1.414a1 1 0 010 1.414l-1.414 1.414a1 1 0 01-1.414 0Z" />
            </svg>
          </button>
        </div>
      </div>
    </header>
  );
}
