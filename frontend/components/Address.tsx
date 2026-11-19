import { shortAddress } from "@/lib/format";

/** Shortened Stellar address; full value available on hover and to screen readers. */
export function Address({ value, full = false }: { value: string; full?: boolean }) {
  return (
    <span title={value} className="font-mono text-[0.85em] break-all text-navy-700">
      {full ? value : shortAddress(value)}
      {!full && <span className="sr-only"> ({value})</span>}
    </span>
  );
}
