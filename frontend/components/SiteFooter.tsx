import { Logo } from "@/components/Logo";

export function SiteFooter() {
  return (
    <footer className="mt-auto bg-navy-950 text-navy-300">
      <div className="mx-auto flex max-w-6xl flex-col gap-4 px-4 py-8 text-sm sm:flex-row sm:items-center sm:justify-between sm:px-6">
        <div className="flex flex-col gap-2">
          <Logo inverted />
          <p>Trade agreed. Payments protected.</p>
        </div>
        <p className="max-w-md text-xs leading-relaxed">
          Pactora is experimental, open-source software running on Stellar Testnet. It is not
          production-ready, has not been audited, and must not be used to move real funds.
        </p>
      </div>
    </footer>
  );
}
