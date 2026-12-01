interface Props {
  label: string;
  value: string;
  hint?: string;
  accent?: boolean;
}

export function StatCard({ label, value, hint, accent = false }: Props) {
  return (
    <div className="py-4 sm:border-r sm:border-ivory-300 sm:px-5 sm:first:pl-0 sm:last:border-r-0 sm:dark:border-navy-700">
      <dt
        className={`text-sm font-medium ${
          accent ? "text-lime-ink dark:text-lime-300" : "text-navy-500 dark:text-navy-300"
        }`}
      >
        {label}
      </dt>
      <dd className="mt-2 whitespace-nowrap font-heading text-2xl font-semibold tracking-tight tabular-nums text-navy-900 dark:text-ivory-50 lg:text-3xl">
        {value}
      </dd>
      {hint && <p className="mt-1 text-xs leading-5 text-navy-500 dark:text-navy-300">{hint}</p>}
    </div>
  );
}
