import { ButtonLink } from "@/components/ButtonLink";

const STEPS = [
  {
    title: "Agree terms",
    body: "Buyer and seller record the goods, price in USDC and a delivery deadline.",
  },
  {
    title: "Lock payment",
    body: "The buyer funds a Soroban escrow contract. Neither side can take the money alone.",
  },
  {
    title: "Ship & confirm",
    body: "The seller marks the goods shipped; the buyer confirms they arrived as agreed.",
  },
  {
    title: "Settle",
    body: "Escrow releases payment to the seller, or refunds the buyer under the agreed rules.",
  },
];

const FEATURES: { title: string; body: string; status: "Built" | "In progress" | "Planned" }[] = [
  {
    title: "Soroban escrow contract",
    body: "Create, accept, fund, ship, confirm, release, dispute and refund, with authorization checks on every step.",
    status: "In progress",
  },
  {
    title: "USDC settlement on Stellar",
    body: "Stablecoin payments with fast finality and low fees. Testnet USDC first.",
    status: "Planned",
  },
  {
    title: "Passkey smart wallets",
    body: "Passwordless onboarding with device passkeys. Keys stay on the user's device, never on our servers.",
    status: "Planned",
  },
  {
    title: "AI trade assistant",
    body: "Drafts trades and prepares payment steps through restricted, structured tools. It can never sign or move funds.",
    status: "In progress",
  },
];

const STATUS_STYLE = {
  Built: "bg-lime-300/60 text-lime-ink",
  "In progress": "bg-sky-100 text-sky-800",
  Planned: "bg-ivory-200 text-navy-600",
} as const;

export default function LandingPage() {
  return (
    <>
      <section className="bg-navy-900 text-ivory-50">
        <div className="mx-auto grid max-w-6xl gap-12 px-4 py-16 sm:px-6 md:py-24 lg:grid-cols-[1.2fr_1fr] lg:items-center">
          <div>
            <p className="mb-4 inline-flex rounded-full border border-navy-700 px-3 py-1 text-xs font-medium text-navy-300">
              Open source · Stellar Testnet · Experimental
            </p>
            <h1 className="text-4xl font-semibold tracking-tight sm:text-5xl md:text-6xl">
              Trade agreed.
              <br />
              <span className="text-lime-400">Payments protected.</span>
            </h1>
            <p className="mt-6 max-w-xl text-lg leading-relaxed text-navy-300">
              Pactora links cross-border trade agreements to programmable escrow, so businesses
              trading between Nigeria and Ghana only release payment when the agreed conditions are
              met.
            </p>
            <div className="mt-8 flex flex-wrap gap-3">
              <ButtonLink href="/dashboard" variant="accent">
                Open dashboard
              </ButtonLink>
              <ButtonLink href="/trades/new" variant="inverse">
                Create a trade
              </ButtonLink>
            </div>
          </div>

          <div className="rounded-2xl border border-navy-700 bg-navy-950/60 p-6 shadow-2xl">
            <p className="text-xs font-medium uppercase tracking-wider text-navy-300">
              Example escrow <span className="text-amber-300">(illustration)</span>
            </p>
            <p className="mt-3 text-lg font-medium">400 bags of cocoa beans, Kumasi → Lagos</p>
            <p className="mt-1 text-3xl font-semibold tabular-nums text-lime-400">18,400.00 USDC</p>
            <ol className="mt-6 space-y-3 text-sm">
              {["Terms agreed", "Seller accepted", "Escrow funded", "Goods shipped"].map((s) => (
                <li key={s} className="flex items-center gap-3">
                  <span className="flex size-5 items-center justify-center rounded-full bg-lime-400 text-[10px] font-bold text-navy-950">
                    ✓
                  </span>
                  {s}
                </li>
              ))}
              <li className="flex items-center gap-3 text-navy-300">
                <span className="size-5 rounded-full border-2 border-dashed border-navy-500" />
                Buyer confirms delivery → payment released
              </li>
            </ol>
          </div>
        </div>
      </section>

      <section className="mx-auto max-w-6xl px-4 py-16 sm:px-6">
        <div className="grid gap-10 md:grid-cols-2">
          <div>
            <h2 className="text-sm font-semibold uppercase tracking-wider text-lime-ink">
              The problem
            </h2>
            <p className="mt-3 text-2xl font-semibold tracking-tight">
              Cross-border SMEs pay into the dark.
            </p>
            <p className="mt-3 leading-relaxed text-navy-600">
              Buyers risk paying for goods that never arrive. Sellers risk shipping without being
              paid. Traditional rails move money, but they don&apos;t tie the payment to whether the
              commercial agreement was honoured.
            </p>
          </div>
          <div>
            <h2 className="text-sm font-semibold uppercase tracking-wider text-lime-ink">
              Our approach
            </h2>
            <p className="mt-3 text-2xl font-semibold tracking-tight">
              Settlement that follows the agreement.
            </p>
            <p className="mt-3 leading-relaxed text-navy-600">
              Pactora holds stablecoin payments in a smart contract with explicit rules for release,
              refund and dispute. Both parties can see the rules before they commit.
            </p>
          </div>
        </div>
      </section>

      <section className="border-y border-ivory-300 bg-ivory-50">
        <div className="mx-auto max-w-6xl px-4 py-16 sm:px-6">
          <h2 className="text-2xl font-semibold tracking-tight">How Pactora works</h2>
          <ol className="mt-8 grid gap-6 sm:grid-cols-2 lg:grid-cols-4">
            {STEPS.map((step, i) => (
              <li key={step.title} className="rounded-xl border border-ivory-300 bg-ivory-100 p-5">
                <span className="text-sm font-semibold text-lime-ink">0{i + 1}</span>
                <p className="mt-2 font-semibold">{step.title}</p>
                <p className="mt-1 text-sm leading-relaxed text-navy-600">{step.body}</p>
              </li>
            ))}
          </ol>
        </div>
      </section>

      <section className="mx-auto max-w-6xl px-4 py-16 sm:px-6">
        <h2 className="text-2xl font-semibold tracking-tight">Built on Stellar</h2>
        <p className="mt-2 max-w-2xl text-navy-600">
          Each capability below is labelled with its real status in this repository.
        </p>
        <div className="mt-8 grid gap-4 md:grid-cols-2">
          {FEATURES.map((f) => (
            <div key={f.title} className="rounded-xl border border-ivory-300 bg-ivory-50 p-6">
              <div className="flex items-start justify-between gap-4">
                <p className="font-semibold">{f.title}</p>
                <span
                  className={`shrink-0 rounded-full px-2.5 py-0.5 text-xs font-semibold ${STATUS_STYLE[f.status]}`}
                >
                  {f.status}
                </span>
              </div>
              <p className="mt-2 text-sm leading-relaxed text-navy-600">{f.body}</p>
            </div>
          ))}
        </div>
      </section>
    </>
  );
}
