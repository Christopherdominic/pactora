import { ButtonLink } from "@/components/ButtonLink";

export default function NotFound() {
  return (
    <div className="mx-auto flex max-w-md flex-1 flex-col items-center justify-center gap-4 px-4 py-24 text-center">
      <p className="text-sm font-semibold text-lime-ink">404</p>
      <h1 className="text-2xl font-semibold">We couldn&apos;t find that</h1>
      <p className="text-navy-500">The trade or page you&apos;re looking for doesn&apos;t exist.</p>
      <ButtonLink href="/dashboard">Go to dashboard</ButtonLink>
    </div>
  );
}
