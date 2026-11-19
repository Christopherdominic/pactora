interface Props {
  label: string;
  value: string;
  hint?: string;
  accent?: boolean;
}

export function StatCard({ label, value, hint, accent = false }: Props) {
  return (
    <div
      className={`rounded-xl border p-5 ${
        accent
          ? "border-navy-800 bg-navy-900 text-ivory-50"
          : "border-ivory-300 bg-ivory-50 text-navy-900"
      }`}
    >
      <p className={`text-sm font-medium ${accent ? "text-navy-300" : "text-navy-500"}`}>{label}</p>
      <p className="mt-2 text-3xl font-semibold tracking-tight tabular-nums">{value}</p>
      {hint && (
        <p className={`mt-1 text-xs ${accent ? "text-lime-300" : "text-navy-500"}`}>{hint}</p>
      )}
    </div>
  );
}
