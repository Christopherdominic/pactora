import Link from "next/link";
import { Logo } from "@/components/Logo";
import { WalletSession } from "@/components/WalletSession";

const NAV = [
  { href: "/dashboard", label: "Dashboard" },
  { href: "/trades/new", label: "New trade" },
  { href: "/transactions", label: "Transactions" },
] as const;

export function SiteHeader() {
  return (
    <header className="sticky top-0 z-20 border-b border-ivory-300/70 bg-ivory-100/90 backdrop-blur">
      <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-x-6 gap-y-2 px-4 py-3 sm:px-6">
        <Logo />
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
        </div>
      </div>
    </header>
  );
}
