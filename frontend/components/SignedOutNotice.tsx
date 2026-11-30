import { ButtonLink } from "@/components/ButtonLink";

/**
 * Shown when the API responds `401`. Being signed out is not an outage, so we
 * never fall back to demo data here: that would present another wallet's
 * example trades as if they belonged to the visitor.
 */
export function SignedOutNotice({ what, demoHref }: { what: string; demoHref?: string }) {
  return (
    <section
      className="rounded-lg border border-ivory-300 bg-ivory-50 p-6 text-center"
      aria-label="Sign out state"
    >
      <h2 className="text-lg font-semibold text-navy-950">Connect your wallet</h2>
      <p className="mx-auto mt-2 max-w-md text-sm leading-6 text-navy-600">
        Sign in with Freighter to see {what}. Pactora only shows trades you participate in.
      </p>
      <div className="mt-4 flex flex-wrap justify-center gap-2">
        <ButtonLink href="/login">Connect wallet</ButtonLink>
        {demoHref && (
          <ButtonLink href={demoHref} variant="secondary">
            View demo data
          </ButtonLink>
        )}
      </div>
    </section>
  );
}
